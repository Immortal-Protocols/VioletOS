#!/usr/bin/env python3
import importlib.util
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
import unittest
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'pylib'))
spec = importlib.util.spec_from_file_location('scorehub_client', ROOT / 'python/scorehub/main.py')
client = importlib.util.module_from_spec(spec)
spec.loader.exec_module(client)


class ServerTests(unittest.TestCase):
    def test_score_validation_concurrency_and_restart(self):
        # Exercise the real HTTP handler with in-memory streams: the sandbox
        # prohibits binding even a loopback listener.
        import io
        from email.message import Message
        server_spec = importlib.util.spec_from_file_location('scorehub_server', ROOT / 'servers/scorehub/server.py')
        server = importlib.util.module_from_spec(server_spec)
        server_spec.loader.exec_module(server)
        with tempfile.TemporaryDirectory() as data:
            server.DATA = Path(data)
            server.STORE = server.DATA / 'score.json'

            def request(method, path, body=b''):
                handler = server.Handler.__new__(server.Handler)
                handler.path = path
                handler.headers = Message()
                handler.headers['Content-Length'] = str(len(body))
                handler.rfile = io.BytesIO(body)
                handler.wfile = io.BytesIO()
                handler.request_version = 'HTTP/1.1'
                handler.command = method
                handler.requestline = method + ' ' + path + ' HTTP/1.1'
                getattr(handler, 'do_' + method)()
                header, payload = handler.wfile.getvalue().split(b'\r\n\r\n', 1)
                return int(header.split()[1]), payload

            self.assertEqual(request('GET', '/health')[0], 200)
            self.assertEqual(json.loads(request('GET', '/score')[1]), {'score': 0})
            for body in (b'{}', b'{', b'{"delta":true}', b'{"delta":0}', b'{"delta":-1}', b'{"delta":1.0}', b'{"delta":"1"}', b'[]'):
                self.assertEqual(request('POST', '/score', body)[0], 400)
            with ThreadPoolExecutor(max_workers=8) as pool:
                results = list(pool.map(lambda _: request('POST', '/score', b'{"delta":1}'), range(20)))
            self.assertTrue(all(status == 200 for status, _ in results))
            self.assertEqual(sorted(json.loads(body)['score'] for _, body in results), list(range(1, 21)))
            env = dict(os.environ, DATA_DIR=data)
            code = "import importlib.util; s=importlib.util.spec_from_file_location('server', %r); m=importlib.util.module_from_spec(s); s.loader.exec_module(m); print(m.load())" % str(ROOT / 'servers/scorehub/server.py')
            self.assertEqual(subprocess.check_output([sys.executable, '-c', code], env=env).strip(), b'20')
            self.assertEqual(request('GET', '/missing')[0], 404)


class ClientTests(unittest.TestCase):
    def test_requests_and_failure_states(self):
        with patch.object(client.violet, 'https_request', return_value=(200, b'{"score":7}')) as req:
            self.assertEqual(client.request_score(), 7)
            self.assertEqual(client.request_score(1), 7)
            self.assertEqual(req.call_args.args[0], 'POST')
            self.assertEqual(json.loads(req.call_args.args[2]), {'delta': 1})
        for failure in (PermissionError('denied'), OSError('offline')):
            with patch.object(client.violet, 'https_request', side_effect=failure):
                with self.assertRaises(type(failure)):
                    client.request_score()
        with patch.object(client.violet, 'https_request', return_value=(200, b'{"score":true}')):
            with self.assertRaises(ValueError):
                client.request_score()

    def test_mock_install_artifact(self):
        artifact = ROOT / 'target/python/scorehub'
        self.assertTrue(artifact.is_file())
        self.assertIn('https://scorehub.invalid', artifact.read_text())
        self.assertNotIn('@VIOLET_APP_BASE_URL@', artifact.read_text())


if __name__ == '__main__':
    unittest.main()
