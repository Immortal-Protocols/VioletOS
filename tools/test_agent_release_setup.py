"""Standard setup provisions support after its signed RAM trial, offline."""
import json
from pathlib import Path
import unittest
from unittest.mock import patch

import agent_provision
import agent_release
import fogona_factory as factory
import test_fogona_factory as factory_fixtures
import test_fogona_setup as legacy
from test_agent_provision import FakeBackend, kit
from test_agent_release import cpio


class StandardSetup(legacy.Fixture):
    def setUp(self):
        super().setUp()
        self.support, self.manifest = kit(self.base / "support-assets")
        self.release, self.image, _ = factory_fixtures.FactoryHandoff().bundle_fixture(self.base, mark=cpio(self.manifest))
        self.backend = FakeBackend()
        for obj, name, value in (
            (self.api, "publisher_tools", lambda root: (Path("adapter"), Path("host"))),
            (agent_provision, "HostBackend", lambda host, location, serial: self.selected_backend(host, location, serial)),
        ):
            patched = patch.object(obj, name, value)
            patched.start()
            self.addCleanup(patched.stop)
        self.bound = []

    def selected_backend(self, host, location, serial):
        self.bound.append((host, location, serial))
        return self.backend

    def to_trial(self):
        legacy.Setup.to_trial(self)
        self.assertEqual(json.loads((self.out / "setup.json").read_text())["next"], "provision")

    def provision(self, *extra, ok=True):
        return self.cli("--step", "provision", "--apply", "--boot-passed", "--support-location", "0x02100000",
                        "--support-kit", str(self.support), *extra, ok=ok)

    def test_standard_setup_requires_provisioning_before_permanent_install(self):
        self.to_trial()
        self.assertIn("Expected provision", self.cli("--step", "install-a", "--apply", "--boot-passed", ok=False))
        self.assertIn("support-location", self.cli("--step", "provision", "--apply", "--boot-passed", ok=False))
        self.assertEqual(self.bound, [])
        self.provision()
        state = json.loads((self.out / "setup.json").read_text())
        self.assertTrue(state["support_provisioned"])
        self.assertEqual(state["next"], "install-a")
        self.assertEqual(len(self.backend.calls), 4)
        self.assertEqual(self.bound, [(Path("host"), "0x02100000", "fixture")])
        self.cli("--step", "install-a", "--apply", "--boot-passed")
        self.assertIn("boot_a", self.events)

    def test_missing_payload_stays_at_provision_with_no_installer_write(self):
        self.to_trial()
        (self.support / self.manifest["packages"][-1]["file"]).unlink()
        self.provision(ok=False)
        self.assertEqual(self.backend.calls, [])
        state = json.loads((self.out / "setup.json").read_text())
        self.assertEqual(state["next"], "provision")
        self.assertFalse(state.get("support_provisioned", False))

    def test_interrupted_provision_retry_keeps_committed_packages(self):
        self.to_trial()
        self.backend.fail_at = 2
        self.provision(ok=False)
        self.assertEqual(len(self.backend.installed), 1)
        self.assertEqual(json.loads((self.out / "setup.json").read_text())["next"], "provision")
        self.backend.fail_at = None
        self.provision()
        self.assertEqual(len(self.backend.calls), 5)
        self.assertEqual(json.loads((self.out / "setup.json").read_text())["next"], "install-a")

    def test_full_vkit_uses_its_own_payload_without_a_sidecar_argument(self):
        self.release = agent_release.create(self.release, self.support, self.base / "full.vkit")
        self.to_trial()
        self.cli("--step", "provision", "--apply", "--boot-passed", "--support-location", "0x02100000")
        self.assertEqual(len(self.backend.calls), 4)
        self.assertEqual(json.loads((self.out / "setup.json").read_text())["next"], "install-a")


if __name__ == "__main__":
    unittest.main()
