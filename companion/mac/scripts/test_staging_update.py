#!/usr/bin/env python3
"""End-to-end staging verification for Violet Agent's Sparkle 2 in-app updater.

Tests a real Developer-ID-signed older Violet Agent.app (1.1 build 2) against a local
staging feed serving a signed UDZO DMG (1.2 build 3) across all required scenarios:
  1. up-to-date (+ launch check and periodic check while open, no startup pop-up)
  2. checks disabled (persistent toggle off -> zero network requests)
  3. bad signature:
     3a. tampered/mismatched appcast signature rejected (SURequireSignedFeed=YES)
     3b. tampered DMG archive rejected before extraction (SUVerifyUpdateBeforeExtraction=YES)
  4. failed download (HTTP 404 -> retryable error state, installed app untouched)
  5. successful restart (older signed 1.1/2 downloads signed 1.2/3 DMG, verifies EdDSA
     + Developer ID code signing, replaces bundle, relaunches as new PID 1.2/3)
"""
from __future__ import annotations

import argparse
import hashlib
import http.server
import json
import os
import plistlib
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parents[2]
DEFAULT_APP = REPO_ROOT / "build" / "mac-agent" / "Build" / "Products" / "Release" / "Violet Agent.app"
DEFAULT_SPARKLE_BIN = REPO_ROOT / "build" / "sparkle" / "bin"
DEFAULT_ENTITLEMENTS = REPO_ROOT / "companion" / "mac" / "VioletAgent" / "VioletAgent.entitlements"
DEFAULT_DEV_ID = "6E1739CEBD219E54CDA4421ABE2496ADBBA3A4FF"
BUNDLE_ID = "com.immortal.violet.agent"

sys.path.insert(0, str(SCRIPTS_DIR))
import generate_appcast  # noqa: E402
import sparkle_framework  # noqa: E402


def generate_ephemeral_ed25519(out_dir: Path) -> tuple[Path, str]:
    """Generate a throwaway Ed25519 keypair via CryptoKit without touching Keychain."""
    swift_code = (
        "import CryptoKit\n"
        "import Foundation\n"
        "let k = Curve25519.Signing.PrivateKey()\n"
        "print(k.rawRepresentation.base64EncodedString())\n"
        "print(k.publicKey.rawRepresentation.base64EncodedString())\n"
    )
    out = subprocess.check_output(["/usr/bin/swift", "-e", swift_code], text=True).strip().splitlines()
    if len(out) != 2:
        raise RuntimeError(f"Unexpected keygen output: {out!r}")
    seed_b64, pub_b64 = out[0].strip(), out[1].strip()
    priv_path = out_dir / "staging-ed25519.key"
    priv_path.write_text(seed_b64 + "\n", encoding="utf-8")
    priv_path.chmod(0o600)
    return priv_path, pub_b64


def sign_app_inside_out(app: Path, identity: str, entitlements: Path) -> None:
    """Developer-ID sign nested binaries, frameworks, Sparkle inside-out, and app last."""
    extra = ["--timestamp"] if identity != "-" else []

    def cs(path: Path, runtime: bool = True, ent: Path | None = None) -> None:
        cmd = ["/usr/bin/codesign", "--force", "--sign", identity]
        if runtime:
            cmd += ["--options", "runtime"]
        cmd += extra
        if ent is not None:
            cmd += ["--entitlements", str(ent)]
        cmd.append(str(path))
        subprocess.run(cmd, check=True, capture_output=True, text=True)

    # 1. Nested Mach-O helpers / binaries in Resources or Helpers
    for folder in (app / "Contents" / "Helpers", app / "Contents" / "Resources"):
        if not folder.is_dir():
            continue
        for p in sorted(folder.iterdir()):
            if p.is_file() and not p.is_symlink():
                magic = p.read_bytes()[:4]
                if magic in (b"\xca\xfe\xba\xbe", b"\xcf\xfa\xed\xfe"):
                    if p.name.startswith("codex"):
                        codex_ent = app.parent / ".codex-entitlements.plist"
                        codex_ent.write_bytes(
                            plistlib.dumps(
                                {
                                    "com.apple.security.cs.allow-jit": True,
                                    "com.apple.security.cs.allow-unsigned-executable-memory": True,
                                }
                            )
                        )
                        try:
                            cs(p, runtime=True, ent=codex_ent)
                        finally:
                            codex_ent.unlink(missing_ok=True)
                    else:
                        cs(p, runtime=True)
            elif p.is_dir() and p.suffix == ".bundle":
                cs(p, runtime=False)

    # 2. Non-Sparkle dylibs/frameworks
    fw_dir = app / "Contents" / "Frameworks"
    if fw_dir.is_dir():
        for p in sorted(fw_dir.iterdir()):
            if p.name == "Sparkle.framework":
                continue
            if p.is_file() and not p.is_symlink() and p.suffix == ".dylib":
                cs(p, runtime=True)

    # 3. Sparkle.framework inside-out
    sparkle_fw = fw_dir / "Sparkle.framework"
    if sparkle_fw.is_dir():
        sparkle_framework.sign_sparkle_framework(sparkle_fw, sign_identity=identity)

    # 4. Main app bundle last
    cs(app, runtime=True, ent=entitlements)
    subprocess.run(["/usr/bin/codesign", "--verify", "--deep", "--strict", str(app)], check=True, capture_output=True)


