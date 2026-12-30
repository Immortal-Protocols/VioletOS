"""Offline support installation through injected sealed-package backends."""
import copy
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import types
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import agent_provision as provision
import agent_support as support
from test_agent_support import bundle


class FakeBackend:
    def __init__(self):
        self.installed = {}
        self.calls = []
        self.fail_at = None
        self.bad_post_seal = False

    def digest(self, package):
        return self.installed.get(package)

    def push(self, package, title, path):
        self.calls.append(package)
        identity = support.bundle_identity(path)
        if len(self.calls) == self.fail_at:
            return False
        self.installed[package] = "0" * 64 if self.bad_post_seal else identity["metadata_sha256"]
        return True


def kit(root, *, voice=b"voice", folder="kit"):
    root.mkdir(parents=True, exist_ok=True)
    inputs = {role: bundle(root, role, voice if role == "agent-zoey" else role.encode()) for role in support.REQUIRED}
    path = support.stage(inputs, root / folder)
    return path.parent, support.manifest(path)


class Provision(unittest.TestCase):
    def test_fresh_install_populates_four_and_unchanged_needs_no_payloads(self):
        with tempfile.TemporaryDirectory() as temp:
            local, value = kit(Path(temp))
            backend = FakeBackend()
            self.assertEqual(provision.plan(local, backend, value)["installs"], 4)
            receipt = provision.install(local, backend, expected=value)
            self.assertTrue(receipt["complete"])
            self.assertEqual(receipt["installed"], 4)
            self.assertEqual(len(backend.calls), 4)
            shutil.rmtree(local / "objects")
            receipt = provision.install(local, backend, expected=value)
            self.assertEqual(receipt["installed"], 0)
            self.assertEqual(len(backend.calls), 4)

    def test_changed_version_installs_only_new_package_and_retains_rollback(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            old, baseline = kit(root / "old")
            backend = FakeBackend()
            provision.install(old, backend, expected=baseline)
            previous = dict(backend.installed)
            updated, candidate = kit(root / "new", voice=b"new voice")
            for row in candidate["packages"]:
                if row["name"] != "agent-zoey":
                    (updated / row["file"]).unlink()
            receipt = provision.install(updated, backend, expected=candidate)
            self.assertEqual(receipt["installed"], 1)
            self.assertEqual(len(backend.calls), 5)
            self.assertEqual({p: backend.installed[p] for p in previous}, previous)
            shutil.rmtree(old / "objects")
            self.assertEqual(provision.install(old, backend, expected=baseline)["installed"], 0)

    def test_interrupted_transfer_retries_only_uncommitted_packages(self):
        with tempfile.TemporaryDirectory() as temp:
            local, value = kit(Path(temp))
            backend = FakeBackend()
            backend.installed["oldversion"] = "a" * 64
            backend.fail_at = 2
            report = Path(temp) / "receipt.json"
            with self.assertRaisesRegex(ValueError, "interrupted"):
                provision.install(local, backend, expected=value, report=report)
            partial = json.loads(report.read_text())
            self.assertFalse(partial["complete"])
            self.assertEqual(partial["installed"], 1)
            self.assertEqual(backend.installed["oldversion"], "a" * 64)
            backend.fail_at = None
            receipt = provision.install(local, backend, expected=value, report=report)
            self.assertEqual(receipt["installed"], 3)
            self.assertEqual(len(backend.calls), 5)
            self.assertTrue(json.loads(report.read_text())["complete"])

    def test_missing_or_corrupt_late_object_stops_before_the_first_write(self):
        for missing in (True, False):
            with self.subTest(missing=missing), tempfile.TemporaryDirectory() as temp:
                local, value = kit(Path(temp))
                last = local / value["packages"][-1]["file"]
                if missing:
                    last.unlink()
                else:
                    raw = bytearray(last.read_bytes())
                    raw[-1] ^= 1
                    last.write_bytes(raw)
                backend = FakeBackend()
                with self.assertRaises((ValueError, OSError)):
                    provision.install(local, backend, expected=value)
                self.assertEqual(backend.calls, [])

    def test_only_explicit_legacy_compatibility_skips_the_new_version(self):
        with tempfile.TemporaryDirectory() as temp:
            local, value = kit(Path(temp))
            voice = next(row for row in value["packages"] if row["name"] == "agent-zoey")
            voice["compatible_metadata_sha256"] = ["a" * 64]
            (local / "agent-support.json").write_text(json.dumps(value))
            backend = FakeBackend()
            backend.installed = {r["package"]: r["metadata_sha256"] for r in value["packages"] if r != voice}
            backend.installed["agent-zoey"] = "a" * 64
            self.assertEqual(provision.install(local, backend, expected=value)["installed"], 0)
            backend.installed["agent-zoey"] = "b" * 64
            self.assertEqual(provision.install(local, backend, expected=value)["installed"], 1)
            self.assertEqual(backend.installed["agent-zoey"], "b" * 64)

    def test_wrong_signed_manifest_wrong_seal_and_address_collision_fail(self):
        with tempfile.TemporaryDirectory() as temp:
            local, value = kit(Path(temp))
            wrong = copy.deepcopy(value)
            wrong["packages"][0]["title"] += " wrong image"
            backend = FakeBackend()
            with self.assertRaisesRegex(ValueError, "signed OS"):
                provision.install(local, backend, expected=wrong)
            self.assertEqual(backend.calls, [])
            backend.installed[value["packages"][0]["package"]] = "a" * 64
            with self.assertRaisesRegex(ValueError, "collision"):
                provision.install(local, backend, expected=value)
            self.assertEqual(backend.calls, [])
            backend.installed.clear()
            backend.bad_post_seal = True
            with self.assertRaisesRegex(ValueError, "confirm"):
                provision.install(local, backend, expected=value)
            self.assertEqual(len(backend.calls), 1)


class TargetBinding(unittest.TestCase):
    def test_serial_port_health_and_exact_digest_are_bound_before_each_transfer(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            host = root / "host"
            host.write_text("fake host")
            state = {"serial": "ZLTEST", "location": 0x2100000, "health": 1, "access": 1,
                     "reply": "error bundle not installed", "calls": []}
            def run(args, **kwargs):
                state["calls"].append(args)
                if args[0] == "ioreg":
                    out = '+-o VioletOS Fogona\\n "locationID" = ' + str(state["location"]) + '\n "USB Serial Number" = "' + state["serial"] + '"\n'
                elif args[-1] == "log":
                    out = state["boot_log"]
                elif args[-1] == "status":
                    out = f'healthy 0x{state["health"]:x}\nusb_access 0x{state["access"]:x}\n'
                elif "bundle-digest" in args:
                    out = state["reply"]
                elif args[-1].startswith("bundle-push="):
                    out = "Installed bundle /apps/" + args[-1][12:].split(":")[0] + " (131072 bytes)"
                else:
                    raise AssertionError(args)
                return types.SimpleNamespace(stdout=out, returncode=0)
            backend = provision.HostBackend(host, "0x02100000", "ZLTEST", run)
            self.assertIsNone(backend.digest("vvo123456789"))
            state["serial"] = "VIOLETFOGONA"
            state["boot_log"] = "androidboot.serialno=ZLTEST"
            self.assertIsNone(backend.digest("vvo123456789"))
            for log in ("", "androidboot.serialno=OTHER", "androidboot.serialno=ZLTEST androidboot.serialno=OTHER"):
                state["boot_log"] = log
                with self.assertRaises(ValueError):
                    backend.digest("vvo123456789")
            state["serial"] = "ZLTEST"
            state["reply"] = "ok " + "b" * 64
            self.assertEqual(backend.digest("vvo123456789"), "b" * 64)
            for key, value in (("reply", "error not allowed"), ("serial", "OTHER"), ("location", 123), ("access", 0), ("health", 0)):
                old = state[key]
                state[key] = value
                with self.assertRaises(ValueError):
                    backend.digest("vvo123456789")
                state[key] = old
            payload = root / "support.vbdl"
            payload.write_bytes(b"fixture")
            self.assertTrue(backend.push("vvo123456789", "Voice", payload))
            state["serial"] = "OTHER"
            before = sum("bundle-push=" in c[-1] for c in state["calls"])
            with self.assertRaises(ValueError):
                backend.push("vvo123456789", "Voice", payload)
            self.assertEqual(sum("bundle-push=" in c[-1] for c in state["calls"]), before)


if __name__ == "__main__":
    unittest.main()
