#!/usr/bin/env python3
"""Mac Release Everyday Usage Regression & Acceptance Suite for Violet Agent.

Practical, repeatable acceptance runner and evidence verifier for an exact signed
`Violet Agent.app` release candidate. Reuses `tools/ui_eval/ui_eval_harness.py`
and existing `companion/mac` test/release entry points.

Safety & integrity invariants:
  - Never touches `/Applications/Violet Agent.app` or the user's live
    `~/Library/Application Support/Violet Agent` profile.
  - Never runs `MacChatHost` / `mac-chat` (historical recursive test) or full CI suites.
  - Never counts mock, unit, or Preview evidence as `live_hardware` proof.
  - Reads 1.4.13 unified chat storage (`chats/history.sqlite3` or earlier JSON).
  - Validates actual evidence (non-blank frames, visible change/restoration diffs,
    current vs old screenshots, log/chat audits, functional app behavior proof)
    rather than trusting user-provided PASS flags.
  - Captures exact candidate version, build, source commit, and Mach-O SHA-256,
    plus physical phone OS; missing checks stay `UNRUN`, mismatched ones become `STALE`.

Zero external dependencies (Python 3.9+ stdlib + `tools/ui_eval/ui_eval_harness.py`).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import plistlib
import re
import shutil
import signal
import sqlite3
from contextlib import closing
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Dict, List, Optional, Sequence, Tuple

_HERE = Path(__file__).resolve().parent
_REPO_ROOT = _HERE.parents[1]
if str(_HERE) not in sys.path:
    sys.path.insert(0, str(_HERE))

from ui_eval_harness import (  # noqa: E402
    EmulatorControlClient,
    decode_png_rgb,
    wait_until,
)

SCHEMA_VERSION = "violet.mac_release_usage_acceptance.v1"

EVIDENCE_CLASSES = ("static_bundle", "host_unit", "isolated_preview", "live_hardware")
VALID_STATUSES = ("PASS", "FAIL", "UNRUN", "STALE", "BLOCKED")

# Explicitly forbidden recursive or full-suite host tests
FORBIDDEN_HOST_TESTS = frozenset({"MacChatHost", "MacChatHost.swift", "mac-chat"})

# Required screen-share stages for live GPU composed-capture verification
REQUIRED_SCREEN_SHARE_STAGES = ("settings", "home", "app_switch", "arrakis_gpu")

# Control-server routes used by this runner (verified against CapabilityCatalog.swift)
USED_CONTROL_ENDPOINTS = (
    ("GET", "/v1/status"),
    ("POST", "/v1/start"),
    ("GET", "/v1/screenshot"),
    ("POST", "/v1/os/reset"),
    ("POST", "/v1/ui/mac/send-chat"),
    ("GET", "/v1/apps"),
    ("POST", "/v1/apps/install"),
    ("POST", "/v1/apps/launch"),
    ("POST", "/v1/apps/uninstall"),
)

# Cases that build/install a generated app and therefore require proof that the
# generated app actually performs what was requested (not just launches).
PROVIDER_LIFECYCLE_CASES = {
    "live_claude_app_lifecycle": "claude",
    "live_antigravity_app_lifecycle": "antigravity",
}
PROVIDER_SWITCH_CASE = "live_cloud_provider_switching"
CONVERSATION_CASE = "live_one_conversation_continuity"
CONVERSATION_STAGES = ("baseline", "restart", "reconnect", "model_switch")

APP_BEHAVIOR_REQUIRED_CASES = frozenset(
    {
        "preview_local_inkling_capacity_and_update",
        "preview_game_addition",
        "live_game_addition",
        *PROVIDER_LIFECYCLE_CASES,
        "live_chatgpt_app_lifecycle",
        "live_violet_hybrid_app_lifecycle",
        "live_python_to_native_send_to_phone",
    }
)

# Cases that require log or unified chat store audit when recording PASS.
LOG_AUDIT_REQUIRED_CASES = frozenset(
    {
        "preview_connection_chat_and_layout",
        "live_connection_and_chat",
        "live_game_addition",
        *PROVIDER_LIFECYCLE_CASES,
        "live_chatgpt_app_lifecycle",
        "live_violet_hybrid_app_lifecycle",
        "live_python_to_native_send_to_phone",
    }
)


@dataclass(frozen=True)
class CaseSpec:
    id: str
    title: str
    required_evidence_class: str
    covers: Tuple[str, ...]
    automated_runner: bool
    summary: str


PHYSICAL_THIS_APP_CASE = "live_physical_side_button_this_app"

ACCEPTANCE_CASES: Tuple[CaseSpec, ...] = (
    CaseSpec(id=PHYSICAL_THIS_APP_CASE, title="Physical side-button voice edits this foreground app with saved progress",
             required_evidence_class="live_hardware", automated_runner=False,
             covers=("physical_side_button", "voice_foreground_project_routing", "saved_progress", "install_update_identity"),
             summary="Requires --this-app-proof, actual physical button observation, handset audio/runtime routing, before/after screenshots and functional behavior. Preview, text and injected-button runs cannot satisfy it."),
    CaseSpec(
        id="candidate_bundle_integrity",
        title="Signed candidate bundle integrity & launch check",
        required_evidence_class="static_bundle",
        covers=("candidate_version_hash", "codesign", "bundle_scan", "launch_check"),
        automated_runner=True,
        summary=(
            "Captures candidate Info.plist version/build/commit and Mach-O SHA-256, "
            "verifies codesign --strict, runs scan_macos_bundle.py and check_app_starts.py."
        ),
    ),
    CaseSpec(
        id="targeted_host_regressions",
        title="Targeted offline host & voice regression checks (no MacChatHost)",
        required_evidence_class="host_unit",
        covers=(
            "connection_chat_contract",
            "no_web_run_400",
            "no_silent_wrong_model",
            "no_route_codex_leakage",
            "composed_screen_share_and_denial",
        ),
        automated_runner=True,
        summary=(
            "Runs safe targeted Swift host tests and Python voice tests "
            "(test_local_inkling.py, test_phone.py, ModelSelectionHost, "
            "CodexBuilderPermissionsHost, PhoneTwinSyncHost); never runs MacChatHost."
        ),
    ),
    CaseSpec(
        id="preview_connection_chat_and_layout",
        title="Isolated Preview connection, chat, model honesty & non-overlapping text",
        required_evidence_class="isolated_preview",
        covers=(
            "connection_chat",
            "no_silent_wrong_model",
            "no_route_codex_leakage",
            "no_overlapping_chat_text",
        ),
        automated_runner=True,
        summary=(
            "Boots exact signed candidate in an isolated --support-dir, sends a chat turn, "
            "audits the active SQLite or JSON timeline for model mismatch and "
            "Route: codex leakage, and checks AX chat rows for overlapping text."
        ),
    ),
    CaseSpec(
        id="preview_local_inkling_capacity_and_update",
        title="Real local Inkling Mac Python build in Preview: capacity vs free & same-app update",
        required_evidence_class="isolated_preview",
        covers=(
            "local_inkling_python_build",
            "preview_at_capacity_actionable_failure",
            "preserve_app_and_data",
            "same_app_update_at_capacity",
            "preview_free_slot_install",
            "generated_app_functional_behavior",
        ),
        automated_runner=True,
        summary=(
            "Exercises real local Inkling Mac Python build into isolated Preview when app "
            "slots are full (actionable failure preserving existing app/data), valid same-app "
            "update preserving saved data, clean install when free, and proof the generated "
            "app performs its requested behavior (not just launches)."
        ),
    ),
    CaseSpec(
        id="preview_reversible_os_edit",
        title="Reversible isolated OS visual edit in Preview",
        required_evidence_class="isolated_preview",
        covers=("reversible_isolated_os_edit",),
        automated_runner=True,
        summary=(
            "Applies a reversible Home visual edit in isolated Preview only (never promoted "
            "to any physical phone), proves visible frame delta vs baseline, resets via "
            "/v1/os/reset, and proves restored frame matches baseline."
        ),
    ),
    CaseSpec(
        id="preview_game_addition",
        title="Isolated Preview game addition (Games/Store/Arcade at capacity vs free + Mac-chat build)",
        required_evidence_class="isolated_preview",
        covers=(
            "game_addition_preview",
            "dead_west_capacity_vs_free",
            "no_vbdl1_timeout_at_capacity",
            "mac_chat_game_managed_workspace",
            "no_os_workspace_build_fallback",
            "store_and_arcade_launch",
            "generated_app_functional_behavior",
        ),
        automated_runner=True,
        summary=(
            "Covers both (1) Games/Store/Arcade game addition (e.g. Get Dead West at full "
            "capacity -> actionable slot-limit error without VBDL1 timeout, then install & "
            "open after freeing slots) and (2) Mac-chat game build (Moon Pop workflow) "
            "using the normal managed app workspace without falling back to os-workspace."
        ),
    ),
    CaseSpec(
        id="live_game_addition",
        title="Physical Violet game addition (Games/Store/Arcade -> handset install & play)",
        required_evidence_class="live_hardware",
        covers=(
            "game_addition_physical",
            "store_arcade_install",
            "handset_vs_preview_delivery",
            "generated_app_functional_behavior",
        ),
        automated_runner=False,
        summary=(
            "Adds a game to the paired physical Violet (Mac Games with Also on handset / "
            "Send to Phone, or phone Store -> Arcade), verifies it actually lands on the "
            "handset (not Preview-only), launches non-blank, and plays."
        ),
    ),
    CaseSpec(
        id="live_python_to_native_send_to_phone",
        title="Update Python app replaced by native Preview build via Send to Phone",
        required_evidence_class="live_hardware",
        covers=(
            "python_to_native_upgrade",
            "send_to_phone_promotion",
            "no_emu_fast_ship_failure",
            "correct_new_version_on_phone",
            "generated_app_functional_behavior",
        ),
        automated_runner=False,
        summary=(
            "Replaces an installed Python app on the physical Violet with a native Preview "
            "build via Send to Phone; proves no emu-fast refusal, no stale Python re-install, "
            "new native version is running on phone, and requested behavior works."
        ),
    ),
    CaseSpec(
        id="live_python_app_launch_stability",
        title="Installed Python app launches and stays in foreground (Christmas Radio regression)",
        required_evidence_class="live_hardware",
        covers=(
            "installed_app_actual_launch",
            "continued_foreground_drawing",
            "no_immediate_return_to_home",
            "no_python_module_not_found_exit",
        ),
        automated_runner=False,
        summary=(
            "Verifies an installed Python app (e.g. christmasrad on SHS5 v22) actually "
            "launches after install succeeds, draws non-blank frames distinct from Home, "
            "stays in foreground without immediately returning to Home, and has no "
            "Python Traceback / ModuleNotFoundError / non-zero exit in fresh fogona-host logs."
        ),
    ),
    CaseSpec(
        id="live_paired_preview_inventory",
        title="Paired Preview matches phone after cold start and reconnect",
        required_evidence_class="live_hardware",
        covers=("paired_preview_app_parity", "stale_preview_apps_removed", "reconnect_app_parity"),
        automated_runner=False,
        summary=(
            "Compares captured physical-phone and Preview inventories for the same handset "
            "after cold start and reconnect, starting with stale Preview-only apps. "
            "A cached sync generation alone cannot satisfy this check."
        ),
    ),
    CaseSpec(
        id="live_connection_and_chat",
        title="Physical Violet connection, chat, model honesty & layout",
        required_evidence_class="live_hardware",
        covers=(
            "connection_chat",
            "no_silent_wrong_model",
            "no_route_codex_leakage",
            "no_overlapping_chat_text",
        ),
        automated_runner=False,
        summary=(
            "Live physical handset paired with exact signed candidate: verifies connection, "
            "ordinary chat round-trip, no silent wrong model, no Route: codex leakage, and "
            "no overlapping chat text."
        ),
    ),
    CaseSpec(
        id="live_chatgpt_app_lifecycle",
        title="Physical Violet ChatGPT request: start, install, play, modify, update with saved score",
        required_evidence_class="live_hardware",
        covers=(
            "physical_chatgpt_build_start",
            "no_web_run_400",
            "no_silent_wrong_model",
            "install_play_modify_update_saved_score",
            "generated_app_functional_behavior",
        ),
        automated_runner=False,
        summary=(
            "Live physical handset under ChatGPT: builds requested app (no web.run 400), "
            "installs, proves requested behavior works (e.g. score increments on tap or "
            "audible playback for music), modifies/updates same app, and proves saved state persists."
        ),
    ),
    *(CaseSpec(
        id=case_id,
        title=f"Physical Violet {provider.title()} build, modify, install and update",
        required_evidence_class="live_hardware",
        covers=("provider_identity", "mac_and_phone_chat", "voice", "build_install_play_modify_update",
                "preview_os_edit", "generated_app_functional_behavior"),
        automated_runner=False,
        summary=("Requires --provider-proof with fresh runtime provider/model logs for each "
                 "workflow, plus behavioral and screenshot evidence for the installed app."),
    ) for case_id, provider in PROVIDER_LIFECYCLE_CASES.items()),
    CaseSpec(
        id=CONVERSATION_CASE,
        title="One conversation survives restart, reconnect and model switching",
        required_evidence_class="live_hardware",
        covers=("single_timeline", "message_ids", "task_project_target", "no_chat_picker"),
        automated_runner=False,
        summary=("Requires --conversation-proof with ordered captured state, timeline and Mac UI artifacts. "
                 "Keeps completed message IDs and task source/target stable across restart, reconnect and a model change."),
    ),
    CaseSpec(
        id=PROVIDER_SWITCH_CASE,
        title="Same conversation switches ChatGPT, Claude, Antigravity, then ChatGPT",
        required_evidence_class="live_hardware",
        covers=("provider_identity", "same_conversation", "ordered_switches", "reply_after_every_switch"),
        automated_runner=False,
        summary=("Requires --provider-proof with ordered completed turns, matching runtime provider/model "
                 "logs and reply artifacts in one conversation. Selected labels alone cannot pass."),
    ),
    CaseSpec(
        id="live_violet_hybrid_app_lifecycle",
        title="Physical Violet hybrid request: start, install, play with zero Route: codex leakage",
        required_evidence_class="live_hardware",
        covers=(
            "physical_violet_hybrid_build_start",
            "no_route_codex_leakage",
            "no_web_run_400",
            "no_silent_wrong_model",
            "generated_app_functional_behavior",
        ),
        automated_runner=False,
        summary=(
            "Live physical handset under Violet hybrid (Inkling 2 Mini -> Codex builder): "
            "request actually starts a build, installs, proves requested behavior works on-device, "
            "with zero Route: codex leakage and no web.run 400 builder rejection."
        ),
    ),
    CaseSpec(
        id="live_screen_share_gpu_current",
        title="Physical Violet on-demand screen sharing: Settings, Home, app switch, Arrakis live GPU",
        required_evidence_class="live_hardware",
        covers=(
            "screen_share_settings",
            "screen_share_home",
            "screen_share_app_switch",
            "screen_share_arrakis_live_gpu_nonblank_current",
        ),
        automated_runner=False,
        summary=(
            "Live physical handset on-demand look_at_screen (composed display capture) across "
            "Settings, Home, app switch, and Arrakis live GPU; verifies every captured frame "
            "is non-blank and current (distinct across transitions)."
        ),
    ),
    CaseSpec(
        id="live_screen_share_denial_revocation",
        title="Physical Violet screen sharing denial & revocation",
        required_evidence_class="live_hardware",
        covers=("screen_share_denial", "screen_share_revocation"),
        automated_runner=False,
        summary=(
            "Live physical handset denies or revokes screen sharing (Settings revoke or unpair); "
            "verifies explicit denial/revoked response, zero frames captured after denial, and "
            "screen_share_status reports sharing=false."
        ),
    ),
)

CASE_BY_ID: Dict[str, CaseSpec] = {c.id: c for c in ACCEPTANCE_CASES}


# ---------------------------------------------------------------------------
# Guardrails & Provenance
# ---------------------------------------------------------------------------

class AcceptancePolicyError(RuntimeError):
    """Raised on safety guardrail or evidence-class/provenance violations."""


def utc_now_iso() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def assert_safe_candidate_app(app_path: Path) -> Path:
    resolved = app_path.expanduser().resolve()
    installed = Path("/Applications/Violet Agent.app").resolve()
    if resolved == installed or str(resolved) == "/Applications/Violet Agent.app":
        raise AcceptancePolicyError(
            "Refusing to run against installed /Applications/Violet Agent.app; "
            "point --app to the staged signed release candidate bundle."
        )
    if not resolved.exists() or not resolved.is_dir():
        raise AcceptancePolicyError(f"Candidate app bundle not found: {resolved}")
    if not (resolved / "Contents" / "Info.plist").is_file():
        raise AcceptancePolicyError(f"Candidate bundle missing Contents/Info.plist: {resolved}")
    return resolved


def assert_safe_support_dir(support_dir: Path) -> Path:
    resolved = support_dir.expanduser().resolve()
    user_live = (Path.home() / "Library" / "Application Support" / "Violet Agent").resolve()
    if resolved == user_live or user_live in resolved.parents:
        raise AcceptancePolicyError(
            "Refusing to use the live user Application Support/Violet Agent directory; "
            "use an isolated temporary or build support directory."
        )
    return resolved


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def collect_candidate_provenance(app_path: Path) -> Dict[str, Any]:
    """Extract exact signed candidate identity (version, build, commit, hashes, signing)."""
    resolved = assert_safe_candidate_app(app_path)
    info_path = resolved / "Contents" / "Info.plist"
    with info_path.open("rb") as fh:
        info = plistlib.load(fh)

    executable_name = str(info.get("CFBundleExecutable") or "Violet Agent")
    binary_path = resolved / "Contents" / "MacOS" / executable_name
    if not binary_path.is_file():
        raise AcceptancePolicyError(f"Candidate executable missing: {binary_path}")

    signing: Dict[str, Any] = {
        "authority": None,
        "team_id": None,
        "cdhash": None,
        "codesign_strict": "UNRUN",
    }
    if sys.platform == "darwin" and shutil.which("codesign"):
        dv = subprocess.run(
            ["codesign", "-dv", "--verbose=4", str(resolved)],
            capture_output=True,
            text=True,
            timeout=20.0,
            check=False,
        )
        combined = (dv.stdout or "") + "\n" + (dv.stderr or "")
        for line in combined.splitlines():
            if line.startswith("Authority=") and signing["authority"] is None:
                signing["authority"] = line.split("=", 1)[1].strip()
            elif line.startswith("TeamIdentifier="):
                signing["team_id"] = line.split("=", 1)[1].strip()
            elif line.startswith("CDHash="):
                signing["cdhash"] = line.split("=", 1)[1].strip()

    return {
        "app_name": resolved.name,
        "bundle_id": str(info.get("CFBundleIdentifier") or ""),
        "version": str(info.get("CFBundleShortVersionString") or ""),
        "build": str(info.get("CFBundleVersion") or ""),
        "source_commit": str(info.get("VioletSourceCommit") or ""),
        "binary_sha256": sha256_file(binary_path),
        "info_plist_sha256": sha256_file(info_path),
        "signing": signing,
        "captured_at_utc": utc_now_iso(),
    }


def validate_evidence_class(case_id: str, supplied_class: str) -> None:
    """Enforce that mock/unit/Preview evidence NEVER satisfies a live_hardware case."""
    if case_id not in CASE_BY_ID:
        raise AcceptancePolicyError(f"Unknown acceptance case: {case_id}")
    if supplied_class not in EVIDENCE_CLASSES:
        raise AcceptancePolicyError(
            f"Invalid evidence_class {supplied_class!r}; expected one of {EVIDENCE_CLASSES}"
        )
    spec = CASE_BY_ID[case_id]
    if spec.required_evidence_class == "live_hardware" and supplied_class != "live_hardware":
        raise AcceptancePolicyError(
            f"Case '{case_id}' requires live_hardware evidence; "
            f"cannot accept '{supplied_class}' (mock or Preview never counts as live hardware)."
        )
    if spec.required_evidence_class == "isolated_preview" and supplied_class not in (
        "isolated_preview",
        "live_hardware",
    ):
        raise AcceptancePolicyError(
            f"Case '{case_id}' requires isolated_preview evidence; cannot accept '{supplied_class}'."
        )


def provenance_staleness_reasons(
    entry: Dict[str, Any],
    *,
    expected_candidate: Dict[str, Any],
    expected_phone_os: Optional[str] = None,
) -> List[str]:
    """Return concrete reasons why a recorded check result is STALE (empty list if fresh)."""
    reasons: List[str] = []
    prov = entry.get("provenance") or {}
    for key in ("version", "build", "binary_sha256"):
        exp = expected_candidate.get(key)
        got = prov.get(key)
        if exp and got != exp:
            reasons.append(f"candidate {key} mismatch (recorded={got!r}, current={exp!r})")
    exp_commit = expected_candidate.get("source_commit")
    got_commit = prov.get("source_commit")
    if exp_commit and got_commit and got_commit != exp_commit:
        reasons.append(
            f"candidate source_commit mismatch (recorded={got_commit!r}, current={exp_commit!r})"
        )
    if entry.get("evidence_class") == "live_hardware" and expected_phone_os:
        got_phone_os = (prov.get("phone_os") or "").strip()
        if not got_phone_os:
            reasons.append("missing phone_os on live_hardware evidence")
        elif got_phone_os != expected_phone_os.strip():
            reasons.append(
                f"phone_os mismatch (recorded={got_phone_os!r}, current={expected_phone_os.strip()!r})"
            )
    return reasons


# ---------------------------------------------------------------------------
# 1.4.13 Unified Chat Store (`chats/history.sqlite3` or earlier JSON)
# ---------------------------------------------------------------------------

def resolve_current_chat_file(path: Path) -> Optional[Path]:
    """Resolve `chats/history.sqlite3` or earlier JSON from a support dir, chats dir, or file."""
    p = path.expanduser().resolve()
    if p.name == "state.json" or p.is_dir():
        folder = p.parent if p.name == "state.json" else (p if p.name == "chats" else p / "chats")
        database = folder / "history.sqlite3"
        if database.is_file():
            return database
    if p.is_file():
        if p.name == "state.json":
            state = json.loads(p.read_text(encoding="utf-8"))
            cur = state.get("current")
            if not cur:
                return None
            target = p.parent / f"{cur}.json"
            return target if target.is_file() else None
        return p

    chats_dir = p if p.name == "chats" else (p / "chats")
    state_path = chats_dir / "state.json"
    if not state_path.is_file():
        return None
    state = json.loads(state_path.read_text(encoding="utf-8"))
    cur = state.get("current")
    if not cur:
        return None
    target = chats_dir / f"{cur}.json"
    return target if target.is_file() else None


def read_current_chat(support_or_chat_path: Path) -> Optional[Dict[str, Any]]:
    """Read the active 1.4.13 ChatFile dict (`lines`, `cards`, `model`, `id`), or None if absent."""
    chat_file = resolve_current_chat_file(support_or_chat_path)
    if chat_file is None:
        return None
    if chat_file.name == "history.sqlite3":
        with closing(sqlite3.connect(chat_file.as_uri() + "?mode=ro", uri=True)) as db:
            db.execute("BEGIN")
            row = db.execute("SELECT id,metadata FROM conversations WHERE active=1").fetchone()
            if row is None:
                return None
            data = json.loads(row[1])
            data["lines"] = [json.loads(payload) for (payload,) in db.execute(
                "SELECT payload FROM messages WHERE conversation=? ORDER BY position", (row[0],)
            )]
            return data
    data = json.loads(chat_file.read_text(encoding="utf-8"))
    return data if isinstance(data, dict) else None


# ---------------------------------------------------------------------------
# Deterministic Audits (Logs, Unified Chats, Overlap, Screenshots, Behavior)
# ---------------------------------------------------------------------------

ROUTE_CODEX_RE = re.compile(r"(?im)(^|\s)route\s*:\s*codex\b")
WEB_RUN_400_RE = re.compile(
    r"(?i)(web\.run.{0,120}(400|reserved|invalid|rejected|unsupported)|"
    r"(400|reserved|invalid|rejected|unsupported).{0,120}web\.run|"
    r"reserved tool name[^\n]*web\.run)"
)
WRONG_MODEL_RE = re.compile(
    r"(?i)(answered with a different model|silent(ly)? (fell back|switched) to|"
    r"model mismatch:\s*requested=)"
)
CAPACITY_ACTIONABLE_RE = re.compile(
    r"(?i)(app space is full|no room|remove (an |some )?app|free (a )?slot|uninstall)"
)
DENIAL_REVOKED_RE = re.compile(
    r"(?i)(denied|revoked|permission.*(off|denied|revoked)|sharing[\"']?\s*[:=]\s*false)"
)
EMU_FAST_REFUSAL_RE = re.compile(
    r"(?i)(refused to ship emu-fast|emu-fast artifact)"
)
WORKSPACE_FALLBACK_RE = re.compile(
    r"(?i)(workspacePath must reside inside a managed workspace|"
    r"app builder couldn['’]t read this project folder|"
    r"builder could not read project folder|"
    r"os-workspace/apps/open/[a-z0-9_-]+)"
)
VBDL1_TIMEOUT_RE = re.compile(
    r"(?i)(shared-ram vbdl1.{0,40}(failed or timed out|timeout))"
)
HOME_OPENING_LINE_RE = re.compile(
    r"(?i)(?:(?P<ts>\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:\d{2}))\s+)?"
    r".*?home:\s*opening\s+(?P<app>[a-z0-9._-]+)\b"
)
TRACEBACK_START_RE = re.compile(r"^\s*Traceback \(most recent call last\):")
APP_TRACE_FILE_RE = re.compile(r'File\s+"?/apps/(?P<app>[a-z0-9._-]+)"?')
PYTHON_ERROR_LINE_RE = re.compile(
    r"^\s*(?:[A-Za-z_][A-Za-z0-9_.]*(?:Error|Exception)|SystemExit)\s*:"
)
NONZERO_EXIT_RE = re.compile(
    r"(?i)\b(?:exit(?:ed\s+with)?\s+status\s*:?\s*)(?P<code>[1-9]\d*)\b"
)


def _parse_iso_utc(value: Any, field_name: str) -> datetime:
    if not isinstance(value, str) or not value.strip():
        raise ValueError(f"Missing or invalid ISO-8601 timestamp for '{field_name}'.")
    raw = value.strip()
    if raw.endswith("Z"):
        raw = raw[:-1] + "+00:00"
    dt = datetime.fromisoformat(raw)
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=timezone.utc)
    return dt.astimezone(timezone.utc)


def _launch_segments(log_text: str) -> List[Dict[str, Any]]:
    """Split device/fogona-host logs into segments starting at each `home: opening <app>` line."""
    lines = log_text.splitlines()
    starts: List[Tuple[int, str, Optional[str]]] = []
    for idx, line in enumerate(lines):
        m = HOME_OPENING_LINE_RE.search(line)
        if m:
            starts.append((idx, m.group("app").strip().lower(), m.group("ts")))
    segments: List[Dict[str, Any]] = []
    for pos, (start_idx, app_name, ts_raw) in enumerate(starts):
        end_idx = starts[pos + 1][0] if pos + 1 < len(starts) else len(lines)
        segments.append(
            {
                "app_name": app_name,
                "timestamp": ts_raw,
                "lines": lines[start_idx:end_idx],
            }
        )
    return segments


def extract_app_launch_exit_failure(
    log_text: str,
    *,
    app_name: Optional[str] = None,
) -> Optional[Dict[str, Any]]:
    """Inspect the latest `home: opening <app>` segment for a Python traceback or non-zero exit."""
    segments = _launch_segments(log_text)
    if not segments:
        return None
    if app_name is not None:
        target = app_name.strip().lower()
        matching = [seg for seg in segments if seg["app_name"] == target]
        if not matching:
            return None
        candidates = [matching[-1]]
    else:
        latest_by_app: Dict[str, Dict[str, Any]] = {}
        for seg in segments:
            latest_by_app[seg["app_name"]] = seg
        candidates = list(latest_by_app.values())

    for seg in candidates:
        seg_lines = seg["lines"]
        trace_start: Optional[int] = None
        trace_end: Optional[int] = None
        error_summary: Optional[str] = None
        exit_status: Optional[int] = None
        has_app_file = False

        for idx, line in enumerate(seg_lines):
            if trace_start is None and TRACEBACK_START_RE.search(line):
                trace_start = idx
            file_match = APP_TRACE_FILE_RE.search(line)
            if file_match:
                has_app_file = True
                if trace_start is None:
                    trace_start = idx
                trace_end = idx
            if PYTHON_ERROR_LINE_RE.search(line):
                error_summary = line.strip()
                if trace_start is None:
                    trace_start = idx
                trace_end = idx
            exit_match = NONZERO_EXIT_RE.search(line)
            if exit_match:
                exit_status = int(exit_match.group("code"))
                if trace_start is None:
                    trace_start = max(0, idx - 3)
                trace_end = idx

        if exit_status is not None or (error_summary is not None and (trace_start is not None or has_app_file)):
            start = trace_start if trace_start is not None else 0
            end = min(len(seg_lines), (trace_end if trace_end is not None else len(seg_lines) - 1) + 1)
            trace_lines = [ln.rstrip() for ln in seg_lines[start:end] if ln.strip()]
            trace = "\n".join(trace_lines[:20])
            return {
                "app_name": seg["app_name"],
                "exit_status": exit_status,
                "error_summary": error_summary or (f"exit status {exit_status}" if exit_status is not None else "crash"),
                "trace": trace,
                "timestamp": seg["timestamp"],
            }
    return None


def audit_text_for_regressions(
    text: str,
    *,
    requested_model: Optional[str] = None,
    actual_model: Optional[str] = None,
    check_user_visible_route_leak: bool = True,
) -> Dict[str, Any]:
    """Audit chat/agent/builder text for known 1.4.13 everyday-usage regressions."""
    findings: List[Dict[str, Any]] = []
    if check_user_visible_route_leak:
        for m in ROUTE_CODEX_RE.finditer(text):
            findings.append(
                {
                    "kind": "route_codex_leakage",
                    "excerpt": text[max(0, m.start() - 24) : min(len(text), m.end() + 48)].strip(),
                }
            )
    for m in WEB_RUN_400_RE.finditer(text):
        findings.append(
            {
                "kind": "web_run_builder_rejection",
                "excerpt": text[max(0, m.start() - 24) : min(len(text), m.end() + 48)].strip(),
            }
        )
    for m in WRONG_MODEL_RE.finditer(text):
        findings.append(
            {
                "kind": "wrong_model_indicator",
                "excerpt": text[max(0, m.start() - 24) : min(len(text), m.end() + 48)].strip(),
            }
        )
    for m in WORKSPACE_FALLBACK_RE.finditer(text):
        findings.append(
            {
                "kind": "managed_workspace_build_fallback",
                "excerpt": text[max(0, m.start() - 24) : min(len(text), m.end() + 48)].strip(),
            }
        )
    for m in VBDL1_TIMEOUT_RE.finditer(text):
        findings.append(
            {
                "kind": "vbdl1_capacity_timeout",
                "excerpt": text[max(0, m.start() - 24) : min(len(text), m.end() + 48)].strip(),
            }
        )
    launch_failure = extract_app_launch_exit_failure(text)
    if launch_failure is not None:
        findings.append(
            {
                "kind": "app_immediate_exit",
                "app_name": launch_failure["app_name"],
                "exit_status": launch_failure["exit_status"],
                "error": launch_failure["error_summary"],
                "trace": launch_failure["trace"],
                "excerpt": launch_failure["trace"].replace("\n", " | ")[:240],
            }
        )
    if requested_model and actual_model:
        req_norm = requested_model.strip().lower()
        act_norm = actual_model.strip().lower()
        if req_norm and act_norm and req_norm != act_norm:
            findings.append(
                {
                    "kind": "silent_wrong_model",
                    "requested_model": requested_model,
                    "actual_model": actual_model,
                }
            )
    return {"ok": len(findings) == 0, "findings": findings}


def audit_unified_chat(
    support_or_chat_path: Path,
    *,
    requested_model: Optional[str] = None,
) -> Dict[str, Any]:
    """Audit 1.4.13 `chats/history.sqlite3` or earlier JSON (lines, cards, model)."""
    chat = read_current_chat(support_or_chat_path)
    if chat is None:
        return {
            "ok": False,
            "findings": [{"kind": "missing_chat_store", "path": str(support_or_chat_path)}],
            "assistant_message_count": 0,
            "card_count": 0,
        }
    assistant_texts: List[str] = []
    for line in chat.get("lines") or []:
        if isinstance(line, dict) and line.get("user") is False:
            assistant_texts.append(str(line.get("text") or ""))
    card_texts: List[str] = []
    for card in chat.get("cards") or []:
        if isinstance(card, dict):
            card_texts.append(str(card.get("words") or ""))

    model_obj = chat.get("model")
    actual_model: Optional[str] = None
    if isinstance(model_obj, dict):
        actual_model = str(model_obj.get("model") or model_obj.get("kind") or "") or None

    combined = "\n".join(assistant_texts + card_texts)
    res = audit_text_for_regressions(
        combined,
        requested_model=requested_model,
        actual_model=actual_model,
        check_user_visible_route_leak=True,
    )
    res["chat_id"] = chat.get("id")
    res["assistant_message_count"] = len(assistant_texts)
    res["card_count"] = len(card_texts)
    res["recorded_model"] = actual_model
    return res


def check_capacity_failure_actionable(
    failure_text: str,
    *,
    apps_before: Sequence[str],
    apps_after: Sequence[str],
    data_before: Optional[Dict[str, Any]] = None,
    data_after: Optional[Dict[str, Any]] = None,
) -> Dict[str, Any]:
    """Verify an at-capacity install failure is actionable and preserves existing apps & data."""
    issues: List[str] = []
    if not CAPACITY_ACTIONABLE_RE.search(failure_text or ""):
        issues.append(
            "Capacity failure message is not actionable (expected mention of full app space / removing an app)."
        )
    missing_apps = sorted(set(apps_before) - set(apps_after))
    if missing_apps:
        issues.append(f"Existing apps were lost on capacity failure: {missing_apps}")
    if data_before is not None and data_after is not None and data_before != data_after:
        issues.append("Existing app data changed or was lost during capacity failure.")
    return {"ok": len(issues) == 0, "issues": issues}


def check_overlapping_chat_boxes(
    boxes: Sequence[Dict[str, Any]],
    *,
    min_overlap_px: float = 2.0,
) -> Dict[str, Any]:
    """Detect overlapping chat message/composer bounding boxes."""
    normalized: List[Tuple[str, float, float, float, float]] = []
    for idx, item in enumerate(boxes):
        label = str(item.get("id") or item.get("identifier") or f"item_{idx}")
        fr = item.get("frame")
        if isinstance(fr, dict):
            x = float(fr.get("x", 0.0))
            y = float(fr.get("y", 0.0))
            w = float(fr.get("width", fr.get("w", 0.0)))
            h = float(fr.get("height", fr.get("h", 0.0)))
        elif isinstance(fr, (list, tuple)) and len(fr) == 4:
            x, y, w, h = (float(fr[0]), float(fr[1]), float(fr[2]), float(fr[3]))
        else:
            continue
        if w <= 0.0 or h <= 0.0:
            continue
        normalized.append((label, x, y, x + w, y + h))

    overlaps: List[Dict[str, Any]] = []
    for i in range(len(normalized)):
        id_a, ax0, ay0, ax1, ay1 = normalized[i]
        for j in range(i + 1, len(normalized)):
            id_b, bx0, by0, bx1, by1 = normalized[j]
            ox = min(ax1, bx1) - max(ax0, bx0)
            oy = min(ay1, by1) - max(ay0, by0)
            if ox >= min_overlap_px and oy >= min_overlap_px:
                overlaps.append(
                    {
                        "a": id_a,
                        "b": id_b,
                        "overlap_x": round(ox, 2),
                        "overlap_y": round(oy, 2),
                    }
                )
    return {
        "ok": len(overlaps) == 0,
        "checked_count": len(normalized),
        "overlaps": overlaps,
    }


def png_image_metrics(png_bytes: bytes) -> Dict[str, Any]:
    """Compute basic non-blank / variance metrics for a PNG screenshot."""
    w, h, rgb = decode_png_rgb(png_bytes)
    stride = max(1, (w * h) // 4096)
    lumas: List[float] = []
    quant_colors = set()
    for px_idx in range(0, w * h, stride):
        off = px_idx * 3
        r, g, b = rgb[off], rgb[off + 1], rgb[off + 2]
        lumas.append(0.2126 * r + 0.7152 * g + 0.0722 * b)
        quant_colors.add((r >> 4, g >> 4, b >> 4))
    mean_luma = sum(lumas) / float(max(1, len(lumas)))
    var_luma = sum((v - mean_luma) ** 2 for v in lumas) / float(max(1, len(lumas)))
    std_luma = math.sqrt(var_luma)
    non_blank = (std_luma >= 4.0 and len(quant_colors) >= 4) or (
        mean_luma >= 8.0 and len(quant_colors) >= 6
    )
    return {
        "width": w,
        "height": h,
        "mean_luma": round(mean_luma, 2),
        "std_luma": round(std_luma, 2),
        "quantized_colors": len(quant_colors),
        "non_blank": non_blank,
        "sha256": hashlib.sha256(png_bytes).hexdigest(),
    }


def png_mae(png_a: bytes, png_b: bytes) -> float:
    """Mean absolute RGB error between two PNGs (0..255)."""
    wa, ha, ra = decode_png_rgb(png_a)
    wb, hb, rb = decode_png_rgb(png_b)
    if (wa, ha) != (wb, hb):
        return 255.0
    if not ra:
        return 0.0
    return sum(abs(a - b) for a, b in zip(ra, rb)) / float(len(ra))


def audit_before_after_screenshots(
    label: str,
    before_path: Path,
    after_path: Path,
    *,
    min_change_mae: float = 0.5,
) -> Dict[str, Any]:
    """Verify two screenshots are non-blank and visibly distinct (proves current vs old frame)."""
    issues: List[str] = []
    if not before_path.is_file():
        issues.append(f"{label}: missing before screenshot {before_path}")
    if not after_path.is_file():
        issues.append(f"{label}: missing after screenshot {after_path}")
    if issues:
        return {"ok": False, "label": label, "issues": issues}

    raw_b = before_path.read_bytes()
    raw_a = after_path.read_bytes()
    mb = png_image_metrics(raw_b)
    ma = png_image_metrics(raw_a)
    if not mb["non_blank"]:
        issues.append(f"{label}: before screenshot appears blank/solid ({before_path.name})")
    if not ma["non_blank"]:
        issues.append(f"{label}: after screenshot appears blank/solid ({after_path.name})")
    mae = round(png_mae(raw_b, raw_a), 2)
    if mb["sha256"] == ma["sha256"] or mae < min_change_mae:
        issues.append(
            f"{label}: after screenshot did not visibly change vs before "
            f"(MAE={mae:.2f} < {min_change_mae:.2f}; possible stale screenshot)"
        )
    return {
        "ok": len(issues) == 0,
        "label": label,
        "mae": mae,
        "before": mb,
        "after": ma,
        "issues": issues,
    }


def audit_os_edit_restoration(
    baseline_path: Path,
    edited_path: Path,
    restored_path: Path,
    *,
    min_edit_mae: float = 0.5,
    max_restore_mae: float = 5.0,
) -> Dict[str, Any]:
    """Verify baseline -> edited (visible change) -> restored (matches baseline) PNG proof."""
    issues: List[str] = []
    for name, p in (("baseline", baseline_path), ("edited", edited_path), ("restored", restored_path)):
        if not p.is_file():
            issues.append(f"Missing {name} screenshot: {p}")
    if issues:
        return {"ok": False, "issues": issues}

    raw_base = baseline_path.read_bytes()
    raw_edit = edited_path.read_bytes()
    raw_rest = restored_path.read_bytes()
    m_base = png_image_metrics(raw_base)
    m_edit = png_image_metrics(raw_edit)
    m_rest = png_image_metrics(raw_rest)
    for name, m in (("baseline", m_base), ("edited", m_edit), ("restored", m_rest)):
        if not m["non_blank"]:
            issues.append(f"{name} screenshot appears blank/solid")

    mae_edit = round(png_mae(raw_base, raw_edit), 2)
    mae_rest = round(png_mae(raw_base, raw_rest), 2)
    if m_base["sha256"] == m_edit["sha256"] or mae_edit < min_edit_mae:
        issues.append(
            f"Edited frame did not visibly differ from baseline (MAE={mae_edit:.2f} < {min_edit_mae:.2f})"
        )
    if mae_rest > max_restore_mae or mae_rest >= mae_edit:
        issues.append(
            f"Restored frame did not revert to baseline (mae_restored={mae_rest:.2f}, mae_edited={mae_edit:.2f})"
        )
    return {
        "ok": len(issues) == 0,
        "mae_edited_vs_baseline": mae_edit,
        "mae_restored_vs_baseline": mae_rest,
        "issues": issues,
    }


def audit_screen_share_sequence(
    stage_paths: Dict[str, Path],
    *,
    required_stages: Sequence[str] = REQUIRED_SCREEN_SHARE_STAGES,
    min_transition_mae: float = 2.0,
) -> Dict[str, Any]:
    """Verify on-demand screen-share frames are present, non-blank, and current/distinct."""
    issues: List[str] = []
    frames: Dict[str, Dict[str, Any]] = {}
    loaded: Dict[str, bytes] = {}

    for stage in required_stages:
        p = stage_paths.get(stage)
        if p is None or not p.is_file():
            issues.append(f"Missing screen-share frame for required stage '{stage}'")
            continue
        raw = p.read_bytes()
        metrics = png_image_metrics(raw)
        metrics["path"] = str(p)
        frames[stage] = metrics
        loaded[stage] = raw
        if not metrics["non_blank"]:
            issues.append(
                f"Stage '{stage}' frame appears blank/solid "
                f"(mean_luma={metrics['mean_luma']}, std_luma={metrics['std_luma']}, "
                f"colors={metrics['quantized_colors']})"
            )

    transitions: List[Dict[str, Any]] = []
    present_order = [s for s in required_stages if s in loaded]
    for prev_s, next_s in zip(present_order, present_order[1:]):
        diff = round(png_mae(loaded[prev_s], loaded[next_s]), 2)
        distinct = diff >= min_transition_mae and frames[prev_s]["sha256"] != frames[next_s]["sha256"]
        transitions.append(
            {"from": prev_s, "to": next_s, "mae": diff, "distinct": distinct}
        )
        if not distinct:
            issues.append(
                f"Screen-share frame did not update between '{prev_s}' and '{next_s}' "
                f"(MAE={diff:.2f} < {min_transition_mae:.2f}); possible stale capture."
            )

    return {
        "ok": len(issues) == 0,
        "frames": frames,
        "transitions": transitions,
        "issues": issues,
    }


def audit_behavior_proof(proof_path: Path) -> Dict[str, Any]:
    """Validate structured functional-behavior proof JSON for a generated app.

    Requires proof that the generated app actually performed what was requested
    (e.g. score progression + saved-score persistence for a game, or audible
    playback verification for a music app), not merely that it launched.
    """
    issues: List[str] = []
    if not proof_path.is_file():
        return {"ok": False, "issues": [f"Missing behavior proof JSON: {proof_path}"]}
    data = json.loads(proof_path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        return {"ok": False, "issues": ["Behavior proof JSON must be an object."]}
    for field in ("requested_behavior", "observed_outcome"):
        if not str(data.get(field) or "").strip():
            issues.append(f"Behavior proof missing non-empty '{field}'")
    if data.get("verified") is not True:
        issues.append("Behavior proof must explicitly record 'verified': true")
    if data.get("launch_only") is True:
        issues.append("Launch-only check does not prove requested app behavior.")
    return {"ok": len(issues) == 0, "proof": data, "issues": issues}


def audit_python_to_native_promotion(
    proof_path: Path,
    *,
    log_texts: Sequence[str] = (),
) -> Dict[str, Any]:
    """Validate that a Python app replaced by a native Preview build shipped the new native version.

    Catches both `emu-fast` Send-to-Phone refusals and silent re-install of the old Python payload.
    """
    issues: List[str] = []
    if not proof_path.is_file():
        return {"ok": False, "issues": [f"Missing promotion proof JSON: {proof_path}"]}
    data = json.loads(proof_path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        return {"ok": False, "issues": ["Promotion proof JSON must be an object."]}

    app_name = str(data.get("app_name") or "").strip()
    before_fmt = str(data.get("before_format") or "").strip().lower()
    after_fmt = str(data.get("after_format") or "").strip().lower()
    before_sha = str(data.get("before_sha256") or "").strip()
    after_sha = str(data.get("after_sha256") or "").strip()
    after_artifact = str(data.get("after_artifact_path") or "").strip()

    if not app_name:
        issues.append("Promotion proof missing 'app_name'.")
    if before_fmt != "python":
        issues.append(f"Expected before_format='python', got {before_fmt!r}.")
    if after_fmt not in ("native", "elf", "aarch64", "rust"):
        issues.append(f"Expected native after_format ('native'/'elf'/'aarch64'/'rust'), got {after_fmt!r}.")
    if not before_sha or not after_sha:
        issues.append("Promotion proof requires both 'before_sha256' and 'after_sha256'.")
    elif before_sha == after_sha:
        issues.append("after_sha256 matches before_sha256; phone still has the old Python payload.")
    if "emu-fast" in after_artifact.lower():
        issues.append(f"after_artifact_path points to simulator-only emu-fast build: {after_artifact}")
    if data.get("verified_on_phone") is not True:
        issues.append("Promotion proof must record 'verified_on_phone': true.")

    for txt in log_texts:
        if EMU_FAST_REFUSAL_RE.search(txt):
            issues.append("Log shows Send-to-Phone refused an emu-fast artifact.")
        if app_name and f"installed {app_name.lower()}: true" in txt.lower():
            # Ensure the final install timing line for this app was not still language="python"
            matching = [
                ln for ln in txt.splitlines()
                if "timing" in ln.lower() and app_name.lower() in ln.lower()
            ]
            if matching and '"language":"python"' in matching[-1].replace(" ", "").lower():
                issues.append(
                    f"Latest install timing line for '{app_name}' still reports language=python."
                )

    return {"ok": len(issues) == 0, "proof": data, "issues": issues}


# ---------------------------------------------------------------------------
# Automated Runners (Reusing Existing companion/mac & tools/ui_eval Scripts)
# ---------------------------------------------------------------------------

def run_candidate_bundle_integrity(app_path: Path, out_dir: Path) -> Dict[str, Any]:
    """Run codesign verify, scan_macos_bundle.py, and check_app_starts.py on candidate."""
    t0 = time.monotonic()
    provenance = collect_candidate_provenance(app_path)
    checks: Dict[str, Any] = {}
    issues: List[str] = []

    if sys.platform == "darwin" and shutil.which("codesign"):
        cs = subprocess.run(
            ["codesign", "--verify", "--deep", "--strict", "--verbose=2", str(app_path)],
            capture_output=True,
            text=True,
            timeout=60.0,
            check=False,
        )
        checks["codesign_verify_strict"] = "PASS" if cs.returncode == 0 else "FAIL"
        provenance["signing"]["codesign_strict"] = checks["codesign_verify_strict"]
        if cs.returncode != 0:
            issues.append(f"codesign --verify --strict failed: {(cs.stderr or cs.stdout).strip()[:300]}")
    else:
        checks["codesign_verify_strict"] = "SKIPPED_NON_DARWIN"

    scan_script = _REPO_ROOT / "companion" / "mac" / "scripts" / "scan_macos_bundle.py"
    scan_json = out_dir / "bundle-scan.json"
    if scan_script.is_file():
        sc = subprocess.run(
            [sys.executable, str(scan_script), str(app_path), "--verify-signed", "--json-out", str(scan_json)],
            capture_output=True,
            text=True,
            timeout=120.0,
            check=False,
        )
        checks["scan_macos_bundle"] = "PASS" if sc.returncode == 0 else "FAIL"
        if sc.returncode != 0:
            issues.append(f"scan_macos_bundle.py failed: {(sc.stderr or sc.stdout).strip()[:300]}")
    else:
        checks["scan_macos_bundle"] = "MISSING_SCRIPT"
        issues.append(f"Missing {scan_script}")

    start_script = _REPO_ROOT / "companion" / "mac" / "scripts" / "check_app_starts.py"
    if start_script.is_file():
        st = subprocess.run(
            [sys.executable, str(start_script), str(app_path)],
            capture_output=True,
            text=True,
            timeout=120.0,
            check=False,
        )
        checks["check_app_starts"] = "PASS" if st.returncode == 0 else "FAIL"
        if st.returncode != 0:
            issues.append(f"check_app_starts.py failed: {(st.stderr or st.stdout).strip()[:300]}")
    else:
        checks["check_app_starts"] = "MISSING_SCRIPT"
        issues.append(f"Missing {start_script}")

    return {
        "status": "PASS" if not issues else "FAIL",
        "evidence_class": "static_bundle",
        "provenance": provenance,
        "checks": checks,
        "issues": issues,
        "artifacts": [str(scan_json)] if scan_json.is_file() else [],
        "elapsed_s": round(time.monotonic() - t0, 2),
        "updated_at_utc": utc_now_iso(),
    }


def _targeted_host_test_specs() -> List[Dict[str, Any]]:
    """Safe targeted offline regression tests (explicitly excluding MacChatHost)."""
    mac = _REPO_ROOT / "companion" / "mac"
    va = mac / "VioletAgent"
    tests = mac / "Tests"
    voice_tests = mac / "voice" / "violet_voice" / "tests"
    return [
        {
            "name": "test_local_inkling.py",
            "kind": "python_unittest",
            "file": voice_tests / "test_local_inkling.py",
        },
        {
            "name": "test_phone.py",
            "kind": "python_unittest",
            "file": voice_tests / "test_phone.py",
        },
        {
            "name": "AppLanguagePolicyHost",
            "kind": "swift_host",
            "sources": [va / "AppLanguagePolicy.swift", tests / "AppLanguagePolicyHost.swift"],
        },
        {
            "name": "CodexBuilderPermissionsHost",
            "kind": "swift_host",
            "sources": [va / (name + ".swift") for name in (
                "AppModel", "AppModelCodex", "ChatLock", "Codex", "CodexDirectTools", "CodexLogin",
            )] + [tests / "CodexBuilderPermissionsHost.swift"],
        },
        {
            "name": "PhoneTwinSyncHost",
            "kind": "swift_host",
            "sources": [va / (name + ".swift") for name in (
                "AgentIsolation", "EmulatorCPIO", "EmulatorShmRing", "BundledEmulator",
                "EmulatorOSStore", "AppLanguagePolicy", "CapabilityCatalog", "CapabilityRuntime", "EmulatorControlServer",
                "PromotionService", "PhoneTwinSync",
            )] + [tests / "PhoneTwinSyncHost.swift"],
        },
        {
            "name": "BuildPlaceHost",
            "kind": "swift_host",
            "sources": [va / (name + ".swift") for name in (
                "BuildPlace", "AppLanguagePolicy", "BuildCardSource", "BroBuildReceipt",
            )] + [tests / "BuildPlaceHost.swift"],
        },
        {
            "name": "PhoneChatsHost",
            "kind": "swift_host",
            "sources": [va / (name + ".swift") for name in (
                "AgentIsolation", "BuildPlace", "AppLanguagePolicy", "BuildCardSource", "UnifiedChatStore", "ChatDatabase", "TaskLifecycle", "PhoneChats",
            )] + [tests / "PhoneChatsHost.swift"],
        },
        {
            "name": "ModelSelectionHost",
            "kind": "swift_host",
            "sources": [va / (name + ".swift") for name in (
                "AgentIsolation", "ModelSelection", "AppModel", "AppModelCodex", "ChatLock",
                "Codex", "CodexDirectTools", "CodexLogin",
            )] + [tests / "ChatLockFake.swift", tests / "ModelSelectionHost.swift"],
            "skip_unless_standalone": False,
        },
    ]


def _provider_host_test_specs() -> List[Dict[str, Any]]:
    """Read only the two named provider manifests without importing the broad runner."""
    import ast
    runner = ast.parse((_REPO_ROOT / "tools" / "run_unit_tests.py").read_text())
    va = _REPO_ROOT / "companion" / "mac" / "VioletAgent"
    ts = va.parent / "Tests"
    found = []
    for node in ast.walk(runner):
        if not isinstance(node, ast.Tuple) or len(node.elts) < 2:
            continue
        name = node.elts[0]
        if not isinstance(name, ast.Constant) or name.value not in ("ClaudeCodeHost", "AntigravityHost"):
            continue
        paths = []
        for path_node in node.elts[1].elts:
            if not (isinstance(path_node, ast.BinOp) and isinstance(path_node.op, ast.Div)
                    and isinstance(path_node.left, ast.Name) and path_node.left.id in ("va", "ts")
                    and isinstance(path_node.right, ast.Constant) and isinstance(path_node.right.value, str)):
                raise AcceptancePolicyError("Unexpected provider test source manifest")
            paths.append((va if path_node.left.id == "va" else ts) / path_node.right.value)
        found.append({"name": name.value, "kind": "swift_host", "sources": paths})
    if {x["name"] for x in found} != {"ClaudeCodeHost", "AntigravityHost"}:
        raise AcceptancePolicyError("Missing provider test manifest")
    return found


def run_targeted_host_regressions(candidate_provenance: Dict[str, Any]) -> Dict[str, Any]:
    """Run safe targeted offline host/voice regression tests (never MacChatHost)."""
    t0 = time.monotonic()
    results: Dict[str, Any] = {}
    issues: List[str] = []

    for spec in _targeted_host_test_specs() + _provider_host_test_specs():
        name = spec["name"]
        if name in FORBIDDEN_HOST_TESTS:
            raise AcceptancePolicyError(f"Refusing to run forbidden recursive test: {name}")
        if spec["kind"] == "python_unittest":
            test_file: Path = spec["file"]
            if not test_file.is_file():
                results[name] = {"status": "FAIL", "error": f"Missing {test_file}"}
                issues.append(f"Missing {test_file}")
                continue
            env = dict(os.environ)
            voice_root = str(_REPO_ROOT / "companion" / "mac" / "voice")
            env["PYTHONPATH"] = voice_root + (":" + env["PYTHONPATH"] if env.get("PYTHONPATH") else "")
            proc = subprocess.run(
                [sys.executable, "-m", "unittest", str(test_file)],
                capture_output=True,
                text=True,
                env=env,
                timeout=60.0,
                check=False,
            )
            ok = proc.returncode == 0
            results[name] = {
                "status": "PASS" if ok else "FAIL",
                "summary": (proc.stderr or proc.stdout).strip().splitlines()[-1:] or [""],
            }
            if not ok:
                issues.append(f"{name} failed: {(proc.stderr or proc.stdout).strip()[-300:]}")
        elif spec["kind"] == "swift_host":
            if sys.platform != "darwin" or not shutil.which("swiftc"):
                results[name] = {"status": "SKIPPED", "reason": "swiftc unavailable"}
                continue
            sources = [str(p) for p in spec["sources"]]
            if not all(Path(s).is_file() for s in sources):
                results[name] = {"status": "FAIL", "error": f"Missing sources for {name}"}
                issues.append(f"Missing sources for {name}")
                continue
            with tempfile.TemporaryDirectory(prefix="violet-host-test-") as td:
                out_bin = Path(td) / name
                comp = subprocess.run(
                    ["swiftc", *sources, "-o", str(out_bin)],
                    capture_output=True,
                    text=True,
                    timeout=60.0,
                    check=False,
                )
                if comp.returncode != 0:
                    comp = subprocess.run(
                        ["swiftc", "-parse-as-library", *sources, "-o", str(out_bin)],
                        capture_output=True,
                        text=True,
                        timeout=60.0,
                        check=False,
                    )
                if comp.returncode != 0:
                    if spec.get("skip_unless_standalone"):
                        results[name] = {
                            "status": "SKIPPED",
                            "reason": "requires module set from tools/run_unit_tests.py",
                        }
                        continue
                    results[name] = {
                        "status": "FAIL",
                        "error": (comp.stderr or comp.stdout).strip()[-300:],
                    }
                    issues.append(f"{name} compile failed")
                    continue
                runp = subprocess.run([str(out_bin)], capture_output=True, text=True, timeout=60.0, check=False)
                ok = runp.returncode == 0
                results[name] = {"status": "PASS" if ok else "FAIL"}
                if not ok:
                    issues.append(f"{name} failed: {(runp.stderr or runp.stdout).strip()[-300:]}")

    results["MacChatHost"] = {
        "status": "SKIPPED",
        "reason": "Explicitly excluded (historical recursive test).",
    }
    return {
        "status": "PASS" if not issues else "FAIL",
        "evidence_class": "host_unit",
        "provenance": dict(candidate_provenance),
        "tests": results,
        "issues": issues,
        "artifacts": [],
        "elapsed_s": round(time.monotonic() - t0, 2),
        "updated_at_utc": utc_now_iso(),
    }


def _launch_isolated_candidate(
    app_path: Path,
    support_dir: Path,
    *,
    codex_home: Optional[Path] = None,
    extra_args: Optional[List[str]] = None,
) -> Tuple[int, EmulatorControlClient]:
    """Launch exact signed candidate passively in an isolated --support-dir."""
    assert_safe_candidate_app(app_path)
    assert_safe_support_dir(support_dir)
    support_dir.mkdir(parents=True, exist_ok=True)
    ctl_json = support_dir / "emulator" / "control.json"
    if ctl_json.exists():
        ctl_json.unlink()

    cmd = ["open", "-g", "-n"]
    if codex_home is not None:
        cmd.extend(["--env", f"VIOLET_AGENT_CODEX_HOME={codex_home}"])
    cmd.append(str(app_path))
    args = ["--support-dir", str(support_dir), "--no-speech"]
    if extra_args:
        args.extend(extra_args)
    cmd.append("--args")
    cmd.extend(args)
    subprocess.run(cmd, check=True)

    wait_until(ctl_json.exists, timeout_s=35.0, poll_interval_s=0.2, description="isolated control.json")
    pid = int(json.loads(ctl_json.read_text(encoding="utf-8")).get("pid") or 0)
    ctl = EmulatorControlClient.from_control_json(ctl_json)
    return pid, ctl


def _stop_pid_cleanly(pid: int) -> None:
    if pid <= 0:
        return
    try:
        os.kill(pid, signal.SIGTERM)
    except ProcessLookupError:
        return
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return
        time.sleep(0.2)
    try:
        os.kill(pid, signal.SIGKILL)
    except ProcessLookupError:
        pass


def run_preview_reversible_os_edit(
    app_path: Path,
    out_dir: Path,
    candidate_provenance: Dict[str, Any],
    *,
    codex_home: Optional[Path] = None,
) -> Dict[str, Any]:
    """Run reversible isolated OS visual edit in Preview only (never promote to physical phone)."""
    t0 = time.monotonic()
    support_dir = assert_safe_support_dir(out_dir / "preview-support-os-edit")
    if support_dir.exists():
        shutil.rmtree(support_dir)
    evidence_dir = out_dir / "evidence"
    evidence_dir.mkdir(parents=True, exist_ok=True)

    app_pid = 0
    issues: List[str] = []
    artifacts: List[str] = []
    audits: Dict[str, Any] = {}
    try:
        app_pid, ctl = _launch_isolated_candidate(
            app_path, support_dir, codex_home=codex_home
        )
        st = ctl.get_json("/v1/status")
        if not st.get("running"):
            ctl.request("POST", "/v1/start", {})
        wait_until(
            lambda: (lambda s: s if s.get("running") and s.get("ramAttached") else None)(ctl.get_json("/v1/status")),
            timeout_s=60.0,
            poll_interval_s=0.5,
            description="Preview emulator running & ramAttached",
        )
        base_png = ctl.screenshot_png("ram")
        base_path = evidence_dir / "preview_home_baseline.png"
        base_path.write_bytes(base_png)
        artifacts.append(str(base_path))

        def send_edit() -> Any:
            code, body, _ = ctl.request(
                "POST",
                "/v1/ui/mac/send-chat",
                {
                    "text": (
                        "In Preview only (do not promote to any physical phone), make a reversible "
                        "Home OS visual edit: tint the Home top accent bar below the status bar to "
                        "warm gold/amber, apply it in Preview, and reply once verified on screen."
                    ),
                },
                timeout_s=30.0,
            )
            obj = json.loads(body.decode("utf-8"))
            return obj if code == 200 and obj.get("sent") else None

        wait_until(send_edit, timeout_s=30.0, poll_interval_s=1.5, description="MacChat ready")

        deadline = time.monotonic() + 240.0
        reply_text = ""
        while time.monotonic() < deadline:
            chat = read_current_chat(support_dir)
            if chat is not None:
                chat_audit = audit_unified_chat(support_dir)
                if not chat_audit["ok"]:
                    issues.append(f"Chat regression detected during OS edit: {chat_audit['findings']}")
                    break
                lines = chat.get("lines") or []
                if len(lines) >= 2 and lines[-1].get("user") is False:
                    txt = str(lines[-1].get("text") or "")
                    low = txt.lower()
                    if any(k in low for k in ("verified", "visible", "applied", "gold", "amber")) and not low.startswith(("i'll", "i’ll")):
                        reply_text = txt
                        break
            time.sleep(2.0)

        if not reply_text:
            issues.append("Timed out waiting for Preview OS edit completion reply in the active chat.")

        edited_png = ctl.screenshot_png("ram")
        edited_path = evidence_dir / "preview_home_edited.png"
        edited_path.write_bytes(edited_png)
        artifacts.append(str(edited_path))

        ctl.request("POST", "/v1/os/reset", {"reboot": True}, timeout_s=30.0)
        wait_until(
            lambda: (lambda s: s if s.get("running") and s.get("ramAttached") else None)(ctl.get_json("/v1/status")),
            timeout_s=60.0,
            poll_interval_s=0.5,
            description="Preview emulator back up after /v1/os/reset",
        )
        restored_png = ctl.screenshot_png("ram")
        restored_path = evidence_dir / "preview_home_restored.png"
        restored_path.write_bytes(restored_png)
        artifacts.append(str(restored_path))

        restore_audit = audit_os_edit_restoration(base_path, edited_path, restored_path)
        audits["os_edit_restoration"] = restore_audit
        if not restore_audit["ok"]:
            issues.extend(restore_audit["issues"])
    except Exception as exc:
        issues.append(str(exc))
    finally:
        _stop_pid_cleanly(app_pid)

    return {
        "status": "PASS" if not issues else "FAIL",
        "evidence_class": "isolated_preview",
        "provenance": dict(candidate_provenance),
        "audits": audits,
        "issues": issues,
        "artifacts": artifacts,
        "elapsed_s": round(time.monotonic() - t0, 2),
        "updated_at_utc": utc_now_iso(),
    }


def run_preview_capacity_script(
    script_path: Path,
    app_path: Path,
    out_dir: Path,
    candidate_provenance: Dict[str, Any],
) -> Dict[str, Any]:
    """Invoke an external isolated Preview capacity script if provided."""
    t0 = time.monotonic()
    support_dir = assert_safe_support_dir(out_dir / "preview-support-capacity")
    proc = subprocess.run(
        [
            sys.executable,
            str(script_path.expanduser().resolve()),
            "--app",
            str(app_path),
            "--support-dir",
            str(support_dir),
            "--out-dir",
            str(out_dir / "capacity-evidence"),
        ],
        capture_output=True,
        text=True,
        timeout=600.0,
        check=False,
    )
    ok = proc.returncode == 0
    issues = [] if ok else [f"Capacity script exited {proc.returncode}: {(proc.stderr or proc.stdout).strip()[-300:]}"]
    return {
        "status": "PASS" if ok else "FAIL",
        "evidence_class": "isolated_preview",
        "provenance": dict(candidate_provenance),
        "issues": issues,
        "artifacts": [str(out_dir / "capacity-evidence")],
        "elapsed_s": round(time.monotonic() - t0, 2),
        "updated_at_utc": utc_now_iso(),
    }


# ---------------------------------------------------------------------------
# Report Building, Verification & Markdown Summary
# ---------------------------------------------------------------------------

def make_unrun_entry(spec: CaseSpec) -> Dict[str, Any]:
    return {
        "status": "UNRUN",
        "evidence_class": None,
        "required_evidence_class": spec.required_evidence_class,
        "title": spec.title,
        "covers": list(spec.covers),
        "provenance": {},
        "issues": ["Not yet executed for this candidate."],
        "artifacts": [],
        "updated_at_utc": None,
    }


def evaluate_report(
    report: Dict[str, Any],
    *,
    expected_candidate: Optional[Dict[str, Any]] = None,
    expected_phone_os: Optional[str] = None,
) -> Dict[str, Any]:
    """Re-evaluate every case for missing/unrun, stale provenance, or evidence-class violation."""
    candidate = expected_candidate or report.get("candidate") or {}
    phone_os = expected_phone_os if expected_phone_os is not None else report.get("target_phone_os")
    cases_in = report.get("cases") or {}
    evaluated_cases: Dict[str, Dict[str, Any]] = {}
    counts = {s: 0 for s in VALID_STATUSES}

    for spec in ACCEPTANCE_CASES:
        raw = dict(cases_in.get(spec.id) or make_unrun_entry(spec))
        raw["required_evidence_class"] = spec.required_evidence_class
        raw["title"] = spec.title
        raw["covers"] = list(spec.covers)
        status = str(raw.get("status") or "UNRUN")
        issues = list(raw.get("issues") or [])
        ev_class = raw.get("evidence_class")

        if status not in VALID_STATUSES:
            status = "FAIL"
            issues.append(f"Invalid status value: {raw.get('status')!r}")

        if status == "PASS":
            try:
                validate_evidence_class(spec.id, str(ev_class or ""))
            except AcceptancePolicyError as err:
                status = "FAIL"
                issues.append(str(err))

        if status == "PASS" and candidate:
            stale_reasons = provenance_staleness_reasons(
                raw,
                expected_candidate=candidate,
                expected_phone_os=phone_os,
            )
            if stale_reasons:
                status = "STALE"
                issues.extend(stale_reasons)

        raw["status"] = status
        raw["issues"] = issues
        evaluated_cases[spec.id] = raw
        counts[status] = counts.get(status, 0) + 1

    if counts["FAIL"] > 0:
        verdict = "FAIL"
    elif counts["UNRUN"] > 0 or counts["STALE"] > 0 or counts["BLOCKED"] > 0:
        verdict = "INCOMPLETE"
    else:
        verdict = "PASS"

    out = dict(report)
    out["schema"] = SCHEMA_VERSION
    out["candidate"] = candidate
    out["target_phone_os"] = phone_os
    out["cases"] = evaluated_cases
    out["summary"] = {
        "verdict": verdict,
        "counts": counts,
        "total_cases": len(ACCEPTANCE_CASES),
        "evaluated_at_utc": utc_now_iso(),
    }
    return out


def render_markdown_summary(report: Dict[str, Any]) -> str:
    cand = report.get("candidate") or {}
    summ = report.get("summary") or {}
    counts = summ.get("counts") or {}
    lines = [
        "# Mac Release Everyday Usage Acceptance Summary",
        "",
        f"- **Verdict:** `{summ.get('verdict', 'UNKNOWN')}` "
        f"(PASS={counts.get('PASS', 0)}, FAIL={counts.get('FAIL', 0)}, "
        f"UNRUN={counts.get('UNRUN', 0)}, STALE={counts.get('STALE', 0)}, "
        f"BLOCKED={counts.get('BLOCKED', 0)})",
        f"- **Candidate:** `{cand.get('app_name', 'unknown')}` "
        f"v`{cand.get('version', '?')}` (build `{cand.get('build', '?')}`)",
        f"- **Source commit:** `{cand.get('source_commit') or 'unrecorded'}`",
        f"- **Binary SHA-256:** `{cand.get('binary_sha256') or 'unrecorded'}`",
        f"- **Target phone OS:** `{report.get('target_phone_os') or 'UNSPECIFIED (live hardware unverified)'}`",
        "",
        "| Case | Required Evidence | Recorded Evidence | Status | Notes / Issues |",
        "| --- | --- | --- | --- | --- |",
    ]
    for spec in ACCEPTANCE_CASES:
        entry = (report.get("cases") or {}).get(spec.id) or {}
        status = entry.get("status", "UNRUN")
        ev_class = entry.get("evidence_class") or "-"
        issues = entry.get("issues") or []
        note = "; ".join(str(i) for i in issues[:2]) if issues else (entry.get("notes") or "OK")
        note = note.replace("|", "\\|").replace("\n", " ")
        lines.append(
            f"| `{spec.id}` | `{spec.required_evidence_class}` | `{ev_class}` | **{status}** | {note} |"
        )
    lines.append("")
    return "\n".join(lines)


def write_report_pair(report: Dict[str, Any], report_path: Path) -> None:
    report_path.parent.mkdir(parents=True, exist_ok=True)
    report_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    md_path = report_path.with_name("acceptance-summary.md")
    md_path.write_text(render_markdown_summary(report), encoding="utf-8")


# ---------------------------------------------------------------------------
# CLI Entrypoints
# ---------------------------------------------------------------------------

def cmd_run(args: argparse.Namespace) -> int:
    app_path = assert_safe_candidate_app(args.app)
    out_dir = args.out_dir.expanduser().resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    report_path = out_dir / "acceptance-report.json"

    candidate = collect_candidate_provenance(app_path)
    report: Dict[str, Any] = {
        "schema": SCHEMA_VERSION,
        "candidate": candidate,
        "target_phone_os": args.phone_os,
        "cases": {spec.id: make_unrun_entry(spec) for spec in ACCEPTANCE_CASES},
    }
    if report_path.is_file() and not args.fresh:
        prior = json.loads(report_path.read_text(encoding="utf-8"))
        for cid, entry in (prior.get("cases") or {}).items():
            if cid in CASE_BY_ID:
                report["cases"][cid] = entry

    selected = set(args.only.split(",")) if args.only else None

    if selected is None or "candidate_bundle_integrity" in selected:
        res = run_candidate_bundle_integrity(app_path, out_dir)
        report["candidate"] = res["provenance"]
        report["cases"]["candidate_bundle_integrity"] = res

    if not args.skip_host_tests and (selected is None or "targeted_host_regressions" in selected):
        report["cases"]["targeted_host_regressions"] = run_targeted_host_regressions(
            report["candidate"]
        )

    if args.include_preview:
        codex_home = args.codex_home.expanduser().resolve() if args.codex_home else None
        if selected is None or "preview_reversible_os_edit" in selected:
            report["cases"]["preview_reversible_os_edit"] = run_preview_reversible_os_edit(
                app_path, out_dir, report["candidate"], codex_home=codex_home
            )
        if args.capacity_script and (
            selected is None or "preview_local_inkling_capacity_and_update" in selected
        ):
            report["cases"]["preview_local_inkling_capacity_and_update"] = run_preview_capacity_script(
                args.capacity_script, app_path, out_dir, report["candidate"]
            )

    evaluated = evaluate_report(
        report,
        expected_candidate=report["candidate"],
        expected_phone_os=args.phone_os,
    )
    write_report_pair(evaluated, report_path)
    print(render_markdown_summary(evaluated))
    verdict = evaluated["summary"]["verdict"]
    return 0 if verdict == "PASS" else (1 if verdict == "FAIL" else 2)


def audit_app_launch_foreground(
    proof_path: Path,
    *,
    log_texts: Sequence[str] = (),
    min_home_diff_mae: float = 2.0,
    min_sustained_ms: int = 1000,
) -> Dict[str, Any]:
    """Verify an installed app actually launches, draws over Home, stays foreground, and has a fresh clean log.

    Catches the Christmas Radio immediate-exit regression (`home: opening christmasrad` ->
    Python `Traceback` / `File "/apps/christmasrad"` / `ModuleNotFoundError: No module named 'audioop'`
    / `exit status 1` -> immediate return to Home even though install succeeded) as well as stale logs.
    """
    issues: List[str] = []
    artifacts: List[str] = [str(proof_path)]
    surfaced_trace: Optional[str] = None
    failure_detail: Optional[Dict[str, Any]] = None
    screenshot_metrics: Dict[str, Any] = {}

    if not proof_path.is_file():
        return {"ok": False, "issues": [f"Missing launch proof JSON: {proof_path}"], "artifacts": artifacts}

    try:
        proof = json.loads(proof_path.read_text(encoding="utf-8"))
        if not isinstance(proof, dict):
            raise ValueError("Launch proof JSON must be an object.")

        app_name = str(proof.get("app_name") or "").strip().lower()
        if not app_name:
            issues.append("Launch proof missing non-empty 'app_name'.")
        if proof.get("install_succeeded") is not True:
            issues.append("Launch proof must record 'install_succeeded': true.")

        launched_dt = _parse_iso_utc(proof.get("launched_at"), "launched_at")
        log_captured_dt = _parse_iso_utc(proof.get("log_captured_at"), "log_captured_at")

        sustained_ms = proof.get("sustained_after_ms")
        if not isinstance(sustained_ms, (int, float)) or sustained_ms < min_sustained_ms:
            issues.append(
                f"Launch proof requires sustained_after_ms >= {min_sustained_ms} to confirm continued foreground "
                f"(got {sustained_ms!r})."
            )

        for fg_field in ("foreground_after_launch", "foreground_sustained"):
            fg_val = str(proof.get(fg_field) or "").strip().lower()
            if not fg_val:
                issues.append(f"Launch proof missing '{fg_field}'.")
            elif fg_val in ("home", "launcher") and app_name != fg_val:
                issues.append(
                    f"App '{app_name or '?'}' immediately returned to Home ({fg_field}={fg_val!r})."
                )
            elif app_name and fg_val != app_name:
                issues.append(
                    f"Expected {fg_field}={app_name!r}, observed {fg_val!r} (app did not stay foreground)."
                )

        # Validate actual drawing: non-blank screenshots & distinct from Home both at launch and sustained.
        loaded_pngs: Dict[str, bytes] = {}
        png_metrics: Dict[str, Dict[str, Any]] = {}
        for role in ("home_screenshot", "launch_screenshot", "sustained_screenshot"):
            raw_rel = proof.get(role)
            if not isinstance(raw_rel, str) or not raw_rel.strip():
                issues.append(f"Launch proof missing '{role}'.")
                continue
            p = Path(raw_rel).expanduser()
            if not p.is_absolute():
                p = proof_path.parent / p
            resolved = p.resolve()
            artifacts.append(str(resolved))
            if not resolved.is_file():
                issues.append(f"Missing {role}: {resolved}")
                continue
            raw = resolved.read_bytes()
            metrics = png_image_metrics(raw)
            loaded_pngs[role] = raw
            png_metrics[role] = metrics
            if not metrics["non_blank"]:
                issues.append(f"{role} appears blank/solid ({resolved.name}).")

        if "home_screenshot" in loaded_pngs:
            home_raw = loaded_pngs["home_screenshot"]
            home_sha = png_metrics["home_screenshot"]["sha256"]
            for role, desc in (
                ("launch_screenshot", "never drew over Home at launch"),
                ("sustained_screenshot", "immediately returned to Home"),
            ):
                if role in loaded_pngs:
                    mae = round(png_mae(home_raw, loaded_pngs[role]), 2)
                    screenshot_metrics[f"{role}_vs_home_mae"] = mae
                    if png_metrics[role]["sha256"] == home_sha or mae < min_home_diff_mae:
                        issues.append(
                            f"App '{app_name or '?'}' {desc} ({role} matches Home, MAE={mae:.2f} < {min_home_diff_mae:.2f})."
                        )

        # Validate fresh device/fogona-host log and surface any traceback / non-zero exit.
        combined_logs: List[str] = list(log_texts)
        raw_log_path = proof.get("log_path")
        if isinstance(raw_log_path, str) and raw_log_path.strip():
            lp = Path(raw_log_path).expanduser()
            if not lp.is_absolute():
                lp = proof_path.parent / lp
            resolved_lp = lp.resolve()
            artifacts.append(str(resolved_lp))
            if not resolved_lp.is_file():
                issues.append(f"Missing launch log file: {resolved_lp}")
            else:
                combined_logs.append(resolved_lp.read_text(encoding="utf-8", errors="replace"))

        if log_captured_dt < launched_dt:
            issues.append(
                f"Stale log: log_captured_at ({proof.get('log_captured_at')}) predates launched_at ({proof.get('launched_at')})."
            )

        merged_log = "\n".join(t for t in combined_logs if t)
        if not merged_log.strip():
            issues.append("Launch proof requires a non-empty device/fogona-host log.")
        elif app_name:
            segments = [s for s in _launch_segments(merged_log) if s["app_name"] == app_name]
            if not segments:
                issues.append(
                    f"Stale or incomplete log: missing 'home: opening {app_name}' entry for current launch."
                )
            else:
                latest_seg = segments[-1]
                if latest_seg["timestamp"]:
                    seg_dt = _parse_iso_utc(latest_seg["timestamp"], "log launch timestamp")
                    if seg_dt < launched_dt:
                        issues.append(
                            f"Stale log: latest 'home: opening {app_name}' timestamp ({latest_seg['timestamp']}) "
                            f"predates launched_at ({proof.get('launched_at')})."
                        )
                failure_detail = extract_app_launch_exit_failure(merged_log, app_name=app_name)
                if failure_detail is not None:
                    surfaced_trace = failure_detail["trace"]
                    exit_str = (
                        f"exit status {failure_detail['exit_status']}"
                        if failure_detail["exit_status"] is not None
                        else "runtime exception"
                    )
                    issues.insert(
                        0,
                        f"App '{app_name}' exited immediately after launch ({exit_str}: "
                        f"{failure_detail['error_summary']}); trace: {surfaced_trace}",
                    )
    except (OSError, ValueError, TypeError, KeyError) as exc:
        issues.append(str(exc))

    return {
        "ok": len(issues) == 0,
        "issues": issues,
        "artifacts": sorted(set(artifacts)),
        "trace": surfaced_trace,
        "failure": failure_detail,
        "screenshot_metrics": screenshot_metrics,
    }


def audit_paired_preview_inventory(proof_path: Path) -> Dict[str, Any]:
    """Compare captured inventories; a saved sync marker is insufficient evidence."""
    issues: List[str] = []
    artifacts = [str(proof_path)]
    try:
        proof = json.loads(proof_path.read_text(encoding="utf-8"))
        phone_key = proof.get("phone_key")
        if not isinstance(phone_key, str) or not phone_key.strip():
            raise ValueError("Inventory proof requires the paired physical phone_key.")
        stages = proof.get("stages", [])
        by_stage = {stage.get("stage"): stage for stage in stages}
        if len(by_stage) != len(stages):
            raise ValueError("Duplicate inventory stages.")
        for phase in ("cold_start", "reconnect"):
            stage = by_stage.get(phase)
            if not stage:
                issues.append(f"Missing {phase} inventory evidence.")
                continue
            inventories = {}
            for side, source in (("phone", "physical_phone"), ("preview", "mac_preview")):
                raw_path = stage.get(f"{side}_inventory")
                if not isinstance(raw_path, str):
                    raise ValueError(f"{phase} requires captured {side}_inventory JSON.")
                path = Path(raw_path).expanduser()
                if not path.is_absolute():
                    path = proof_path.parent / path
                artifacts.append(str(path.resolve()))
                capture = json.loads(path.read_text(encoding="utf-8"))
                if capture.get("source") != source or capture.get("phone_key") != phone_key:
                    raise ValueError(f"{phase} {side} inventory source or handset identity mismatch.")
                if not capture.get("captured_at") or capture.get("online") is not True:
                    raise ValueError(f"{phase} {side} requires a timestamped online inventory capture.")
                rows = capture.get("apps")
                if not isinstance(rows, list) or not rows:
                    raise ValueError(f"{phase} {side} apps inventory is empty or missing.")
                names = [row.get("name") for row in rows]
                if any(not isinstance(name, str) or not name for name in names) or len(set(names)) != len(names):
                    raise ValueError(f"{phase} {side} inventory has invalid or duplicate names.")
                inventories[side] = set(names)
            if inventories["phone"] != inventories["preview"]:
                extra = sorted(inventories["preview"] - inventories["phone"])
                missing = sorted(inventories["phone"] - inventories["preview"])
                issues.append(f"{phase} Preview inventory mismatch: extra={extra}, missing={missing}.")
            before_path = Path(stage["preview_before_inventory"]).expanduser()
            if not before_path.is_absolute():
                before_path = proof_path.parent / before_path
            artifacts.append(str(before_path.resolve()))
            before = json.loads(before_path.read_text(encoding="utf-8"))
            if before.get("source") != "mac_preview" or before.get("phone_key") != phone_key:
                raise ValueError(f"{phase} before inventory source or handset identity mismatch.")
            if not before.get("captured_at") or before.get("online") is not True:
                raise ValueError(f"{phase} requires a timestamped online before inventory capture.")
            before_names = {row["name"] for row in before["apps"]}
            stale = before_names - inventories["phone"]
            if not stale:
                issues.append(f"{phase} before inventory must contain stale Preview-only apps.")
            elif stale & inventories["preview"]:
                issues.append(f"{phase} stale Preview-only apps were not removed.")
    except (OSError, ValueError, TypeError, AttributeError, KeyError) as exc:
        issues.append(str(exc))
    return {"ok": not issues, "issues": issues, "artifacts": artifacts}


PROVIDER_RUNTIME_NAMES = {"chatgpt": "Codex", "claude": "Claude Code", "antigravity": "Antigravity"}
PROVIDER_LIFECYCLE_STAGES = ("mac_chat", "phone_chat", "voice", "build", "modify", "update", "os_edit_preview")


def audit_conversation_proof(proof_path: Path, candidate: Dict[str, Any]) -> Dict[str, Any]:
    """Check captured timeline and UI artifacts across restart, reconnect and model changes.

    Proof snapshots reference state_artifact, chat_artifact and ui_artifact files.
    This audits recorded evidence. Capturing it still requires the real signed app
    and paired phone; synthetic self-tests cannot mark the live case passed.
    """
    issues: List[str] = []
    artifacts = [str(proof_path)]
    previous_lines: List[Dict[str, Any]] = []
    task_identity: Dict[str, Tuple[Any, ...]] = {}
    conversation = None
    previous_capture = None
    try:
        proof = json.loads(proof_path.read_text())
        if not candidate.get("binary_sha256") or proof.get("candidate_binary_sha256") != candidate["binary_sha256"]:
            raise ValueError("Conversation proof candidate binary hash is missing or stale.")
        if not str(proof.get("phone_key") or "").strip():
            raise ValueError("Conversation proof requires the paired phone identity.")
        tracked_tasks = proof.get("task_ids")
        if not isinstance(tracked_tasks, list) or not tracked_tasks or any(not isinstance(t, str) or not t for t in tracked_tasks):
            raise ValueError("Conversation proof must identify the task cards being followed.")
        snapshots = proof.get("snapshots")
        if not isinstance(snapshots, list) or [s.get("stage") for s in snapshots] != list(CONVERSATION_STAGES):
            raise ValueError("Conversation proof requires baseline, restart, reconnect and model_switch snapshots in order.")
        for snapshot in snapshots:
            stage = snapshot["stage"]
            captured = _parse_iso_utc(snapshot.get("captured_at"), "captured_at")
            if previous_capture is not None and captured <= previous_capture:
                issues.append(f"{stage}: snapshots are stale or out of sequence.")
            previous_capture = captured
            loaded: Dict[str, Any] = {}
            for key in ("state_artifact", "chat_artifact", "ui_artifact"):
                path = proof_path.parent / str(snapshot.get(key) or "")
                if not path.is_file() or path.stat().st_size == 0:
                    raise ValueError(f"{stage}: missing {key}.")
                artifacts.append(str(path))
                loaded[key] = path.read_text()
            state, chat = json.loads(loaded["state_artifact"]), json.loads(loaded["chat_artifact"])
            cid = chat.get("id")
            if not cid or state.get("current") != cid or state.get("conversation") != cid:
                issues.append(f"{stage}: current chat must match the persistent conversation ID.")
            if conversation is None:
                conversation = cid
            elif cid != conversation:
                issues.append(f"{stage}: conversation changed during the continuity check.")
            lines, cards = chat.get("lines"), chat.get("cards")
            if not isinstance(lines, list) or not lines:
                raise ValueError(f"{stage}: completed messages are required.")
            ids = [line.get("id") for line in lines]
            if any(not isinstance(mid, str) or not mid for mid in ids) or len(set(ids)) != len(ids):
                issues.append(f"{stage}: message IDs must be present and unique.")
            fingerprint = lambda line: (line.get("id"), line.get("user"), line.get("text"))
            if [fingerprint(line) for line in lines[:len(previous_lines)]] != [fingerprint(line) for line in previous_lines]:
                issues.append(f"{stage}: earlier completed turns were lost, reordered or rewritten.")
            previous_lines = lines
            if not isinstance(cards, list) or not cards:
                raise ValueError(f"{stage}: a task card with source and target is required.")
            seen_cards = set()
            for card in cards:
                task = card.get("id")
                if task not in tracked_tasks:
                    continue
                identity = tuple(card.get(key) for key in ("name", "folder", "asked"))
                if not task or task in seen_cards or not all(isinstance(value, str) and value for value in identity):
                    issues.append(f"{stage}: task identity, source folder and target must be present and unique.")
                    continue
                seen_cards.add(task)
                if task in task_identity and identity != task_identity[task]:
                    issues.append(f"{stage}: task {task} changed project source or destination.")
                task_identity[task] = identity
            if set(tracked_tasks) - seen_cards:
                issues.append(f"{stage}: a tracked task disappeared.")
            ui = loaded["ui_artifact"]
            if "composer.input" not in ui:
                issues.append(f"{stage}: captured UI has no message composer.")
            if any(old in ui for old in ("sidebar.chats_heading", "sidebar.chat_history", "Description: New chat", 'button "New chat"')):
                issues.append(f"{stage}: multiple-chat navigation remains visible.")
    except (OSError, ValueError, TypeError, KeyError, AttributeError) as exc:
        issues.append(str(exc))
    return {"ok": not issues, "issues": issues, "artifacts": artifacts, "conversation_id": conversation}


def audit_physical_this_app(proof_path: Path, candidate: Dict[str, Any]) -> Dict[str, Any]:
    """Validate captured physical interaction; observation is still a human attestation, not sensor proof."""
    artifacts = [str(proof_path)]
    issues: List[str] = []
    try:
        proof = json.loads(proof_path.read_text())
        if not isinstance(proof, dict):
            raise ValueError("Physical this-app proof must be an object.")
        phone = proof.get("phone_key")
        digest = candidate.get("binary_sha256")
        if not digest or proof.get("candidate_binary_sha256") != digest or not phone or not proof.get("phone_os"):
            raise ValueError("Current candidate hash, physical handset and OS identity required.")
        def artifact(key: str, binary: bool = False):
            path = (proof_path.parent / proof[key]).resolve()
            if not path.is_relative_to(proof_path.parent.resolve()) or not path.is_file():
                raise ValueError(f"{key}: captured artifact must be inside proof directory.")
            data = path.read_bytes()
            if not data or len(data) > 20_000_000:
                raise ValueError(f"{key}: missing or oversized capture.")
            artifacts.append(str(path))
            return data if binary else json.loads(data)
        observation = artifact("physical_observation")
        if not isinstance(observation, dict) or observation.get("actuation") != "physical_side_button" or not observation.get("observer") or observation.get("verified") is not True:
            raise ValueError("Physical button eyewitness verification required; injected controls do not qualify.")
        audio = artifact("handset_audio", True)
        if len(audio) <= 44 or audio[:4] != b"RIFF" or audio[8:12] != b"WAVE":
            raise ValueError("Actual handset voice WAV capture required; text is not a substitute.")
        import io
        import wave
        try:
            with wave.open(io.BytesIO(audio), "rb") as captured_audio:
                if captured_audio.getnframes() <= 0 or not captured_audio.readframes(1):
                    raise ValueError("Handset audio capture is empty.")
        except (wave.Error, EOFError) as exc:
            raise ValueError("Invalid handset audio WAV capture.") from exc
        if candidate.get("phone_os") and candidate["phone_os"] != proof["phone_os"]:
            raise ValueError("Proof phone OS differs from this live run.")
        events = [artifact(k) for k in ("before", "trigger", "recognition", "routing", "install", "after")]
        previous = None
        for event in events:
            if not isinstance(event, dict):
                raise ValueError("Each physical capture must be an object.")
            if event.get("source") != "physical_phone" or event.get("phone_key") != phone or event.get("candidate_binary_sha256") != digest:
                raise ValueError("Every capture must identify the same actual handset and candidate; Preview is excluded.")
            when = _parse_iso_utc(event.get("captured_at"), "captured_at")
            if previous and when <= previous:
                raise ValueError("Captured events must be ordered, not reused or stale.")
            previous = when
        before, trigger, recognized, route, installed, after = events
        if before.get("foreground") is not True or before.get("saved_progress") in (None, "", 0):
            raise ValueError("Start with the app visibly open and meaningful saved progress.")
        if trigger.get("input_origin") != "physical_side_button" or recognized.get("input_origin") != "handset_microphone":
            raise ValueError("Physical side button and handset microphone required; injected/text input rejected.")
        if not trigger.get("event_id") or recognized.get("trigger_event_id") != trigger["event_id"]:
            raise ValueError("Speech must be correlated to the physical button event.")
        turn = recognized.get("turn_id")
        transcript = recognized.get("transcript")
        # Natural speech can imply the foreground app without naming it. Correlate
        # captured speech to the actual routed turn instead of demanding a phrase.
        if not isinstance(transcript, str) or not transcript.strip() or not turn or route.get("turn_id") != turn:
            raise ValueError("Nonempty captured speech must match the actual routed turn.")
        if not before.get("project_id") or not before.get("package") or route.get("source_project_id") != before["project_id"]:
            raise ValueError("Routing must resolve the existing owned foreground project.")
        if not route.get("owner_id") or route.get("ownership") != "owned" or not route.get("task_id") or not route.get("provider") or not route.get("model") or route.get("target") != phone:
            raise ValueError("Actual owned-project/task routing evidence required.")
        if installed.get("target") != phone or not installed.get("build_id") or installed.get("task_id") != route["task_id"] or installed.get("acknowledged") is not True:
            raise ValueError("Exact routed build/install acknowledgement required.")
        if installed.get("project_id") != after.get("project_id") or installed.get("package") != after.get("package"):
            raise ValueError("Installed artifact and observed app identities differ.")
        if before.get("function_value") is None or after.get("function_value") is None or before["saved_progress"] != after.get("saved_progress") or before.get("function_value") == after.get("function_value") or after.get("foreground") is not True:
            raise ValueError("Verify preserved progress and changed functionality in the open installed app.")
        if route.get("mode") == "owned_update":
            if (before["project_id"], before["package"]) != (after.get("project_id"), after.get("package")):
                raise ValueError("Owned update must preserve project and package IDs.")
        elif route.get("mode") == "separate_fork":
            original = artifact("original_after")
            if (not before.get("source_sha256") or
                any(original.get(k) != before.get(k) for k in ("source", "phone_key", "candidate_binary_sha256", "project_id", "package", "source_sha256", "saved_progress", "function_value")) or
                _parse_iso_utc(original.get("captured_at"), "captured_at") <= previous or
                after.get("project_id") == before["project_id"] or after.get("package") == before["package"]):
                raise ValueError("Separate fork must preserve original source/state and use distinct identities.")
        else:
            raise ValueError("Explicit owned_update or separate_fork route required.")
    except (ValueError, KeyError, TypeError, OSError) as exc:
        issues.append(str(exc))
    return {"ok": not issues, "issues": issues, "artifacts": artifacts}


def audit_provider_proof(proof_path: Path, case_id: str, candidate: Dict[str, Any]) -> Dict[str, Any]:
    """Audit fresh per-workflow runtime excerpts and completed replies, never just selected UI labels.

    The JSON has candidate_binary_sha256, phone_key and turns. Each turn supplies stage,
    turn_id, conversation_id, provider, model, requested_at, captured_at, runtime_log and
    response_artifact. Paths are relative to this JSON. Runtime excerpts must be captured
    for that turn and include the actual provider session/model line emitted by Violet.
    The lifecycle's installed behavior is separately audited by --behavior-proof and PNGs.
    """
    issues: List[str] = []
    artifacts = [str(proof_path)]
    try:
        proof = json.loads(proof_path.read_text())
        expected_hash = candidate.get("binary_sha256")
        if not expected_hash or proof.get("candidate_binary_sha256") != expected_hash:
            raise ValueError("Provider proof candidate binary hash is missing or stale.")
        if not str(proof.get("phone_key") or "").strip():
            raise ValueError("Provider proof requires the physical handset identity.")
        turns = proof.get("turns")
        if not isinstance(turns, list) or not turns:
            raise ValueError("Provider proof requires completed turn evidence.")
        if any(not isinstance(t, dict) for t in turns):
            raise ValueError("Each provider turn must be an object.")
        switching = case_id == PROVIDER_SWITCH_CASE
        if switching:
            if [t.get("provider") for t in turns] != ["chatgpt", "claude", "antigravity", "chatgpt"]:
                issues.append("Switching requires ChatGPT -> Claude -> Antigravity -> ChatGPT, in order.")
            conversations = {t.get("conversation_id") for t in turns}
            if len(conversations) != 1 or not next(iter(conversations), None):
                issues.append("All switching turns must belong to the same conversation.")
        else:
            expected = PROVIDER_LIFECYCLE_CASES[case_id]
            if any(t.get("provider") != expected for t in turns):
                issues.append(f"Every lifecycle turn must use {expected}.")
            stages = [t.get("stage") for t in turns]
            if len(stages) != len(set(stages)) or set(stages) != set(PROVIDER_LIFECYCLE_STAGES):
                issues.append("Lifecycle requires one turn for each of " + ", ".join(PROVIDER_LIFECYCLE_STAGES))
        ids = set()
        previous_capture = None
        used_responses = set()
        for turn in turns:
            turn_id = turn.get("turn_id")
            if not isinstance(turn_id, str) or not turn_id.strip() or turn_id in ids:
                raise ValueError("Turn IDs must be nonempty and unique.")
            ids.add(turn_id)
            requested = _parse_iso_utc(turn.get("requested_at"), "requested_at")
            captured = _parse_iso_utc(turn.get("captured_at"), "captured_at")
            if captured < requested or (previous_capture and requested <= previous_capture):
                issues.append(f"{turn_id}: evidence is stale or out of sequence.")
            previous_capture = captured
            provider, model = turn.get("provider"), turn.get("model")
            if provider not in PROVIDER_RUNTIME_NAMES or not isinstance(model, str) or not model.strip():
                raise ValueError("Each turn needs a supported provider and explicit model ID.")
            loaded = {}
            for key in ("runtime_log", "response_artifact"):
                raw = turn.get(key)
                if not isinstance(raw, str) or not raw.strip():
                    raise ValueError(f"{turn_id}: missing {key}.")
                path = Path(raw).expanduser()
                if not path.is_absolute():
                    path = proof_path.parent / path
                artifacts.append(str(path.resolve()))
                if not path.is_file() or path.stat().st_size == 0:
                    raise ValueError(f"{turn_id}: missing or empty {key} artifact.")
                loaded[key] = path.read_text(errors="replace")
            response_hash = hashlib.sha256(loaded["response_artifact"].encode()).hexdigest()
            if response_hash in used_responses:
                issues.append(f"{turn_id}: reused response evidence cannot prove a new turn.")
            used_responses.add(response_hash)
            label = PROVIDER_RUNTIME_NAMES[provider]
            runtime = loaded["runtime_log"]
            pattern = rf"(?m)^.*?{re.escape(label)} [^:\n]+: (?:requested |accepted )?{re.escape(model)}(?=[\s,(]|$)"
            if not re.search(pattern, runtime):
                issues.append(f"{turn_id}: runtime log does not prove {provider}/{model}.")
            for other, other_label in PROVIDER_RUNTIME_NAMES.items():
                if other != provider and re.search(rf"(?m)^.*?{re.escape(other_label)} [^:\n]+: ", runtime):
                    issues.append(f"{turn_id}: runtime excerpt contains a different provider ({other}).")
            failure = audit_text_for_regressions(loaded["response_artifact"])
            if not failure["ok"]:
                issues.append(f"{turn_id}: reply artifact failed regression audit.")
    except (OSError, ValueError, KeyError, TypeError) as exc:
        issues.append(str(exc))
    return {"ok": not issues, "issues": issues, "artifacts": artifacts}


def cmd_record_live(args: argparse.Namespace) -> int:
    report_path = args.report.expanduser().resolve()
    report = json.loads(report_path.read_text(encoding="utf-8"))
    validate_evidence_class(args.case, args.evidence_class)

    issues: List[str] = []
    status = args.status
    if args.evidence_class == "live_hardware" and not (args.phone_os or report.get("target_phone_os")):
        raise AcceptancePolicyError(
            "Recording live_hardware evidence requires --phone-os (or target_phone_os in report)."
        )

    phone_os = (args.phone_os or report.get("target_phone_os") or "").strip()
    if phone_os and not report.get("target_phone_os"):
        report["target_phone_os"] = phone_os

    artifacts: List[str] = []
    audits: Dict[str, Any] = {}
    has_log_or_chat = False

    for ev in args.evidence or []:
        p = Path(ev).expanduser().resolve()
        if not p.is_file() or p.stat().st_size == 0:
            issues.append(f"Missing or empty evidence artifact: {p}")
        else:
            artifacts.append(str(p))

    for lp in args.log or []:
        p = Path(lp).expanduser().resolve()
        if not p.is_file():
            issues.append(f"Missing log artifact: {p}")
            continue
        has_log_or_chat = True
        artifacts.append(str(p))
        txt = p.read_text(encoding="utf-8", errors="replace")
        res = audit_text_for_regressions(
            txt,
            requested_model=args.requested_model,
            actual_model=args.actual_model,
            check_user_visible_route_leak=True,
        )
        audits[f"log:{p.name}"] = res
        if not res["ok"]:
            issues.append(f"Log audit failed for {p.name}: {res['findings']}")
        if args.case == "live_screen_share_denial_revocation" and not DENIAL_REVOKED_RE.search(txt):
            issues.append(
                f"Denial/revocation log {p.name} lacks explicit denied/revoked or sharing=false evidence."
            )

    if args.chat_store:
        cpath = Path(args.chat_store).expanduser().resolve()
        cres = audit_unified_chat(cpath, requested_model=args.requested_model)
        audits["unified_chat"] = cres
        has_log_or_chat = True
        artifacts.append(str(cpath))
        if not cres["ok"]:
            issues.append(f"Unified chat audit failed: {cres['findings']}")

    for pair in args.before_after or []:
        if "=" not in pair or ":" not in pair.split("=", 1)[1]:
            raise AcceptancePolicyError(
                f"--before-after must be LABEL=BEFORE_PNG:AFTER_PNG, got {pair!r}"
            )
        label, paths_part = pair.split("=", 1)
        b_raw, a_raw = paths_part.split(":", 1)
        bp = Path(b_raw).expanduser().resolve()
        ap = Path(a_raw).expanduser().resolve()
        ba = audit_before_after_screenshots(label.strip(), bp, ap)
        audits[f"before_after:{label.strip()}"] = ba
        artifacts.extend([str(bp), str(ap)])
        if not ba["ok"]:
            issues.extend(ba["issues"])

    if args.os_edit_frames:
        kv = {}
        for part in args.os_edit_frames:
            if "=" not in part:
                raise AcceptancePolicyError(f"--os-edit-frames item must be ROLE=PATH, got {part!r}")
            k, v = part.split("=", 1)
            kv[k.strip()] = Path(v).expanduser().resolve()
        for req in ("baseline", "edited", "restored"):
            if req not in kv:
                issues.append(f"--os-edit-frames missing '{req}=PATH'")
        if all(req in kv for req in ("baseline", "edited", "restored")):
            oe = audit_os_edit_restoration(kv["baseline"], kv["edited"], kv["restored"])
            audits["os_edit_restoration"] = oe
            artifacts.extend([str(kv["baseline"]), str(kv["edited"]), str(kv["restored"])])
            if not oe["ok"]:
                issues.extend(oe["issues"])

    if args.screen_share_frame:
        stage_map: Dict[str, Path] = {}
        for pair in args.screen_share_frame:
            if "=" not in pair:
                raise AcceptancePolicyError(
                    f"--screen-share-frame must be STAGE=PATH, got {pair!r}"
                )
            stage, raw_p = pair.split("=", 1)
            stage_map[stage.strip()] = Path(raw_p).expanduser().resolve()
            artifacts.append(str(stage_map[stage.strip()]))
        ss_audit = audit_screen_share_sequence(stage_map)
        audits["screen_share"] = ss_audit
        if not ss_audit["ok"]:
            issues.extend(ss_audit["issues"])

    if args.chat_boxes_json:
        box_path = Path(args.chat_boxes_json).expanduser().resolve()
        boxes = json.loads(box_path.read_text(encoding="utf-8"))
        ov = check_overlapping_chat_boxes(boxes)
        audits["chat_overlap"] = ov
        artifacts.append(str(box_path))
        if not ov["ok"]:
            issues.append(f"Overlapping chat text detected: {ov['overlaps']}")

    if args.behavior_proof:
        bp_path = Path(args.behavior_proof).expanduser().resolve()
        bpres = audit_behavior_proof(bp_path)
        audits["behavior_proof"] = bpres
        artifacts.append(str(bp_path))
        if not bpres["ok"]:
            issues.extend(bpres["issues"])

    if args.promotion_proof:
        pp_path = Path(args.promotion_proof).expanduser().resolve()
        log_texts = [
            Path(lp).expanduser().resolve().read_text(encoding="utf-8", errors="replace")
            for lp in (args.log or [])
            if Path(lp).expanduser().resolve().is_file()
        ]
        ppres = audit_python_to_native_promotion(pp_path, log_texts=log_texts)
        audits["promotion_proof"] = ppres
        artifacts.append(str(pp_path))
        if not ppres["ok"]:
            issues.extend(ppres["issues"])

    if getattr(args, "inventory_proof", None):
        ip_path = Path(args.inventory_proof).expanduser().resolve()
        ipres = audit_paired_preview_inventory(ip_path)
        audits["paired_inventory"] = ipres
        artifacts.extend(ipres["artifacts"])
        issues.extend(ipres["issues"])

    if getattr(args, "launch_proof", None):
        lp_path = Path(args.launch_proof).expanduser().resolve()
        log_texts = [
            Path(lp).expanduser().resolve().read_text(encoding="utf-8", errors="replace")
            for lp in (args.log or [])
            if Path(lp).expanduser().resolve().is_file()
        ]
        lpres = audit_app_launch_foreground(lp_path, log_texts=log_texts)
        audits["launch_foreground"] = lpres
        artifacts.extend(lpres["artifacts"])
        issues.extend(lpres["issues"])

    # Enforce concrete evidence requirements (never trust bare --status PASS flags)
    if args.case == PHYSICAL_THIS_APP_CASE and getattr(args, "this_app_proof", None):
        result = audit_physical_this_app(Path(args.this_app_proof).expanduser().resolve(), {**(report.get("candidate") or {}), "phone_os": args.phone_os})
        audits["physical_this_app"] = result
        artifacts.extend(result["artifacts"])
        issues.extend(result["issues"])
    provider_case = args.case in PROVIDER_LIFECYCLE_CASES or args.case == PROVIDER_SWITCH_CASE
    if args.case == CONVERSATION_CASE and getattr(args, "conversation_proof", None):
        result = audit_conversation_proof(Path(args.conversation_proof).expanduser().resolve(), report.get("candidate") or {})
        audits["conversation_continuity"] = result
        artifacts.extend(result["artifacts"])
        issues.extend(result["issues"])
    if provider_case and getattr(args, "provider_proof", None):
        provider_path = Path(args.provider_proof).expanduser().resolve()
        provider_result = audit_provider_proof(provider_path, args.case, report.get("candidate") or {})
        audits["provider_workflows"] = provider_result
        artifacts.extend(provider_result["artifacts"])
        issues.extend(provider_result["issues"])

    if status == "PASS":
        if args.case == PHYSICAL_THIS_APP_CASE:
            if "physical_this_app" not in audits or "behavior_proof" not in audits or not args.before_after:
                issues.append("Physical this-app voice test requires --this-app-proof, --behavior-proof and --before-after captures.")
        if args.case == CONVERSATION_CASE and "conversation_continuity" not in audits:
            issues.append("One conversation continuity requires --conversation-proof with captured artifacts.")
        if provider_case and "provider_workflows" not in audits:
            issues.append(f"{args.case} requires --provider-proof with per-turn runtime evidence.")
        if args.case == "live_python_app_launch_stability" and "launch_foreground" not in audits:
            issues.append(
                "live_python_app_launch_stability requires --launch-proof verifying actual launch, "
                "continued foreground/drawing, and fresh fogona-host logs."
            )
        if args.case == "live_paired_preview_inventory" and "paired_inventory" not in audits:
            issues.append("live_paired_preview_inventory requires --inventory-proof with cold-start and reconnect captures.")
        if not artifacts:
            issues.append("Cannot record PASS without concrete evidence artifacts.")
        if args.case == "live_screen_share_gpu_current" and "screen_share" not in audits:
            issues.append("live_screen_share_gpu_current requires --screen-share-frame for all 4 stages.")
        if args.case == "preview_reversible_os_edit" and "os_edit_restoration" not in audits:
            issues.append("preview_reversible_os_edit requires --os-edit-frames baseline/edited/restored.")
        if args.case in LOG_AUDIT_REQUIRED_CASES and not has_log_or_chat:
            issues.append(f"{args.case} requires --log or --chat-store so leakage/model audits actually run.")
        if args.case in APP_BEHAVIOR_REQUIRED_CASES and "behavior_proof" not in audits:
            issues.append(
                f"{args.case} requires --behavior-proof JSON verifying the generated app performs "
                f"what was requested (not just launches)."
            )
        if args.case in (
            *PROVIDER_LIFECYCLE_CASES,
            "live_game_addition",
            "live_chatgpt_app_lifecycle",
            "live_violet_hybrid_app_lifecycle",
            "live_python_to_native_send_to_phone",
        ) and not args.before_after:
            issues.append(
                f"{args.case} requires --before-after screenshot proof showing interactive state change."
            )
        if args.case == "live_python_to_native_send_to_phone" and "promotion_proof" not in audits:
            issues.append(
                "live_python_to_native_send_to_phone requires --promotion-proof JSON verifying "
                "Python -> native replacement on phone without emu-fast refusal."
            )
        if args.case == "live_screen_share_denial_revocation" and not args.log:
            issues.append("live_screen_share_denial_revocation requires --log confirming denial/revocation.")

    if issues and status == "PASS":
        status = "FAIL"

    prov = dict(report.get("candidate") or {})
    if args.evidence_class == "live_hardware":
        prov["phone_os"] = phone_os
        if args.phone_board:
            prov["phone_board"] = args.phone_board

    report.setdefault("cases", {})[args.case] = {
        "status": status,
        "evidence_class": args.evidence_class,
        "provenance": prov,
        "audits": audits,
        "issues": issues,
        "notes": args.notes or "",
        "artifacts": sorted(set(artifacts)),
        "updated_at_utc": utc_now_iso(),
    }

    evaluated = evaluate_report(
        report,
        expected_candidate=report.get("candidate"),
        expected_phone_os=report.get("target_phone_os"),
    )
    write_report_pair(evaluated, report_path)
    print(render_markdown_summary(evaluated))
    return 0 if evaluated["cases"][args.case]["status"] == "PASS" else 1


def cmd_verify(args: argparse.Namespace) -> int:
    report_path = args.report.expanduser().resolve()
    report = json.loads(report_path.read_text(encoding="utf-8"))
    expected_candidate = collect_candidate_provenance(args.app) if args.app else report.get("candidate")
    evaluated = evaluate_report(
        report,
        expected_candidate=expected_candidate,
        expected_phone_os=args.phone_os,
    )
    if args.write:
        write_report_pair(evaluated, report_path)
    print(render_markdown_summary(evaluated))
    verdict = evaluated["summary"]["verdict"]
    return 0 if verdict == "PASS" else (1 if verdict == "FAIL" else 2)


def cmd_audit_artifacts(args: argparse.Namespace) -> int:
    out: Dict[str, Any] = {"ok": True}
    if args.log:
        log_results: Dict[str, Any] = {}
        for lp in args.log:
            p = Path(lp).expanduser().resolve()
            res = audit_text_for_regressions(
                p.read_text(encoding="utf-8", errors="replace"),
                requested_model=args.requested_model,
                actual_model=args.actual_model,
            )
            log_results[str(p)] = res
            if not res["ok"]:
                out["ok"] = False
        out["logs"] = log_results
    if args.chat_store:
        cres = audit_unified_chat(
            Path(args.chat_store).expanduser().resolve(),
            requested_model=args.requested_model,
        )
        out["unified_chat"] = cres
        if not cres["ok"]:
            out["ok"] = False
    if args.chat_boxes_json:
        boxes = json.loads(Path(args.chat_boxes_json).expanduser().resolve().read_text(encoding="utf-8"))
        ov = check_overlapping_chat_boxes(boxes)
        out["chat_overlap"] = ov
        if not ov["ok"]:
            out["ok"] = False
    if args.before_after:
        ba_out: Dict[str, Any] = {}
        for pair in args.before_after:
            label, paths_part = pair.split("=", 1)
            b_raw, a_raw = paths_part.split(":", 1)
            ba = audit_before_after_screenshots(
                label.strip(),
                Path(b_raw).expanduser().resolve(),
                Path(a_raw).expanduser().resolve(),
            )
            ba_out[label.strip()] = ba
            if not ba["ok"]:
                out["ok"] = False
        out["before_after"] = ba_out
    if args.screen_share_frame:
        stage_map = {}
        for pair in args.screen_share_frame:
            stage, raw_p = pair.split("=", 1)
            stage_map[stage.strip()] = Path(raw_p).expanduser().resolve()
        ss = audit_screen_share_sequence(stage_map)
        out["screen_share"] = ss
        if not ss["ok"]:
            out["ok"] = False
    if args.behavior_proof:
        bp = audit_behavior_proof(Path(args.behavior_proof).expanduser().resolve())
        out["behavior_proof"] = bp
        if not bp["ok"]:
            out["ok"] = False
    if args.promotion_proof:
        log_texts = [
            Path(lp).expanduser().resolve().read_text(encoding="utf-8", errors="replace")
            for lp in (args.log or [])
            if Path(lp).expanduser().resolve().is_file()
        ]
        pp = audit_python_to_native_promotion(
            Path(args.promotion_proof).expanduser().resolve(),
            log_texts=log_texts,
        )
        out["promotion_proof"] = pp
        if not pp["ok"]:
            out["ok"] = False
    if getattr(args, "launch_proof", None):
        log_texts = [
            Path(lp).expanduser().resolve().read_text(encoding="utf-8", errors="replace")
            for lp in (args.log or [])
            if Path(lp).expanduser().resolve().is_file()
        ]
        lp_res = audit_app_launch_foreground(
            Path(args.launch_proof).expanduser().resolve(),
            log_texts=log_texts,
        )
        out["launch_foreground"] = lp_res
        if not lp_res["ok"]:
            out["ok"] = False
    print(json.dumps(out, indent=2))
    return 0 if out["ok"] else 1


def build_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(
        description="Mac release everyday usage regression & acceptance suite."
    )
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_run = sub.add_parser("run", help="Run automated acceptance checks against an exact signed candidate.")
    p_run.add_argument("--app", required=True, type=Path, help="Path to staged signed Violet Agent.app candidate.")
    p_run.add_argument("--out-dir", required=True, type=Path, help="Output directory for evidence & acceptance-report.json.")
    p_run.add_argument("--phone-os", default=None, help="Target physical phone OS version/build string (e.g. v22).")
    p_run.add_argument("--include-preview", action="store_true", help="Also run isolated Preview checks on the candidate.")
    p_run.add_argument("--codex-home", type=Path, default=None, help="Optional VIOLET_AGENT_CODEX_HOME for isolated Preview (zero copy).")
    p_run.add_argument("--capacity-script", type=Path, default=None, help="Optional isolated Preview capacity script to invoke.")
    p_run.add_argument("--skip-host-tests", action="store_true", help="Skip targeted offline host/voice unit regressions.")
    p_run.add_argument("--only", default=None, help="Comma-separated subset of automated case IDs to execute.")
    p_run.add_argument("--fresh", action="store_true", help="Discard any existing acceptance-report.json in --out-dir.")
    p_run.set_defaults(func=cmd_run)

    p_rec = sub.add_parser("record-live", help="Record & validate live-hardware or Preview acceptance evidence.")
    p_rec.add_argument("--report", required=True, type=Path, help="Path to acceptance-report.json.")
    p_rec.add_argument("--case", required=True, choices=sorted(CASE_BY_ID.keys()))
    p_rec.add_argument("--status", required=True, choices=("PASS", "FAIL", "BLOCKED"))
    p_rec.add_argument("--evidence-class", required=True, choices=EVIDENCE_CLASSES)
    p_rec.add_argument("--phone-os", default=None, help="Physical phone OS version/build (required for live_hardware).")
    p_rec.add_argument("--phone-board", default=None, help="Physical phone board name (e.g. fogona, ellis).")
    p_rec.add_argument("--evidence", action="append", default=[], help="Evidence file path (repeatable).")
    p_rec.add_argument("--log", action="append", default=[], help="Log file to audit for leakage/400/model errors (repeatable).")
    p_rec.add_argument("--chat-store", default=None, help="Support dir, chats/, history.sqlite3 or earlier JSON to audit.")
    p_rec.add_argument("--requested-model", default=None, help="Expected/requested model name for model-honesty audit.")
    p_rec.add_argument("--actual-model", default=None, help="Observed model name for model-honesty audit.")
    p_rec.add_argument("--before-after", action="append", default=[], help="LABEL=BEFORE_PNG:AFTER_PNG diff proof (repeatable).")
    p_rec.add_argument("--os-edit-frames", action="append", default=[], help="ROLE=PATH for baseline, edited, restored PNG proof.")
    p_rec.add_argument("--screen-share-frame", action="append", default=[], help="STAGE=PATH PNG frame (repeatable).")
    p_rec.add_argument("--chat-boxes-json", default=None, help="JSON list of chat AX bounding boxes for overlap audit.")
    p_rec.add_argument("--behavior-proof", default=None, help="JSON proof that generated app performed requested behavior.")
    p_rec.add_argument("--conversation-proof", default=None, help="Candidate-bound proof of persistent timeline, task identity and UI across restart/reconnect/model change.")
    p_rec.add_argument("--this-app-proof", default=None, help="Physical side-button handset voice, routing, install and saved-progress artifacts.")
    p_rec.add_argument("--provider-proof", default=None, help="JSON with candidate hash, handset and ordered provider/model runtime and reply artifacts for every turn.")
    p_rec.add_argument("--inventory-proof", default=None, help="Paired physical-phone/Preview inventory proof JSON for cold start and reconnect.")
    p_rec.add_argument("--launch-proof", default=None, help="JSON proof verifying actual app launch, continued foreground/drawing, and fresh fogona-host log.")
    p_rec.add_argument("--promotion-proof", default=None, help="JSON proof for Python -> native Send-to-Phone replacement.")
    p_rec.add_argument("--notes", default="", help="Concise human/operator notes.")
    p_rec.set_defaults(func=cmd_record_live)

    p_ver = sub.add_parser("verify", help="Verify acceptance-report.json against current candidate & phone OS.")
    p_ver.add_argument("--report", required=True, type=Path, help="Path to acceptance-report.json.")
    p_ver.add_argument("--app", type=Path, default=None, help="Re-check candidate provenance against this exact .app.")
    p_ver.add_argument("--phone-os", default=None, help="Re-check live_hardware phone OS match.")
    p_ver.add_argument("--write", action="store_true", help="Write updated STALE/UNRUN evaluation back to report.")
    p_ver.set_defaults(func=cmd_verify)

    p_aud = sub.add_parser("audit-artifacts", help="Run deterministic leakage/overlap/screenshot/behavior audits.")
    p_aud.add_argument("--log", action="append", default=[])
    p_aud.add_argument("--chat-store", default=None)
    p_aud.add_argument("--chat-boxes-json", default=None)
    p_aud.add_argument("--before-after", action="append", default=[])
    p_aud.add_argument("--screen-share-frame", action="append", default=[])
    p_aud.add_argument("--behavior-proof", default=None)
    p_aud.add_argument("--launch-proof", default=None)
    p_aud.add_argument("--promotion-proof", default=None)
    p_aud.add_argument("--requested-model", default=None)
    p_aud.add_argument("--actual-model", default=None)
    p_aud.set_defaults(func=cmd_audit_artifacts)

    return ap


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        return int(args.func(args))
    except AcceptancePolicyError as err:
        print(f"ACCEPTANCE POLICY ERROR: {err}", file=sys.stderr)
        return 3


if __name__ == "__main__":
    sys.exit(main())