def prepare_staging_app(
    base_app: Path,
    dest_app: Path,
    *,
    version: str,
    build: str,
    feed_url: str,
    pub_key: str,
    identity: str,
    entitlements: Path,
) -> Path:
    if dest_app.exists():
        shutil.rmtree(dest_app)
    dest_app.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["/usr/bin/ditto", str(base_app), str(dest_app)], check=True)

    # Remove stray gh_*.zip if present in base build (clean bundle)
    for z in (dest_app / "Contents" / "Resources").glob("gh_*.zip"):
        z.unlink()

    plist_path = dest_app / "Contents" / "Info.plist"
    info = plistlib.loads(plist_path.read_bytes())
    info["CFBundleShortVersionString"] = version
    info["CFBundleVersion"] = build
    info.pop("VioletRepoPath", None)
    plist_path.write_bytes(plistlib.dumps(info))

    sparkle_framework.configure_info_plist(
        dest_app,
        public_ed_key=pub_key,
        feed_url=feed_url,
        allow_staging=True,
    )
    sign_app_inside_out(dest_app, identity=identity, entitlements=entitlements)

    problems = sparkle_framework.validate_app_bundle(dest_app, allow_staging=True, require_sparkle=True)
    if problems:
        raise RuntimeError(f"Staging app validation failed: {problems}")
    return dest_app


def build_signed_udzo_dmg(app: Path, dmg_path: Path, identity: str) -> Path:
    """Create a standard UDZO DMG containing Violet Agent.app + Applications symlink (no SLA)."""
    with tempfile.TemporaryDirectory() as stage_tmp:
        stage = Path(stage_tmp) / "dmg-root"
        stage.mkdir()
        subprocess.run(["/usr/bin/ditto", str(app), str(stage / "Violet Agent.app")], check=True)
        (stage / "Applications").symlink_to("/Applications")
        if dmg_path.exists():
            dmg_path.unlink()
        subprocess.run(
            [
                "/usr/bin/hdiutil",
                "create",
                "-volname",
                "Violet Agent",
                "-srcfolder",
                str(stage),
                "-ov",
                "-format",
                "UDZO",
                str(dmg_path),
            ],
            check=True,
            capture_output=True,
        )
    extra = ["--timestamp"] if identity != "-" else []
    subprocess.run(
        ["/usr/bin/codesign", "--force", "--sign", identity, *extra, str(dmg_path)],
        check=True,
        capture_output=True,
    )
    return dmg_path


