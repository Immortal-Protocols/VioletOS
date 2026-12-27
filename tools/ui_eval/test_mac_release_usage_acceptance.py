#!/usr/bin/env python3
"""Safe offline self-tests for `run_mac_release_usage_acceptance.py`.

Exercises all guardrails, exact API contract checks against CapabilityCatalog.swift,
1.4.13 unified chat store (`chats/state.json` -> `chats/<current>.json`),
provenance/staleness checks, evidence-class rules, actual screenshot/behavior/log
auditors, and CLI flows using synthetic temporary fixtures only.

Never touches `/Applications/Violet Agent.app`, user profiles, live phones,
network, or `MacChatHost`.
"""

from __future__ import annotations

import json
import plistlib
import re
import sys
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

_HERE = Path(__file__).resolve().parent
_REPO_ROOT = _HERE.parents[1]
if str(_HERE) not in sys.path:
    sys.path.insert(0, str(_HERE))

import run_mac_release_usage_acceptance as acc  # noqa: E402
from ui_eval_harness import encode_png_rgb  # noqa: E402


def _make_fake_candidate_app(
    root: Path,
    *,
    version: str = "1.4.13",
    build: str = "32",
    commit: str = "684260cc",
    binary_bytes: bytes = b"FAKE-MACHO-BINARY-V1",
) -> Path:
    app = root / "Violet Agent.app"
    (app / "Contents" / "MacOS").mkdir(parents=True, exist_ok=True)
    (app / "Contents" / "MacOS" / "Violet Agent").write_bytes(binary_bytes)
    plist = {
        "CFBundleIdentifier": "com.immortal.violet.agent",
        "CFBundleExecutable": "Violet Agent",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": build,
        "VioletSourceCommit": commit,
    }
    with (app / "Contents" / "Info.plist").open("wb") as fh:
        plistlib.dump(plist, fh)
    return app


def _make_patterned_png(width: int, height: int, seed: int) -> bytes:
    buf = bytearray(width * height * 3)
    for y in range(height):
        for x in range(width):
            off = (y * width + x) * 3
            buf[off] = (x * 7 + seed * 37) % 256
            buf[off + 1] = (y * 11 + seed * 71) % 256
            buf[off + 2] = ((x ^ y) * 5 + seed * 53) % 256
    return encode_png_rgb(width, height, bytes(buf))


def _make_solid_png(width: int, height: int, rgb: tuple[int, int, int]) -> bytes:
    return encode_png_rgb(width, height, bytes(rgb) * (width * height))


