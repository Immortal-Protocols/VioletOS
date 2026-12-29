"""Shared builder routing; no signer, app execution, device or deployment."""
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import agent_build


class NativeDispatchTests(unittest.TestCase):
    def test_native_modes_share_backends_and_preserve_arguments(self):
        for prefix in ([], ['build']):
            for mode, directory in (('--vulkan-app', 'app-client'),
                                    ('--vulkan-preset', 'agent-preset')):
                arguments = ['source with spaces', '--output', '/tmp/output with spaces']
                with patch.object(agent_build.subprocess, 'call', return_value=7) as call:
                    self.assertEqual(agent_build.main(prefix + [mode] + arguments), 7)
                call.assert_called_once_with([
                    sys.executable, str(agent_build.ROOT / 'tools/vulkan' / directory / 'build.py'),
                    *arguments])

    def test_missing_backend_reports_installation_limit(self):
        with tempfile.TemporaryDirectory() as temporary:
            with patch.object(agent_build, 'ROOT', Path(temporary)):
                with self.assertRaisesRegex(SystemExit, 'unavailable in this builder installation'):
                    agent_build.main(['build', '--vulkan-app', 'source'])

    def test_normal_build_still_uses_workspace(self):
        with patch.object(agent_build, 'build', return_value=0) as build:
            self.assertEqual(agent_build.main(['build', 'game', '/tmp/workspace']), 0)
        build.assert_called_once_with(Path('/tmp/workspace').resolve(), 'game')

    def test_actual_workspace_launcher_rejects_missing_app_without_signing(self):
        with tempfile.TemporaryDirectory() as temporary:
            result = subprocess.run(['sh', str(agent_build.TEMPLATE / 'build'),
                                     '--vulkan-app', str(Path(temporary) / 'missing'),
                                     '--output', str(Path(temporary) / 'output')],
                                    capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('App source must be a local directory', result.stderr)


if __name__ == '__main__':
    unittest.main()