class StagingServer:
    def __init__(self, directory: Path) -> None:
        self.directory = directory
        self.requests: list[tuple[str, int, str]] = []
        self.fail_dmg_status: int | None = None
        self._lock = threading.Lock()
        server_ref = self

        class Handler(http.server.SimpleHTTPRequestHandler):
            def __init__(self, *args, **kwargs):
                super().__init__(*args, directory=str(server_ref.directory), **kwargs)

            def do_GET(self):
                if server_ref.fail_dmg_status is not None and self.path.endswith(".dmg"):
                    status = server_ref.fail_dmg_status
                    ua = self.headers.get("User-Agent", "")
                    self.send_response(status)
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    with server_ref._lock:
                        server_ref.requests.append((self.path, status, ua))
                    return
                super().do_GET()

            def log_request(self, code="-", size="-"):
                with server_ref._lock:
                    try:
                        code_int = int(code)
                    except Exception:
                        code_int = 0
                    ua = self.headers.get("User-Agent", "") if self.headers else ""
                    server_ref.requests.append((self.path, code_int, ua))

            def log_message(self, format, *args):
                pass

        self.httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.port = self.httpd.server_port
        self.base_url = f"http://127.0.0.1:{self.port}"
        self.feed_url = f"{self.base_url}/appcast.xml"
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)
        self.thread.start()

    def clear_requests(self) -> None:
        with self._lock:
            self.requests.clear()

    def snapshot_requests(self) -> list[tuple[str, int, str]]:
        with self._lock:
            return list(self.requests)

    def shutdown(self) -> None:
        self.httpd.shutdown()
        self.httpd.server_close()


def read_events(path: Path) -> list[dict]:
    if not path.is_file():
        return []
    out = []
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line:
            try:
                out.append(json.loads(line))
            except ValueError:
                pass
    return out


def wait_for_event(path: Path, predicate, timeout: float = 20.0) -> list[dict]:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        events = read_events(path)
        if predicate(events):
            return events
        time.sleep(0.2)
    return read_events(path)


def read_default_auto_checks() -> tuple[bool, str | None]:
    p = subprocess.run(
        ["/usr/bin/defaults", "read", BUNDLE_ID, "automaticUpdateChecks"],
        capture_output=True,
        text=True,
    )
    if p.returncode != 0:
        return False, None
    return True, p.stdout.strip()


def write_default_auto_checks(enabled: bool | None) -> None:
    if enabled is None:
        subprocess.run(
            ["/usr/bin/defaults", "delete", BUNDLE_ID, "automaticUpdateChecks"],
            capture_output=True,
        )
    else:
        subprocess.run(
            ["/usr/bin/defaults", "write", BUNDLE_ID, "automaticUpdateChecks", "-bool", "true" if enabled else "false"],
            check=True,
            capture_output=True,
        )


def clear_sparkle_defaults() -> None:
    for key in (
        "SUFeedURL",
        "SUHasLaunchedBefore",
        "SULastCheckTime",
        "SUSkippedVersion",
        "SUEnableAutomaticChecks",
        "SUAutomaticallyUpdate",
        "SUSendProfileInfo",
        "SUUpdateGroupIdentifier",
    ):
        subprocess.run(["/usr/bin/defaults", "delete", BUNDLE_ID, key], capture_output=True)


def kill_matching_processes(path_prefix: str) -> None:
    p = subprocess.run(["/usr/bin/pgrep", "-f", path_prefix], capture_output=True, text=True)
    for line in p.stdout.splitlines():
        try:
            pid = int(line.strip())
            if pid != os.getpid():
                os.kill(pid, signal.SIGTERM)
        except Exception:
            pass
    time.sleep(0.5)
    p = subprocess.run(["/usr/bin/pgrep", "-f", path_prefix], capture_output=True, text=True)
    for line in p.stdout.splitlines():
        try:
            pid = int(line.strip())
            if pid != os.getpid():
                os.kill(pid, signal.SIGKILL)
        except Exception:
            pass


def find_running_pids(path_prefix: str) -> list[int]:
    p = subprocess.run(["/usr/bin/pgrep", "-f", path_prefix], capture_output=True, text=True)
    pids = []
    for line in p.stdout.splitlines():
        try:
            pid = int(line.strip())
            if pid != os.getpid():
                pids.append(pid)
        except Exception:
            pass
    return pids


