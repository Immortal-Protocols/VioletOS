"""Host trials for the companion's account refresh and CLI activation."""
import hashlib
import io
import json
import os
import subprocess
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import companion_accounts as accounts
from publishing_account import publishing_account


class AccountTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_stale_balance_and_account_switch(self):
        def read(out, revision=1, rc=0, err=""):
            return accounts.account("/chariot", self.root, revision=lambda: revision,
                                    run=lambda *a, **k: subprocess.CompletedProcess([], rc, out, err))

        saved = read("email : user@example.test\ncredits : $1.25\ntokens : [secret]\nstatus : active")
        self.assertEqual(saved["credits"], "$1.25")
        self.assertNotIn("secret", (self.root / "account.json").read_text())
        stale = read("", rc=1, err="timeout")
        self.assertEqual((stale["state"], stale["timestamp"]), ("unavailable", saved["timestamp"]))
        self.assertNotIn("identity", read("", 2, rc=1, err="timeout"))
        self.assertEqual(read("email : -\nwallet : 0x123\ncredits : $6.00", 2)["identity"], "0x123")
        self.assertEqual(read("", 2, rc=1, err="HTTP 401"), {"state": "signed-out"})
        self.assertFalse((self.root / "account.json").exists())

    def test_trial_target_requires_current_account_membership(self):
        agent = "12345678-0000-4000-8000-000000000000"
        cli = {"path": "/chariot", "version": accounts.VERSION}
        revision = [1, 2, 3]
        with patch.object(accounts, "ROOT", self.root), patch.object(accounts, "managed", return_value=cli), patch.object(accounts, "credential_revision", return_value=revision), \
             patch.object(accounts, "account", return_value={"state": "ready", "identity": "owner", "revision": revision}), \
             patch.object(accounts.subprocess, "run") as command:
            command.return_value.stdout = f"{agent} test-agent\n"
            result = accounts.main(["trial-target", agent])
            self.assertEqual(result["identity"], "owner")
            self.assertEqual(command.call_args.args[0], ["/chariot", "list"])
            other = "22222222-0000-4000-8000-000000000000"
            command.return_value.stdout += f"{other} other-host\n"
            self.assertEqual(accounts.main(["trial-target", other])["state"], "error")
            self.assertEqual(accounts.target_path(self.root, "owner").read_text(), agent)
            command.return_value.stdout = "a-different-agent"
            self.assertEqual(accounts.main(["trial-target", agent])["state"], "error")

    def test_github_states_and_read_only_command(self):
        def status(rc, out, err):
            def run(args, **kwargs):
                self.assertEqual(args, ["/gh", "api", "--hostname", "github.com", "user", "--jq", ".login"])
                return subprocess.CompletedProcess(args, rc, out, err)
            return publishing_account(run, "/gh")

        with patch("publishing_account.find_gh", return_value=None):
            self.assertEqual(publishing_account()["state"], "missing")
        for login in ("first", "second-user"):
            self.assertEqual(status(0, login, "")["username"], login)
        self.assertEqual(status(1, "", "HTTP 401 bad credentials")["state"], "signed-out")
        failure = status(1, "", "network error with sensitive details")
        self.assertEqual(failure["state"], "unavailable")
        self.assertNotIn("sensitive", str(failure))

    def test_github_helper_emits_one_json_object(self):
        gh = self.root / "gh"
        gh.write_text("#!/bin/sh\nprintf '%s\\n' test-user\n")
        gh.chmod(0o700)
        result = subprocess.run(
            [sys.executable, "-E", "-s", "-B", str(Path(__file__).with_name("publishing_account.py"))],
            env={**os.environ, "VIOLET_GH_BIN": str(gh)},
            capture_output=True, text=True, check=True,
        )
        self.assertEqual(json.loads(result.stdout), {"state": "ready", "username": "test-user"})

    def test_release_activation_and_failed_update(self):
        def archive(version):
            cli = f"#!/bin/sh\necho 'chariot {version}'\n".encode()
            buffer = io.BytesIO()
            with tarfile.open(fileobj=buffer, mode="w:gz") as tar:
                member = tarfile.TarInfo("chariot")
                member.size = len(cli)
                tar.addfile(member, io.BytesIO(cli))
            return buffer.getvalue()

        installed = self.root / "tools"
        older = archive(accounts.VERSION)
        newer = archive("1.0.0")
        digest = lambda b: hashlib.sha256(b).hexdigest()
        name = accounts.filename("1.0.0", "arm64")
        release = {"tag_name": "v1.0.0", "assets": [{"name": name, "digest": "sha256:" + digest(newer)}]}
        (self.root / accounts.filename(accounts.VERSION, "arm64")).write_bytes(older)
        with patch.object(accounts.platform, "machine", return_value="arm64"), patch.dict(accounts.PIN, arm64=digest(older)):
            first = accounts.managed(installed, self.root)
            with patch.object(accounts, "download", side_effect=[json.dumps(release), b"broken"]):
                with self.assertRaises(ValueError):
                    accounts.managed(installed, self.root, update=True)
            self.assertEqual(accounts.managed(installed, self.root), first)
            with patch.object(accounts, "download", side_effect=[json.dumps(release), newer]):
                updated = accounts.managed(installed, self.root, update=True)
            self.assertEqual(updated["version"], "1.0.0")
            self.assertEqual(accounts.managed(installed, self.root), updated)
            self.assertEqual(accounts.version_of(first["path"]), accounts.VERSION)


if __name__ == "__main__":
    unittest.main()