class AcceptanceSuiteSelfTests(unittest.TestCase):
    def _conversation_fixture(self, root):
        proof = {"candidate_binary_sha256": "candidate-hash", "phone_key": "handset-1",
                 "task_ids": ["task-1"], "snapshots": []}
        for index, stage in enumerate(acc.CONVERSATION_STAGES):
            line = {"id": "message-1", "user": True, "text": "Build Pine Tap"}
            chat = {"id": "single-chat", "lines": [line], "cards": [
                {"id": "task-1", "name": "pinetap", "folder": "/managed/projects/pinetap", "asked": "handset-1"}]}
            (root / f"{stage}-state.json").write_text(json.dumps({"current": "single-chat", "conversation": "single-chat"}))
            (root / f"{stage}-chat.json").write_text(json.dumps(chat))
            (root / f"{stage}-ui.txt").write_text('text field composer.input; Chat sidebar.nav.chat; task card Pine Tap')
            proof["snapshots"].append({"stage": stage, "captured_at": f"2026-12-25T21:0{index}:00Z",
                "state_artifact": f"{stage}-state.json", "chat_artifact": f"{stage}-chat.json", "ui_artifact": f"{stage}-ui.txt"})
        path = root / "continuity.json"
        path.write_text(json.dumps(proof))
        return path, proof

    def test_one_conversation_checks_timeline_task_and_navigation_evidence(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            path, proof = self._conversation_fixture(root)
            candidate = {"binary_sha256": "candidate-hash"}
            self.assertTrue(acc.audit_conversation_proof(path, candidate)["ok"])
            chat_path = root / "reconnect-chat.json"
            original = json.loads(chat_path.read_text())
            for field, value in (("id", "another-chat"), ("lines", original["lines"] * 2),
                                 ("lines", [{"id": "replacement", "user": True, "text": "Build Pine Tap"}]),
                                 ("cards", []), ("cards", [{**original["cards"][0], "asked": "other-phone"}]),
                                 ("cards", [{**original["cards"][0], "folder": "/different/project"}])):
                altered = {**original, field: value}
                chat_path.write_text(json.dumps(altered))
                self.assertFalse(acc.audit_conversation_proof(path, candidate)["ok"], (field, value))
            chat_path.write_text(json.dumps(original))
            (root / "model_switch-ui.txt").write_text('composer.input sidebar.chats_heading')
            self.assertFalse(acc.audit_conversation_proof(path, candidate)["ok"])
            (root / "model_switch-ui.txt").write_text('composer.input')
            (root / "restart-state.json").write_text(json.dumps({"current": "single-chat"}))
            self.assertFalse(acc.audit_conversation_proof(path, candidate)["ok"])
            self._conversation_fixture(root)
            self.assertFalse(acc.audit_conversation_proof(path, {"binary_sha256": "stale"})["ok"])
            (root / "baseline-ui.txt").unlink()
            self.assertFalse(acc.audit_conversation_proof(path, candidate)["ok"])

    def test_one_conversation_cannot_pass_without_captured_continuity(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            app = _make_fake_candidate_app(root / "candidate")
            report = root / "report.json"
            report.write_text(json.dumps({"candidate": acc.collect_candidate_provenance(app), "target_phone_os": "v22", "cases": {}}))
            self.assertEqual(acc.main(["record-live", "--report", str(report), "--case", acc.CONVERSATION_CASE,
                "--status", "PASS", "--evidence-class", "live_hardware", "--phone-os", "v22"]), 1)
            self.assertEqual(json.loads(report.read_text())["cases"][acc.CONVERSATION_CASE]["status"], "FAIL")

    def test_provider_manifests_include_both_new_sessions_without_mac_chat(self) -> None:
        specs = acc._provider_host_test_specs()
        self.assertEqual({x["name"] for x in specs}, {"ClaudeCodeHost", "AntigravityHost"})
        self.assertTrue(all(path.is_file() for spec in specs for path in spec["sources"]))
        self.assertTrue(all(spec["name"] not in acc.FORBIDDEN_HOST_TESTS for spec in specs))

    def _provider_fixture(self, root, providers, stages=None):
        turns = []
        for i, provider in enumerate(providers):
            model = "model-" + provider
            log = root / f"runtime-{i}.log"
            log.write_text(f"{acc.PROVIDER_RUNTIME_NAMES[provider]} chat: {model} (4 models)\n")
            response = root / f"response-{i}.txt"
            response.write_text(f"Observed completed reply {i} from {provider}.")
            turns.append({"stage": stages[i] if stages else "mac_chat", "turn_id": f"turn-{i}",
                          "conversation_id": "same-chat", "provider": provider, "model": model,
                          "requested_at": f"2026-12-25T21:{i:02d}:00Z",
                          "captured_at": f"2026-12-25T21:{i:02d}:10Z",
                          "runtime_log": log.name, "response_artifact": response.name})
        path = root / "provider-proof.json"
        proof = {"candidate_binary_sha256": "candidate-hash", "phone_key": "handset-1", "turns": turns}
        path.write_text(json.dumps(proof))
        return path, proof

    def test_provider_switching_requires_real_artifacts_order_and_same_conversation(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            path, proof = self._provider_fixture(root, ["chatgpt", "claude", "antigravity", "chatgpt"])
            candidate = {"binary_sha256": "candidate-hash"}
            self.assertTrue(acc.audit_provider_proof(path, acc.PROVIDER_SWITCH_CASE, candidate)["ok"])
            for field, value in (("conversation_id", "new-chat"), ("provider", "chatgpt"),
                                 ("model", "wrong-model"), ("captured_at", "2026-12-24T00:00:00Z"),
                                 ("runtime_log", "missing.log"), ("response_artifact", "response-0.txt"),
                                 ("turn_id", "turn-0")):
                altered = json.loads(json.dumps(proof))
                altered["turns"][1][field] = value
                path.write_text(json.dumps(altered))
                self.assertFalse(acc.audit_provider_proof(path, acc.PROVIDER_SWITCH_CASE, candidate)["ok"], field)
            path.write_text(json.dumps(proof))
            self.assertFalse(acc.audit_provider_proof(path, acc.PROVIDER_SWITCH_CASE,
                {"binary_sha256": "different-candidate"})["ok"])
            (root / "runtime-1.log").write_text("Claude selected in Settings")
            self.assertFalse(acc.audit_provider_proof(path, acc.PROVIDER_SWITCH_CASE, candidate)["ok"])

    def test_provider_lifecycle_requires_all_workflows_and_matching_runtime(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            for case, provider in acc.PROVIDER_LIFECYCLE_CASES.items():
                stages = list(acc.PROVIDER_LIFECYCLE_STAGES)
                path, proof = self._provider_fixture(root, [provider] * len(stages), stages)
                candidate = {"binary_sha256": "candidate-hash"}
                self.assertTrue(acc.audit_provider_proof(path, case, candidate)["ok"])
                proof["turns"].pop()
                path.write_text(json.dumps(proof))
                self.assertFalse(acc.audit_provider_proof(path, case, candidate)["ok"])
                path, proof = self._provider_fixture(root, [provider] * len(stages), stages)
                (root / "runtime-0.log").write_text("Codex chat: gpt-6.1, low\n")
                self.assertFalse(acc.audit_provider_proof(path, case, candidate)["ok"])
                self.assertIn(case, acc.APP_BEHAVIOR_REQUIRED_CASES)
                self.assertIn(case, acc.LOG_AUDIT_REQUIRED_CASES)

    def test_provider_cases_reject_preview_and_bare_pass(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            app = _make_fake_candidate_app(root / "candidate")
            path = root / "report.json"
            report = {"candidate": acc.collect_candidate_provenance(app), "target_phone_os": "v22", "cases": {}}
            for case in (*acc.PROVIDER_LIFECYCLE_CASES, acc.PROVIDER_SWITCH_CASE):
                with self.assertRaises(acc.AcceptancePolicyError):
                    acc.validate_evidence_class(case, "isolated_preview")
                path.write_text(json.dumps(report))
                self.assertEqual(acc.main(["record-live", "--report", str(path), "--case", case,
                    "--status", "PASS", "--evidence-class", "live_hardware", "--phone-os", "v22"]), 1)
                recorded = json.loads(path.read_text())["cases"][case]
                self.assertEqual(recorded["status"], "FAIL")
                self.assertTrue(any("provider-proof" in issue for issue in recorded["issues"]))
            proof_path, proof = self._provider_fixture(root, ["chatgpt", "claude", "antigravity", "chatgpt"])
            proof["candidate_binary_sha256"] = report["candidate"]["binary_sha256"]
            proof_path.write_text(json.dumps(proof))
            path.write_text(json.dumps(report))
            self.assertEqual(acc.main(["record-live", "--report", str(path), "--case", acc.PROVIDER_SWITCH_CASE,
                "--status", "PASS", "--evidence-class", "live_hardware", "--phone-os", "v22",
                "--provider-proof", str(proof_path)]), 0)

    def test_bundle_integrity_uses_scanner_cli_and_signed_checks(self) -> None:
        with tempfile.TemporaryDirectory(prefix="violet-bundle-cli-") as td:
            root = Path(td)
            app = _make_fake_candidate_app(root)
            commands = []
            def run(command, **kwargs):
                commands.append(command)
                return acc.subprocess.CompletedProcess(command, 0, "", "")
            with patch.object(acc, "collect_candidate_provenance", return_value={"signing": {}}), \
                 patch.object(acc.subprocess, "run", side_effect=run):
                result = acc.run_candidate_bundle_integrity(app, root)
            scan = next(command for command in commands if "scan_macos_bundle.py" in str(command))
            self.assertEqual(scan[2], str(app))
            self.assertIn("--verify-signed", scan)
            self.assertNotIn("--app", scan)
            self.assertEqual(result["checks"]["scan_macos_bundle"], "PASS")

    def test_builder_permissions_regression_cannot_silently_skip_missing_modules(self) -> None:
        specs = acc._targeted_host_test_specs()
        builder = next(spec for spec in specs if spec["name"] == "CodexBuilderPermissionsHost")
        self.assertFalse(builder.get("skip_unless_standalone", False))
        self.assertEqual({path.stem for path in builder["sources"]}, {
            "AppModel", "AppModelCodex", "ChatLock", "Codex", "CodexDirectTools", "CodexLogin",
            "CodexBuilderPermissionsHost",
        })
        self.assertTrue(all(path.is_file() for path in builder["sources"]))
        model = next(spec for spec in specs if spec["name"] == "ModelSelectionHost")
        self.assertFalse(model.get("skip_unless_standalone", False))
        self.assertEqual({path.stem for path in model["sources"]}, {
            "AgentIsolation", "ModelSelection", "AppModel", "AppModelCodex", "ChatLock",
            "Codex", "CodexDirectTools", "CodexLogin", "ChatLockFake", "ModelSelectionHost",
        })
        self.assertTrue(all(path.is_file() for path in model["sources"]))
        for name, expected_stems in (
            ("AppLanguagePolicyHost", {"AppLanguagePolicy", "AppLanguagePolicyHost"}),
            ("BuildPlaceHost", {"BuildPlace", "AppLanguagePolicy", "BuildCardSource", "BroBuildReceipt", "BuildPlaceHost"}),
            ("PhoneChatsHost", {"AgentIsolation", "BuildPlace", "AppLanguagePolicy", "BuildCardSource", "UnifiedChatStore", "ChatDatabase", "TaskLifecycle", "PhoneChats", "PhoneChatsHost"}),
        ):
            spec = next(s for s in specs if s["name"] == name)
            self.assertFalse(spec.get("skip_unless_standalone", False))
            self.assertEqual({path.stem for path in spec["sources"]}, expected_stems)
            self.assertTrue(all(path.is_file() for path in spec["sources"]))
        self.assertTrue(all(spec["name"] not in acc.FORBIDDEN_HOST_TESTS for spec in specs))

    def test_paired_preview_inventory_cold_start_reconnect_and_stale_disk(self) -> None:
        with tempfile.TemporaryDirectory(prefix="violet-inventory-") as td:
            root = Path(td)
            proof = {"phone_key": "real-handset", "stages": []}
            for phase in ("cold_start", "reconnect"):
                stage = {"stage": phase}
                for side, names in (("phone", ["settings", "moonpop"]),
                                    ("preview", ["settings", "moonpop"]),
                                    ("preview_before", ["settings", "moonpop", "old-test-game"])):
                    path = root / f"{phase}-{side}.json"
                    path.write_text(json.dumps({"phone_key": "real-handset", "online": True,
                        "source": "physical_phone" if side == "phone" else "mac_preview",
                        "captured_at": "2026-12-25T23:50:00Z",
                        "apps": [{"name": name} for name in names]}))
                    stage[f"{side}_inventory"] = path.name
                proof["stages"].append(stage)
            path = root / "proof.json"
            path.write_text(json.dumps(proof))
            self.assertTrue(acc.audit_paired_preview_inventory(path)["ok"])
            preview = root / "cold_start-preview.json"
            capture = json.loads(preview.read_text())
            capture["apps"].append({"name": "old-test-game"})
            preview.write_text(json.dumps(capture))
            self.assertFalse(acc.audit_paired_preview_inventory(path)["ok"])
            capture["apps"].pop()
            capture["phone_key"] = "different-handset"
            preview.write_text(json.dumps(capture))
            self.assertFalse(acc.audit_paired_preview_inventory(path)["ok"])
            proof["stages"].pop()
            path.write_text(json.dumps(proof))
            self.assertFalse(acc.audit_paired_preview_inventory(path)["ok"])
            path.write_text(json.dumps({"phone_key": "real-handset", "generation": 1515}))
            self.assertFalse(acc.audit_paired_preview_inventory(path)["ok"])

    def test_every_used_control_endpoint_exists_in_capability_catalog(self) -> None:
        catalog = _REPO_ROOT / "companion" / "mac" / "VioletAgent" / "CapabilityCatalog.swift"
        src = catalog.read_text(encoding="utf-8")
        pairs = set(
            re.findall(r'httpMethod:\s*"([A-Z]+)",\s*httpPath:\s*"([^"]+)"', src)
        )
        for method, path in acc.USED_CONTROL_ENDPOINTS:
            self.assertIn(
                (method, path),
                pairs,
                f"Endpoint {method} {path} not registered in CapabilityCatalog.swift",
            )

    def test_guardrails_refuse_installed_app_and_live_support_dir(self) -> None:
        with self.assertRaises(acc.AcceptancePolicyError):
            acc.assert_safe_candidate_app(Path("/Applications/Violet Agent.app"))
        live_support = Path.home() / "Library" / "Application Support" / "Violet Agent"
        with self.assertRaises(acc.AcceptancePolicyError):
            acc.assert_safe_support_dir(live_support)
        with self.assertRaises(acc.AcceptancePolicyError):
            acc.assert_safe_support_dir(live_support / "phones" / "example")

    def test_mac_chat_host_explicitly_excluded(self) -> None:
        names = {spec["name"] for spec in acc._targeted_host_test_specs()}
        self.assertTrue(names.isdisjoint(acc.FORBIDDEN_HOST_TESTS))
        self.assertIn("MacChatHost", acc.FORBIDDEN_HOST_TESTS)

    def test_preview_or_mock_never_counts_as_live_hardware(self) -> None:
        for bad_class in ("isolated_preview", "host_unit", "static_bundle"):
            with self.assertRaises(acc.AcceptancePolicyError):
                acc.validate_evidence_class("live_chatgpt_app_lifecycle", bad_class)
            with self.assertRaises(acc.AcceptancePolicyError):
                acc.validate_evidence_class("live_screen_share_gpu_current", bad_class)
        acc.validate_evidence_class("live_chatgpt_app_lifecycle", "live_hardware")

        with tempfile.TemporaryDirectory(prefix="violet-acc-tamper-") as td:
            app = _make_fake_candidate_app(Path(td))
            cand = acc.collect_candidate_provenance(app)
            report = {
                "candidate": cand,
                "target_phone_os": "v22",
                "cases": {
                    "live_violet_hybrid_app_lifecycle": {
                        "status": "PASS",
                        "evidence_class": "isolated_preview",
                        "provenance": dict(cand, phone_os="v22"),
                        "issues": [],
                    }
                },
            }
            ev = acc.evaluate_report(report, expected_candidate=cand, expected_phone_os="v22")
            self.assertEqual(ev["cases"]["live_violet_hybrid_app_lifecycle"]["status"], "FAIL")
            self.assertEqual(ev["summary"]["verdict"], "FAIL")

    def test_unrun_stays_explicit_and_staleness_caught_on_hash_or_phone_os_change(self) -> None:
        with tempfile.TemporaryDirectory(prefix="violet-acc-stale-") as td:
            tmp = Path(td)
            app1 = _make_fake_candidate_app(tmp / "c1", version="1.4.13", build="32", binary_bytes=b"BIN-A")
            app2 = _make_fake_candidate_app(tmp / "c2", version="1.4.13", build="32", binary_bytes=b"BIN-B")
            cand1 = acc.collect_candidate_provenance(app1)
            cand2 = acc.collect_candidate_provenance(app2)

            report = {
                "candidate": cand1,
                "target_phone_os": "v22",
                "cases": {
                    "candidate_bundle_integrity": {
                        "status": "PASS",
                        "evidence_class": "static_bundle",
                        "provenance": dict(cand1),
                        "issues": [],
                    },
                    "live_connection_and_chat": {
                        "status": "PASS",
                        "evidence_class": "live_hardware",
                        "provenance": dict(cand1, phone_os="v22"),
                        "issues": [],
                    },
                },
            }
            ev1 = acc.evaluate_report(report, expected_candidate=cand1, expected_phone_os="v22")
            self.assertEqual(ev1["summary"]["verdict"], "INCOMPLETE")
            self.assertEqual(ev1["summary"]["counts"]["PASS"], 2)
            self.assertEqual(ev1["summary"]["counts"]["UNRUN"], len(acc.ACCEPTANCE_CASES) - 2)

            ev_hash = acc.evaluate_report(report, expected_candidate=cand2, expected_phone_os="v22")
            self.assertEqual(ev_hash["cases"]["candidate_bundle_integrity"]["status"], "STALE")
            self.assertEqual(ev_hash["cases"]["live_connection_and_chat"]["status"], "STALE")

            ev_phone = acc.evaluate_report(report, expected_candidate=cand1, expected_phone_os="v23")
            self.assertEqual(ev_phone["cases"]["candidate_bundle_integrity"]["status"], "PASS")
            self.assertEqual(ev_phone["cases"]["live_connection_and_chat"]["status"], "STALE")

    def test_unified_chat_store_and_log_auditors(self) -> None:
        clean = acc.audit_text_for_regressions(
            "Assistant: Built Berry Tap and installed it on your phone.",
            requested_model="gpt-6.1-terra",
            actual_model="gpt-6.1-terra",
        )
        self.assertTrue(clean["ok"])

        leaked = acc.audit_text_for_regressions("Route: codex\nI will build Berry Tap now.")
        self.assertFalse(leaked["ok"])
        self.assertEqual(leaked["findings"][0]["kind"], "route_codex_leakage")

        web_run = acc.audit_text_for_regressions(
            "Codex builder error 400: reserved tool name 'web.run' is not allowed"
        )
        self.assertFalse(web_run["ok"])
        self.assertEqual(web_run["findings"][0]["kind"], "web_run_builder_rejection")

        wrong_model = acc.audit_text_for_regressions(
            "Hello!",
            requested_model="gpt-6.2-sol",
            actual_model="inkling-2-mini",
        )
        self.assertFalse(wrong_model["ok"])
        self.assertEqual(wrong_model["findings"][0]["kind"], "silent_wrong_model")

        # 1.4.13 UnifiedChatStore layout: chats/state.json -> chats/<current>.json
        with tempfile.TemporaryDirectory(prefix="violet-acc-uchat-") as td:
            support = Path(td)
            chats_dir = support / "chats"
            chats_dir.mkdir()
            cid = "11111111-2222-3333-4444-555555555555"
            (chats_dir / "state.json").write_text(
                json.dumps({"version": 1, "current": cid}),
                encoding="utf-8",
            )
            (chats_dir / f"{cid}.json").write_text(
                json.dumps(
                    {
                        "version": 1,
                        "id": cid,
                        "model": {"kind": "chatgpt", "model": "gpt-6.1-terra"},
                        "lines": [
                            {"id": "1", "user": True, "text": "Build berry tap"},
                            {"id": "2", "user": False, "text": "Route: codex\nBuilding now."},
                        ],
                        "cards": [{"id": "c1", "title": "Berry Tap", "stage": "building", "words": "Building"}],
                    }
                ),
                encoding="utf-8",
            )
            cres = acc.audit_unified_chat(support, requested_model="gpt-6.2-sol")
            self.assertFalse(cres["ok"])
            kinds = {f["kind"] for f in cres["findings"]}
            self.assertIn("route_codex_leakage", kinds)
            self.assertIn("silent_wrong_model", kinds)

    def test_capacity_failure_and_overlapping_chat_boxes(self) -> None:
        ok = acc.check_capacity_failure_actionable(
            "Install failed: The phone's app space is full; remove an app to free a slot.",
            apps_before=["pebbletap", "berrytap"],
            apps_after=["pebbletap", "berrytap"],
            data_before={"pebbletap": {"score": 18}},
            data_after={"pebbletap": {"score": 18}},
        )
        self.assertTrue(ok["ok"])

        lost = acc.check_capacity_failure_actionable(
            "Unknown error 500",
            apps_before=["pebbletap", "berrytap"],
            apps_after=["pebbletap"],
            data_before={"pebbletap": {"score": 18}},
            data_after={"pebbletap": {"score": 0}},
        )
        self.assertFalse(lost["ok"])
        self.assertEqual(len(lost["issues"]), 3)

        clean_boxes = [
            {"id": "chat.msg.user.1", "frame": {"x": 40, "y": 100, "width": 300, "height": 40}},
            {"id": "chat.msg.agent.2", "frame": {"x": 40, "y": 152, "width": 420, "height": 80}},
            {"id": "composer.input", "frame": {"x": 40, "y": 600, "width": 500, "height": 54}},
        ]
        self.assertTrue(acc.check_overlapping_chat_boxes(clean_boxes)["ok"])

        overlapping = [
            {"id": "chat.msg.user.1", "frame": {"x": 40, "y": 100, "width": 300, "height": 60}},
            {"id": "chat.msg.agent.2", "frame": {"x": 40, "y": 140, "width": 420, "height": 80}},
        ]
        res = acc.check_overlapping_chat_boxes(overlapping)
        self.assertFalse(res["ok"])
        self.assertEqual(res["overlaps"][0]["overlap_y"], 20.0)

    def test_screenshot_change_restoration_and_screen_share_proofs(self) -> None:
        with tempfile.TemporaryDirectory(prefix="violet-acc-imgs-") as td:
            tmp = Path(td)
            base = tmp / "base.png"
            edited = tmp / "edited.png"
            restored = tmp / "restored.png"
            blank = tmp / "blank.png"
            base.write_bytes(_make_patterned_png(64, 64, seed=1))
            edited.write_bytes(_make_patterned_png(64, 64, seed=2))
            restored.write_bytes(_make_patterned_png(64, 64, seed=1))
            blank.write_bytes(_make_solid_png(64, 64, (0, 0, 0)))

            # Valid OS edit restoration
            self.assertTrue(acc.audit_os_edit_restoration(base, edited, restored)["ok"])
            # Unchanged edited frame fails
            self.assertFalse(acc.audit_os_edit_restoration(base, base, restored)["ok"])
            # Unrestored frame fails
            self.assertFalse(acc.audit_os_edit_restoration(base, edited, edited)["ok"])

            # Before/after interactive change
            self.assertTrue(acc.audit_before_after_screenshots("play", base, edited)["ok"])
            self.assertFalse(acc.audit_before_after_screenshots("stale", base, base)["ok"])
            self.assertFalse(acc.audit_before_after_screenshots("blank", base, blank)["ok"])

            # Screen share 4-stage proof
            stages = {}
            for idx, name in enumerate(acc.REQUIRED_SCREEN_SHARE_STAGES, start=1):
                p = tmp / f"{name}.png"
                p.write_bytes(_make_patterned_png(64, 64, seed=idx + 5))
                stages[name] = p
            self.assertTrue(acc.audit_screen_share_sequence(stages)["ok"])
            stages_blank = dict(stages, arrakis_gpu=blank)
            self.assertFalse(acc.audit_screen_share_sequence(stages_blank)["ok"])
            stages_stale = dict(stages, app_switch=stages["home"])
            self.assertFalse(acc.audit_screen_share_sequence(stages_stale)["ok"])

    def test_record_live_rejects_bare_pass_and_enforces_behavior_proof(self) -> None:
        with tempfile.TemporaryDirectory(prefix="violet-acc-cli-") as td:
            tmp = Path(td)
            app = _make_fake_candidate_app(tmp / "cand")
            cand = acc.collect_candidate_provenance(app)
            report_path = tmp / "out" / "acceptance-report.json"
            report_path.parent.mkdir(parents=True, exist_ok=True)
            report = {
                "schema": acc.SCHEMA_VERSION,
                "candidate": cand,
                "target_phone_os": "v22",
                "cases": {s.id: acc.make_unrun_entry(s) for s in acc.ACCEPTANCE_CASES},
            }
            acc.write_report_pair(acc.evaluate_report(report), report_path)

            # Preview evidence for live_hardware -> policy exit code 3
            rc_bad_cls = acc.main(
                [
                    "record-live",
                    "--report", str(report_path),
                    "--case", "live_chatgpt_app_lifecycle",
                    "--status", "PASS",
                    "--evidence-class", "isolated_preview",
                    "--phone-os", "v22",
                ]
            )
            self.assertEqual(rc_bad_cls, 3)

            # Bare PASS without log, before/after screenshots, or behavior proof -> FAIL (exit 1)
            rc_bare = acc.main(
                [
                    "record-live",
                    "--report", str(report_path),
                    "--case", "live_chatgpt_app_lifecycle",
                    "--status", "PASS",
                    "--evidence-class", "live_hardware",
                    "--phone-os", "v22",
                ]
            )
            self.assertEqual(rc_bare, 1)

            # Inventory parity cannot be marked PASS using a log or cached marker alone.
            rc_inventory = acc.main([
                "record-live", "--report", str(report_path),
                "--case", "live_paired_preview_inventory", "--status", "PASS",
                "--evidence-class", "live_hardware", "--phone-os", "v22",
            ])
            self.assertEqual(rc_inventory, 1)
            saved_inventory = json.loads(report_path.read_text(encoding="utf-8"))
            self.assertEqual(saved_inventory["cases"]["live_paired_preview_inventory"]["status"], "FAIL")

            # Launch-only behavior proof is rejected
            launch_only = tmp / "launch_only.json"
            launch_only.write_text(
                json.dumps(
                    {
                        "requested_behavior": "music app audible playback",
                        "observed_outcome": "app opened",
                        "verified": True,
                        "launch_only": True,
                    }
                ),
                encoding="utf-8",
            )
            self.assertFalse(acc.audit_behavior_proof(launch_only)["ok"])

            # Full valid evidence passes
            log_p = tmp / "agent.log"
            log_p.write_text("installed pebbletap: true\n", encoding="utf-8")
            open_p = tmp / "open.png"
            played_p = tmp / "played.png"
            open_p.write_bytes(_make_patterned_png(64, 64, seed=20))
            played_p.write_bytes(_make_patterned_png(64, 64, seed=21))
            proof_p = tmp / "behavior.json"
            proof_p.write_text(
                json.dumps(
                    {
                        "requested_behavior": "tap game increments score +1 then +5 after update preserving saved score",
                        "observed_outcome": "v1 0->3; v2 updated and resumed at 3->18",
                        "verified": True,
                        "launch_only": False,
                    }
                ),
                encoding="utf-8",
            )
            rc_ok = acc.main(
                [
                    "record-live",
                    "--report", str(report_path),
                    "--case", "live_chatgpt_app_lifecycle",
                    "--status", "PASS",
                    "--evidence-class", "live_hardware",
                    "--phone-os", "v22",
                    "--phone-board", "fogona",
                    "--log", str(log_p),
                    "--before-after", f"v2_play={open_p}:{played_p}",
                    "--behavior-proof", str(proof_p),
                ]
            )
            self.assertEqual(rc_ok, 0)
            saved = json.loads(report_path.read_text(encoding="utf-8"))
            self.assertEqual(saved["cases"]["live_chatgpt_app_lifecycle"]["status"], "PASS")
            self.assertEqual(saved["cases"]["live_screen_share_gpu_current"]["status"], "UNRUN")

    def test_game_addition_workspace_fallback_vbdl_timeout_and_python_to_native_promotion(self) -> None:
        # Normal Mac-chat build fallback (Moon Pop pattern) and VBDL1 capacity timeout (Dead West pattern)
        fb = acc.audit_text_for_regressions(
            "The app builder couldn’t read this project folder, so I’ll compile it with Preview’s local build tools."
        )
        self.assertFalse(fb["ok"])
        self.assertEqual(fb["findings"][0]["kind"], "managed_workspace_build_fallback")

        ws_err = acc.audit_text_for_regressions(
            "workspacePath must reside inside a managed workspace directory."
        )
        self.assertFalse(ws_err["ok"])
        self.assertEqual(ws_err["findings"][0]["kind"], "managed_workspace_build_fallback")

        vbdl = acc.audit_text_for_regressions(
            "Shared-RAM VBDL1 bundle push for 'dead-west' failed or timed out."
        )
        self.assertFalse(vbdl["ok"])
        self.assertEqual(vbdl["findings"][0]["kind"], "vbdl1_capacity_timeout")

        # Python -> native Send to Phone promotion validation
        with tempfile.TemporaryDirectory(prefix="violet-acc-promo-") as td:
            tmp = Path(td)
            bad_emu = tmp / "bad_emu.json"
            bad_emu.write_text(
                json.dumps(
                    {
                        "app_name": "littl_xmas",
                        "before_format": "python",
                        "after_format": "native",
                        "before_sha256": "aaa",
                        "after_sha256": "bbb",
                        "after_artifact_path": "/support/os-workspace/build/open-cargo/aarch64-unknown-linux-musl/emu-fast/littl_xmas",
                        "verified_on_phone": True,
                    }
                ),
                encoding="utf-8",
            )
            r_emu = acc.audit_python_to_native_promotion(
                bad_emu,
                log_texts=["Refused to ship emu-fast artifact (littl_xmas) to a physical Violet phone."],
            )
            self.assertFalse(r_emu["ok"])
            self.assertGreaterEqual(len(r_emu["issues"]), 2)

            stale_py = tmp / "stale_py.json"
            stale_py.write_text(
                json.dumps(
                    {
                        "app_name": "littl_xmas",
                        "before_format": "python",
                        "after_format": "native",
                        "before_sha256": "aaa",
                        "after_sha256": "bbb",
                        "after_artifact_path": "/support/phones/p1/workspace/target/aarch64-unknown-linux-musl/agent/littl_xmas",
                        "verified_on_phone": True,
                    }
                ),
                encoding="utf-8",
            )
            r_stale = acc.audit_python_to_native_promotion(
                stale_py,
                log_texts=[
                    'installed littl_xmas: true in 0.0 s\n'
                    'timing {"language":"python","bytes":1925,"name":"littl_xmas"}\n'
                ],
            )
            self.assertFalse(r_stale["ok"])
            self.assertTrue(any("language=python" in i for i in r_stale["issues"]))

            good = acc.audit_python_to_native_promotion(
                stale_py,
                log_texts=[
                    'installed littl_xmas: true in 0.9 s\n'
                    'timing {"language":"rust","bytes":912340,"name":"littl_xmas"}\n'
                ],
            )
            self.assertTrue(good["ok"], good)

    def test_christmas_radio_immediate_exit_positive_negative_and_stale_log_fixtures(self) -> None:
        with tempfile.TemporaryDirectory(prefix="violet-acc-christmasrad-") as td:
            tmp = Path(td)
            home_png = tmp / "home.png"
            launch_png = tmp / "christmasrad_launch.png"
            sustained_png = tmp / "christmasrad_sustained.png"
            blank_png = tmp / "blank.png"
            home_png.write_bytes(_make_patterned_png(64, 64, seed=10))
            launch_png.write_bytes(_make_patterned_png(64, 64, seed=20))
            sustained_png.write_bytes(_make_patterned_png(64, 64, seed=21))
            blank_png.write_bytes(_make_solid_png(64, 64, (0, 0, 0)))

            def write_proof(name: str, **overrides) -> Path:
                payload = {
                    "app_name": "christmasrad",
                    "phone_key": "SHS5",
                    "phone_os": "v22",
                    "install_succeeded": True,
                    "launched_at": "2026-12-25T16:15:00Z",
                    "log_captured_at": "2026-12-25T16:15:04Z",
                    "sustained_after_ms": 2500,
                    "foreground_after_launch": "christmasrad",
                    "foreground_sustained": "christmasrad",
                    "home_screenshot": home_png.name,
                    "launch_screenshot": launch_png.name,
                    "sustained_screenshot": sustained_png.name,
                    "log_path": "positive.log",
                }
                payload.update(overrides)
                p = tmp / name
                p.write_text(json.dumps(payload), encoding="utf-8")
                return p

            # 1. Positive fixture: install succeeded, fresh launch log, non-blank drawing distinct from Home,
            #    and continued foreground.
            (tmp / "positive.log").write_text(
                "2026-12-25T16:14:55Z installed christmasrad: true\n"
                "2026-12-25T16:15:01Z home: opening christmasrad\n"
                "2026-12-25T16:15:02Z christmasrad: streaming station ready, frame=1\n"
                "2026-12-25T16:15:03Z christmasrad: foreground frame=24\n",
                encoding="utf-8",
            )
            pos_proof = write_proof("pos.json", log_path="positive.log")
            pos_res = acc.audit_app_launch_foreground(pos_proof)
            self.assertTrue(pos_res["ok"], pos_res)
            self.assertIsNone(pos_res["trace"])

            # Positive ring-buffer fixture: old historical crash before reinstall, followed by fresh clean launch.
            (tmp / "recovered.log").write_text(
                "2026-12-25T15:00:01Z home: opening christmasrad\n"
                "Traceback (most recent call last):\n"
                '  File "/apps/christmasrad", line 12, in <module>\n'
                "    import audioop\n"
                "ModuleNotFoundError: No module named 'audioop'\n"
                "christmasrad: exit status 1\n"
                "2026-12-25T16:14:55Z installed christmasrad: true\n"
                "2026-12-25T16:15:01Z home: opening christmasrad\n"
                "2026-12-25T16:15:03Z christmasrad: foreground frame=30\n",
                encoding="utf-8",
            )
            rec_proof = write_proof("recovered.json", log_path="recovered.log")
            self.assertTrue(acc.audit_app_launch_foreground(rec_proof)["ok"])

            # 2. Negative fixture: exact SHS5 v22 fogona-host all Christmas Radio immediate-exit regression.
            crash_log_text = (
                "2026-12-25T16:14:55Z installed christmasrad: true\n"
                "2026-12-25T16:15:01Z home: opening christmasrad\n"
                "Traceback (most recent call last):\n"
                '  File "/apps/christmasrad", line 12, in <module>\n'
                "    import audioop\n"
                "ModuleNotFoundError: No module named 'audioop'\n"
                "christmasrad: exit status 1\n"
            )
            (tmp / "crash.log").write_text(crash_log_text, encoding="utf-8")
            crash_proof = write_proof(
                "crash.json",
                log_path="crash.log",
                foreground_sustained="home",
                sustained_screenshot=home_png.name,
            )
            crash_res = acc.audit_app_launch_foreground(crash_proof)
            self.assertFalse(crash_res["ok"])
            self.assertIsNotNone(crash_res["trace"])
            for token in ("Traceback", "/apps/christmasrad", "ModuleNotFoundError", "audioop", "exit status 1"):
                self.assertIn(token, crash_res["trace"])
            joined_issues = "\n".join(crash_res["issues"])
            self.assertIn("immediately returned to Home", joined_issues)
            self.assertIn("sustained_screenshot matches Home", joined_issues)
            self.assertIn("ModuleNotFoundError: No module named 'audioop'", joined_issues)
            self.assertIn("exit status 1", joined_issues)

            # General log regression auditor also catches it and surfaces trace.
            reg = acc.audit_text_for_regressions(crash_log_text)
            self.assertFalse(reg["ok"])
            exit_finding = next(f for f in reg["findings"] if f["kind"] == "app_immediate_exit")
            self.assertEqual(exit_finding["app_name"], "christmasrad")
            self.assertEqual(exit_finding["exit_status"], 1)
            self.assertIn("audioop", exit_finding["trace"])

            # Negative fixture: immediate return to Home / blank launch even without Python traceback.
            silent_return_proof = write_proof(
                "silent_return.json",
                log_path="positive.log",
                foreground_sustained="home",
                launch_screenshot=blank_png.name,
                sustained_screenshot=home_png.name,
            )
            silent_res = acc.audit_app_launch_foreground(silent_return_proof)
            self.assertFalse(silent_res["ok"])
            silent_issues = "\n".join(silent_res["issues"])
            self.assertIn("immediately returned to Home", silent_issues)
            self.assertIn("launch_screenshot appears blank", silent_issues)
            self.assertIn("sustained_screenshot matches Home", silent_issues)

            # 3. Stale log fixtures:
            # 3a. log_captured_at predates launched_at.
            stale_ts_proof = write_proof(
                "stale_ts.json",
                log_path="positive.log",
                log_captured_at="2026-12-25T16:14:00Z",
            )
            stale_ts_res = acc.audit_app_launch_foreground(stale_ts_proof)
            self.assertFalse(stale_ts_res["ok"])
            self.assertTrue(any("Stale log" in i and "log_captured_at" in i for i in stale_ts_res["issues"]))

            # 3b. Stale/incomplete log missing `home: opening christmasrad` (install-only / other app).
            (tmp / "stale_missing.log").write_text(
                "2026-12-25T16:14:55Z installed christmasrad: true\n"
                "2026-12-25T16:14:56Z home: opening settings\n",
                encoding="utf-8",
            )
            stale_missing_proof = write_proof("stale_missing.json", log_path="stale_missing.log")
            stale_missing_res = acc.audit_app_launch_foreground(stale_missing_proof)
            self.assertFalse(stale_missing_res["ok"])
            self.assertTrue(
                any("missing 'home: opening christmasrad'" in i for i in stale_missing_res["issues"])
            )

            # 3c. Stale prior-run timestamp on `home: opening christmasrad` even when log_captured_at is fresh.
            (tmp / "stale_event.log").write_text(
                "2026-12-25T15:30:00Z home: opening christmasrad\n"
                "2026-12-25T15:30:02Z christmasrad: old run frame=5\n",
                encoding="utf-8",
            )
            stale_event_proof = write_proof("stale_event.json", log_path="stale_event.log")
            stale_event_res = acc.audit_app_launch_foreground(stale_event_proof)
            self.assertFalse(stale_event_res["ok"])
            self.assertTrue(
                any("Stale log" in i and "predates launched_at" in i for i in stale_event_res["issues"])
            )

            # 4. End-to-end record-live enforcement for `live_python_app_launch_stability`.
            app = _make_fake_candidate_app(tmp / "cand")
            cand = acc.collect_candidate_provenance(app)
            report_path = tmp / "out" / "acceptance-report.json"
            report = {
                "schema": acc.SCHEMA_VERSION,
                "candidate": cand,
                "target_phone_os": "v22",
                "cases": {s.id: acc.make_unrun_entry(s) for s in acc.ACCEPTANCE_CASES},
            }
            acc.write_report_pair(acc.evaluate_report(report), report_path)

            # Bare PASS rejected.
            rc_bare = acc.main([
                "record-live", "--report", str(report_path),
                "--case", "live_python_app_launch_stability", "--status", "PASS",
                "--evidence-class", "live_hardware", "--phone-os", "v22",
            ])
            self.assertEqual(rc_bare, 1)

            # Negative crash fixture rejected with trace surfaced in saved report.
            rc_crash = acc.main([
                "record-live", "--report", str(report_path),
                "--case", "live_python_app_launch_stability", "--status", "PASS",
                "--evidence-class", "live_hardware", "--phone-os", "v22", "--phone-board", "fogona",
                "--launch-proof", str(crash_proof),
            ])
            self.assertEqual(rc_crash, 1)
            saved_fail = json.loads(report_path.read_text(encoding="utf-8"))
            case_fail = saved_fail["cases"]["live_python_app_launch_stability"]
            self.assertEqual(case_fail["status"], "FAIL")
            self.assertIn("ModuleNotFoundError: No module named 'audioop'", "\n".join(case_fail["issues"]))
            summary_md = report_path.with_name("acceptance-summary.md").read_text(encoding="utf-8")
            self.assertIn("ModuleNotFoundError: No module named 'audioop'", summary_md)
            self.assertIn("immediately returned to Home", summary_md)

            # Positive fixture passes.
            rc_pass = acc.main([
                "record-live", "--report", str(report_path),
                "--case", "live_python_app_launch_stability", "--status", "PASS",
                "--evidence-class", "live_hardware", "--phone-os", "v22", "--phone-board", "fogona",
                "--launch-proof", str(pos_proof),
            ])
            self.assertEqual(rc_pass, 0)
            saved_pass = json.loads(report_path.read_text(encoding="utf-8"))
            self.assertEqual(saved_pass["cases"]["live_python_app_launch_stability"]["status"], "PASS")


class PhysicalThisAppTests(unittest.TestCase):
    def fixture(self, root):
        proof = {"candidate_binary_sha256": "hash", "phone_key": "physical-a", "phone_os": "22"}
        payloads = [
            {"foreground": True, "project_id": "owned", "package": "counter", "saved_progress": 7, "function_value": 1, "source_sha256": "original"},
            {"input_origin": "physical_side_button", "event_id": "press"},
            {"input_origin": "handset_microphone", "trigger_event_id": "press", "turn_id": "turn", "transcript": "Change this app to add two"},
            {"turn_id": "turn", "source_project_id": "owned", "owner_id": "owner", "ownership": "owned", "task_id": "task", "mode": "owned_update", "provider": "chatgpt", "model": "actual-model", "target": "physical-a"},
            {"build_id": "build", "task_id": "task", "acknowledged": True, "project_id": "owned", "package": "counter", "target": "physical-a"},
            {"foreground": True, "project_id": "owned", "package": "counter", "saved_progress": 7, "function_value": 2},
        ]
        for n, (key, data) in enumerate(zip(("before", "trigger", "recognition", "routing", "install", "after"), payloads)):
            data.update(source="physical_phone", phone_key="physical-a", candidate_binary_sha256="hash", captured_at=f"2026-12-25T12:00:0{n}Z")
            proof[key] = key + ".json"
            (root / proof[key]).write_text(json.dumps(data))
        proof["physical_observation"] = "operator.json"
        (root / "operator.json").write_text(json.dumps({"observer": "tester", "verified": True, "actuation": "physical_side_button"}))
        proof["handset_audio"] = "voice.wav"
        import wave
        with wave.open(str(root / "voice.wav"), "wb") as wav:
            wav.setnchannels(1); wav.setsampwidth(2); wav.setframerate(16000); wav.writeframes(bytes(128))
        path = root / "proof.json"; path.write_text(json.dumps(proof)); return path, proof

    def test_real_case_accepts_owned_update_and_preserved_fork(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp); path, proof = self.fixture(root)
            self.assertTrue(acc.audit_physical_this_app(path, {"binary_sha256": "hash"})["ok"])
            route = json.loads((root / "routing.json").read_text()); route["mode"] = "separate_fork"; (root / "routing.json").write_text(json.dumps(route))
            original = json.loads((root / "before.json").read_text()); original["captured_at"] = "2026-12-25T12:00:06Z"; (root / "original.json").write_text(json.dumps(original)); proof["original_after"] = "original.json"; path.write_text(json.dumps(proof))
            for name in ("install", "after"):
                item = json.loads((root / (name + ".json")).read_text()); item.update(project_id="fork", package="counterfork"); (root / (name + ".json")).write_text(json.dumps(item))
            self.assertTrue(acc.audit_physical_this_app(path, {"binary_sha256": "hash"})["ok"])
            original["saved_progress"] = 0; (root / "original.json").write_text(json.dumps(original))
            self.assertFalse(acc.audit_physical_this_app(path, {"binary_sha256": "hash"})["ok"])

    def test_accepts_implicit_natural_requests_with_correlated_evidence(self):
        for transcript in ("Can you make the numbers bigger?", "Could you make it add two?", "Change this app to add two"):
            with self.subTest(transcript=transcript), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp); path, _ = self.fixture(root)
                recognition = root / "recognition.json"
                event = json.loads(recognition.read_text()); event["transcript"] = transcript
                recognition.write_text(json.dumps(event))
                self.assertTrue(acc.audit_physical_this_app(path, {"binary_sha256": "hash"})["ok"])

    def test_rejects_missing_or_invalid_transcript(self):
        for transcript in (None, "", " \n\t ", 42, ["Can you make the numbers bigger?"]):
            with self.subTest(transcript=transcript), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp); path, _ = self.fixture(root)
                recognition = root / "recognition.json"
                event = json.loads(recognition.read_text()); event["transcript"] = transcript
                recognition.write_text(json.dumps(event))
                self.assertFalse(acc.audit_physical_this_app(path, {"binary_sha256": "hash"})["ok"])

    def test_rejects_substitutes_wrong_identity_lost_state_and_wrong_routing(self):
        mutations = [("trigger", "input_origin", "injected_button"), ("recognition", "input_origin", "text"), ("before", "source", "mac_preview"), ("routing", "source_project_id", "wrong"), ("routing", "target", "preview"), ("after", "project_id", "different"), ("after", "saved_progress", 0), ("after", "function_value", 1), ("install", "acknowledged", False), ("recognition", "trigger_event_id", "other"), ("recognition", "turn_id", ""), ("routing", "turn_id", "different-turn"), ("install", "task_id", "different-task"), ("after", "captured_at", "2026-12-25T11:00:00Z")]
        for phase, key, value in mutations:
            with self.subTest(phase=phase, key=key), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp); path, _ = self.fixture(root); p = root / (phase + ".json"); event = json.loads(p.read_text()); event[key] = value; p.write_text(json.dumps(event))
                self.assertFalse(acc.audit_physical_this_app(path, {"binary_sha256": "hash"})["ok"])

    def test_cli_rejects_bare_pass_and_malformed_capture(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp); app = _make_fake_candidate_app(root / "candidate")
            report = root / "report.json"
            report.write_text(json.dumps({"candidate": acc.collect_candidate_provenance(app), "target_phone_os": "22", "cases": {}}))
            self.assertEqual(acc.main(["record-live", "--report", str(report), "--case", acc.PHYSICAL_THIS_APP_CASE,
                "--status", "PASS", "--evidence-class", "live_hardware", "--phone-os", "22"]), 1)
            result = json.loads(report.read_text())["cases"][acc.PHYSICAL_THIS_APP_CASE]
            self.assertEqual(result["status"], "FAIL")
            self.assertTrue(any("--this-app-proof" in issue for issue in result["issues"]))
            proof, _ = self.fixture(root)
            (root / "trigger.json").write_text("[]")
            self.assertFalse(acc.audit_physical_this_app(proof, {"binary_sha256": "hash"})["ok"])

    def test_requires_current_candidate_audio_and_physical_evidence_class(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp); path, _ = self.fixture(root)
            self.assertFalse(acc.audit_physical_this_app(path, {"binary_sha256": "new"})["ok"])
            (root / "voice.wav").write_text("typed transcript")
            self.assertFalse(acc.audit_physical_this_app(path, {"binary_sha256": "hash"})["ok"])
        for substitute in ("host_unit", "isolated_preview"):
            with self.assertRaises(acc.AcceptancePolicyError):
                acc.validate_evidence_class(acc.PHYSICAL_THIS_APP_CASE, substitute)


if __name__ == "__main__":
    unittest.main()