def launch_app(app: Path, *, event_log: Path, extra_env: dict[str, str] | None = None) -> subprocess.Popen:
    env = os.environ.copy()
    env["VIOLET_UPDATER_EVENT_LOG"] = str(event_log)
    if extra_env:
        env.update(extra_env)
    exe = app / "Contents" / "MacOS" / "Violet Agent"
    return subprocess.Popen([str(exe)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def terminate_proc(proc: subprocess.Popen) -> None:
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)


def main() -> int:
    ap = argparse.ArgumentParser(description="Run end-to-end signed staging updater tests for Violet Agent.")
    ap.add_argument("--app", type=Path, default=DEFAULT_APP)
    ap.add_argument("--sparkle-bin", type=Path, default=DEFAULT_SPARKLE_BIN)
    ap.add_argument("--entitlements", type=Path, default=DEFAULT_ENTITLEMENTS)
    ap.add_argument("--identity", default=DEFAULT_DEV_ID, help="Developer ID SHA-1 (or '-' for ad-hoc)")
    args = ap.parse_args()

    sign_update = args.sparkle_bin / "sign_update"
    if not args.app.is_dir():
        raise SystemExit(f"Base Violet Agent.app not found: {args.app}")
    if not sign_update.is_file():
        raise SystemExit(f"sign_update not found: {sign_update}")

    # Preserve caller's UserDefaults state
    had_default, orig_default = read_default_auto_checks()

    work_dir = Path(tempfile.mkdtemp(prefix="violet-updater-staging-")).resolve()
    feed_dir = work_dir / "feed"
    feed_dir.mkdir()
    server = StagingServer(feed_dir)
    results: dict[str, str] = {}

    try:
        print(f"Staging workdir: {work_dir}")
        print(f"Staging feed:    {server.feed_url}")

        priv_key, pub_key = generate_ephemeral_ed25519(work_dir)
        wrong_priv_key, _ = generate_ephemeral_ed25519(work_dir / "wrong" if (work_dir / "wrong").mkdir() or True else work_dir)

        # Build signed older (1.1 / build 2) and newer (1.2 / build 3) Violet Agent.app bundles
        print("Signing older 1.1 (build 2) and newer 1.2 (build 3) Violet Agent.app with Developer ID...")
        app_old_template = prepare_staging_app(
            args.app,
            work_dir / "template-1.1" / "Violet Agent.app",
            version="1.1",
            build="2",
            feed_url=server.feed_url,
            pub_key=pub_key,
            identity=args.identity,
            entitlements=args.entitlements,
        )
        app_new = prepare_staging_app(
            args.app,
            work_dir / "build-1.2" / "Violet Agent.app",
            version="1.2",
            build="3",
            feed_url=server.feed_url,
            pub_key=pub_key,
            identity=args.identity,
            entitlements=args.entitlements,
        )

        # Create signed UDZO DMG for 1.2 (build 3) and a placeholder DMG for 1.1 (build 2)
        dmg_12 = build_signed_udzo_dmg(app_new, feed_dir / "Violet-Agent-1.2-macos-arm64.dmg", args.identity)
        dmg_11 = build_signed_udzo_dmg(app_old_template, feed_dir / "Violet-Agent-1.1-macos-arm64.dmg", args.identity)
        print(f"Built signed UDZO DMG: {dmg_12.name} ({dmg_12.stat().st_size:,} bytes)")

        def reset_installed_app() -> Path:
            inst = work_dir / "installed" / "Violet Agent.app"
            kill_matching_processes(str(work_dir / "installed"))
            if inst.exists():
                shutil.rmtree(inst)
            inst.parent.mkdir(parents=True, exist_ok=True)
            subprocess.run(["/usr/bin/ditto", str(app_old_template), str(inst)], check=True)
            clear_sparkle_defaults()
            return inst

        def publish_appcast(*, artifact: Path, version: str, build: str, key_file: Path) -> Path:
            out_xml = feed_dir / "appcast.xml"
            generate_appcast.main(
                [
                    "--artifact",
                    str(artifact),
                    "--output",
                    str(out_xml),
                    "--version",
                    version,
                    "--build",
                    build,
                    "--min-macos",
                    "15.0",
                    "--enclosure-url",
                    f"{server.base_url}/{artifact.name}",
                    "--sign-update",
                    str(sign_update),
                    "--ed-key-file",
                    str(key_file),
                    "--allow-staging",
                ]
            )
            return out_xml

        # ------------------------------------------------------------------
        # Scenario 1: Up-to-date (default ON, launch check + periodic check, no popup)
        # ------------------------------------------------------------------
        print("\n=== Scenario 1: Up-to-date (launch + periodic check, no startup pop-up) ===")
        write_default_auto_checks(None)  # Test default-ON behavior when key is unset!
        installed = reset_installed_app()
        publish_appcast(artifact=dmg_11, version="1.1", build="2", key_file=priv_key)
        server.clear_requests()
        ev1 = work_dir / "events-1-uptodate.jsonl"
        proc = launch_app(installed, event_log=ev1, extra_env={"VIOLET_UPDATE_CHECK_INTERVAL_SECONDS": "1.5"})
        try:
            events = wait_for_event(ev1, lambda es: sum(1 for e in es if e.get("event") == "up_to_date") >= 2, timeout=15)
        finally:
            terminate_proc(proc)
        ev_names = [e.get("event") for e in events]
        reqs = server.snapshot_requests()
        appcast_hits = [r for r in reqs if r[0] == "/appcast.xml" and r[1] == 200]
        assert "launched" in ev_names, f"Missing launched event: {events}"
        assert any(e.get("event") == "launched" and e.get("automaticChecksEnabled") is True for e in events), events
        assert ev_names.count("up_to_date") >= 2, f"Expected launch + periodic check up_to_date: {events}"
        assert "update_found" not in ev_names and "ready_to_install" not in ev_names, f"Unexpected update/popup: {events}"
        assert len(appcast_hits) >= 2, f"Expected >=2 appcast fetches (launch + periodic), got {reqs}"
        results["up_to_date"] = f"PASS (default ON; {len(appcast_hits)} appcast checks at launch + periodic; zero pop-up)"
        print(" ", results["up_to_date"])

        # ------------------------------------------------------------------
        # Scenario 2: Checks disabled (persistent toggle OFF -> zero network requests)
        # ------------------------------------------------------------------
        print("\n=== Scenario 2: Checks disabled (persistent toggle OFF) ===")
        write_default_auto_checks(False)
        installed = reset_installed_app()
        publish_appcast(artifact=dmg_12, version="1.2", build="3", key_file=priv_key)
        server.clear_requests()
        ev2 = work_dir / "events-2-disabled.jsonl"
        proc = launch_app(installed, event_log=ev2, extra_env={"VIOLET_UPDATE_CHECK_INTERVAL_SECONDS": "1.0"})
        try:
            events = wait_for_event(ev2, lambda es: any(e.get("event") == "automatic_checks_disabled" for e in es), timeout=10)
            time.sleep(3.0)  # Ensure neither launch nor periodic timer sends any request
            events = read_events(ev2)
        finally:
            terminate_proc(proc)
        reqs = server.snapshot_requests()
        assert any(e.get("event") == "automatic_checks_disabled" for e in events), f"Expected disabled event: {events}"
        assert len(reqs) == 0, f"Expected ZERO network requests when checks disabled, got: {reqs}"
        results["checks_disabled"] = "PASS (0 network requests at launch or over 3s periodic window)"
        print(" ", results["checks_disabled"])

        # ------------------------------------------------------------------
        # Scenario 3a: Bad feed signature (wrong EdDSA key -> feed rejected)
        # ------------------------------------------------------------------
        print("\n=== Scenario 3a: Bad appcast signature (mismatched EdDSA key) ===")
        write_default_auto_checks(True)
        installed = reset_installed_app()
        publish_appcast(artifact=dmg_12, version="1.2", build="3", key_file=wrong_priv_key)
        server.clear_requests()
        ev3a = work_dir / "events-3a-bad-feed-sig.jsonl"
        proc = launch_app(installed, event_log=ev3a)
        try:
            events = wait_for_event(ev3a, lambda es: any(e.get("event") == "cycle_error" for e in es), timeout=15)
        finally:
            terminate_proc(proc)
        ev_names = [e.get("event") for e in events]
        assert "cycle_error" in ev_names, f"Expected feed signature error: {events}"
        assert "update_found" not in ev_names, f"Badly signed feed must never report update_found: {events}"
        results["bad_feed_signature"] = "PASS (mismatched EdDSA feed rejected; update_found never fired)"
        print(" ", results["bad_feed_signature"])

        # ------------------------------------------------------------------
        # Scenario 3b: Bad archive signature (tampered DMG bytes -> rejected before extraction)
        # ------------------------------------------------------------------
        print("\n=== Scenario 3b: Tampered DMG archive signature (rejected before extraction) ===")
        write_default_auto_checks(True)
        installed = reset_installed_app()
        publish_appcast(artifact=dmg_12, version="1.2", build="3", key_file=priv_key)
        # Flip one byte in the served DMG AFTER signing appcast.xml!
        original_dmg_bytes = dmg_12.read_bytes()
        tampered_bytes = bytearray(original_dmg_bytes)
        tampered_bytes[-1024] ^= 0xFF
        dmg_12.write_bytes(bytes(tampered_bytes))
        try:
            server.clear_requests()
            ev3b = work_dir / "events-3b-bad-dmg-sig.jsonl"
            proc = launch_app(
                installed,
                event_log=ev3b,
                extra_env={"VIOLET_UPDATER_AUTO_DRIVER": "click-sidebar-expect-error"},
            )
            try:
                events = wait_for_event(ev3b, lambda es: any(e.get("event") == "updater_error" for e in es), timeout=30)
            finally:
                terminate_proc(proc)
        finally:
            dmg_12.write_bytes(original_dmg_bytes)

        ev_names = [e.get("event") for e in events]
        err_ev = next((e for e in events if e.get("event") == "updater_error"), None)
        assert err_ev is not None, f"Expected updater_error for tampered DMG: {events}"
        assert "extraction_started" not in ev_names and "ready_to_install" not in ev_names, (
            f"Tampered DMG must be rejected BEFORE extraction/install: {events}"
        )
        assert "signature" in str(err_ev.get("message", "")).lower(), f"Expected signature message: {err_ev}"
        assert "before unarchiving failed" in str(err_ev.get("debug", "")).lower() or "eddsa signature does not match" in str(err_ev.get("debug", "")).lower(), (
            f"Expected Sparkle pre-unarchiving EdDSA rejection in debug details: {err_ev}"
        )
        still_info = plistlib.loads((installed / "Contents" / "Info.plist").read_bytes())
        assert still_info["CFBundleVersion"] == "2", f"Old version must remain intact: {still_info['CFBundleVersion']}"
        results["bad_archive_signature"] = f"PASS (tampered DMG rejected pre-unarchiving; retryable error: {err_ev['message']!r}; 1.1/2 intact)"
        print(" ", results["bad_archive_signature"])

        # ------------------------------------------------------------------
        # Scenario 4: Failed download (HTTP 404 -> retryable error state)
        # ------------------------------------------------------------------
        print("\n=== Scenario 4: Failed download (HTTP 404 -> retryable error state) ===")
        write_default_auto_checks(True)
        installed = reset_installed_app()
        publish_appcast(artifact=dmg_12, version="1.2", build="3", key_file=priv_key)
        server.clear_requests()
        server.fail_dmg_status = 404
        try:
            ev4 = work_dir / "events-4-failed-download.jsonl"
            proc = launch_app(
                installed,
                event_log=ev4,
                extra_env={"VIOLET_UPDATER_AUTO_DRIVER": "click-sidebar-expect-error"},
            )
            try:
                events = wait_for_event(ev4, lambda es: any(e.get("event") == "updater_error" for e in es), timeout=20)
            finally:
                terminate_proc(proc)
        finally:
            server.fail_dmg_status = None

        err_ev = next((e for e in events if e.get("event") == "updater_error"), None)
        assert err_ev is not None, f"Expected updater_error on HTTP 404 download: {events}"
        still_info = plistlib.loads((installed / "Contents" / "Info.plist").read_bytes())
        assert still_info["CFBundleVersion"] == "2", f"Old version must remain intact: {still_info['CFBundleVersion']}"
        results["failed_download"] = f"PASS (HTTP 404 surfaced retryable error: {err_ev['message']!r}; 1.1/2 intact)"
        print(" ", results["failed_download"])

        # ------------------------------------------------------------------
        # Scenario 5: Successful install & restart (1.1 build 2 -> signed 1.2 build 3 DMG)
        # ------------------------------------------------------------------
        print("\n=== Scenario 5: Successful signed DMG install & relaunch (1.1/2 -> 1.2/3) ===")
        write_default_auto_checks(True)
        installed = reset_installed_app()
        publish_appcast(artifact=dmg_12, version="1.2", build="3", key_file=priv_key)
        server.clear_requests()
        ev5 = work_dir / "events-5-success.jsonl"
        proc = launch_app(
            installed,
            event_log=ev5,
            extra_env={"VIOLET_UPDATER_AUTO_DRIVER": "click-sidebar-and-install"},
        )
        old_pid = proc.pid
        relaunched_pid: int | None = None
        relaunched_ua_seen = False
        try:
            deadline = time.monotonic() + 60.0
            while time.monotonic() < deadline:
                plist_path = installed / "Contents" / "Info.plist"
                if plist_path.is_file():
                    try:
                        cur = plistlib.loads(plist_path.read_bytes())
                    except Exception:
                        cur = {}
                    if cur.get("CFBundleVersion") == "3" and cur.get("CFBundleShortVersionString") == "1.2":
                        pids = [p for p in find_running_pids(str(installed)) if p != old_pid]
                        if pids:
                            relaunched_pid = pids[0]
                        reqs_now = server.snapshot_requests()
                        if any(r[0] == "/appcast.xml" and r[1] == 200 and ("Violet Agent/1.2" in r[2] or "Violet Agent/3" in r[2]) for r in reqs_now):
                            relaunched_ua_seen = True
                        if relaunched_pid is not None and relaunched_ua_seen:
                            break
                time.sleep(0.3)
            events = read_events(ev5)
        finally:
            terminate_proc(proc)
            kill_matching_processes(str(work_dir / "installed"))

        ev_names = [e.get("event") for e in events]
        final_info = plistlib.loads((installed / "Contents" / "Info.plist").read_bytes())
        assert "update_found" in ev_names, f"Missing update_found: {events}"
        assert "download_started" in ev_names, f"Missing download_started: {events}"
        assert "verifying_and_extracting" in ev_names, f"Missing verifying_and_extracting: {events}"
        assert "ready_to_install" in ev_names, f"Missing ready_to_install: {events}"
        assert "user_confirmed_install_and_relaunch" in ev_names, f"Missing user confirm: {events}"
        assert final_info.get("CFBundleShortVersionString") == "1.2", f"Expected 1.2, got {final_info.get('CFBundleShortVersionString')}"
        assert final_info.get("CFBundleVersion") == "3", f"Expected build 3, got {final_info.get('CFBundleVersion')}"
        assert relaunched_pid is not None, f"Expected relaunched new PID for updated app (old PID={old_pid}); events={events}; reqs={server.snapshot_requests()}"
        assert relaunched_ua_seen, f"Expected relaunched 1.2/3 app to probe feed with User-Agent Violet Agent/1.2; reqs={server.snapshot_requests()}"

        # Verify code signature of replaced app is intact and Developer ID signed
        subprocess.run(["/usr/bin/codesign", "--verify", "--deep", "--strict", str(installed)], check=True, capture_output=True)
        has_pref, pref_val = read_default_auto_checks()
        assert has_pref and pref_val == "1", f"Expected automaticUpdateChecks preserved as 1, got {pref_val!r}"
        results["successful_restart"] = (
            f"PASS (1.1/2 PID {old_pid} -> signed UDZO DMG 1.2/3 verified, installed & relaunched as PID {relaunched_pid} "
            "with User-Agent Violet Agent/1.2; codesign --verify --deep --strict PASS; settings preserved)"
        )
        print(" ", results["successful_restart"])

        print("\n=== ALL STAGING SCENARIOS PASSED ===")
        print(json.dumps(results, indent=2))
        return 0
    finally:
        server.shutdown()
        kill_matching_processes(str(work_dir / "installed"))
        # Restore original automaticUpdateChecks default
        if had_default and orig_default is not None:
            write_default_auto_checks(orig_default in ("1", "true", "YES"))
        else:
            write_default_auto_checks(None)
        shutil.rmtree(work_dir, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
