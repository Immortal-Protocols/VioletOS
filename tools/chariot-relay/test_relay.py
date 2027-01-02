#!/usr/bin/env python3
"""relay.py's signed rooms (docs/agent-protocol.md#signed-rooms): the Ed25519
code against RFC 8032, the room names every client derives (the same vectors
as secure.rs on the phone and SignedRooms.swift on the Mac), and a live relay:
a signed room admits only the key it is named after, a challenge answers once,
and fixed (v1) rooms work as before."""
import base64
import hashlib
import importlib.util
import json
import os
import socket
import struct
import threading
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("chariot_relay", HERE / "relay.py")
relay = importlib.util.module_from_spec(spec)
spec.loader.exec_module(relay)

# The shared vectors: room key 00 01 .. 1f on two consecutive days.
KEY = bytes(range(32))
VECTORS = [
    (20454, "4d058df8016a8d7699a87369d0199edfb303649553d54722b131cc0a509fa378",
     "912e70b8ceb24cd62e2bc121a81ab40bd09bf66f45395c31775e4ac8fd046385", "c4931f1f8f9163ca3c1e314acc015166"),
    (20455, "21bea4dedacbc4955bc017348f6226de9dbafce4f21554d65bc18fa144ee8168",
     "6935922ae427c5ced1a8582f58cbf82eb5cad6365ef6b6f0ac1e9fa697b7195e", "3d5b335f27038f1136b747146de1b2b3"),
]


class Ed25519(unittest.TestCase):
    def test_rfc8032_vector(self):
        seed = bytes.fromhex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
        pub = relay.ed25519_public(seed)
        self.assertEqual(pub.hex(), "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a")
        sig = relay.ed25519_sign(seed, b"")
        self.assertEqual(sig.hex(), "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b")
        self.assertTrue(relay.ed25519_verify(pub, b"", sig))
        self.assertFalse(relay.ed25519_verify(pub, b"x", sig))
        bad = bytearray(sig)
        bad[5] ^= 1
        self.assertFalse(relay.ed25519_verify(pub, b"", bytes(bad)))
        # s at or above the group order is refused (no malleable second form).
        high = sig[:32] + (int.from_bytes(sig[32:], "little") + relay._L).to_bytes(32, "little")
        self.assertFalse(relay.ed25519_verify(pub, b"", high))

    def test_room_vectors(self):
        for epoch, seed, pub, room in VECTORS:
            self.assertEqual(relay.room_seed(KEY, epoch).hex(), seed)
            self.assertEqual(relay.ed25519_public(bytes.fromhex(seed)).hex(), pub)
            self.assertEqual(relay.room_of(bytes.fromhex(pub)), room)
        # A new name every day.
        self.assertNotEqual(VECTORS[0][3], VECTORS[1][3])


def answer_for(seed, nonce, room, role):
    pub = relay.ed25519_public(seed)
    return {"key": pub.hex(), "sig": relay.ed25519_sign(seed, relay.join_message(nonce, room, role)).hex()}


class Proof(unittest.TestCase):
    def test_only_the_named_key_in_its_role(self):
        seed = relay.room_seed(KEY, 20454)
        room, nonce = VECTORS[0][3], os.urandom(32)
        good = answer_for(seed, nonce, room, "phone")
        self.assertTrue(relay.proof_ok(room, "phone", nonce, good))
        self.assertFalse(relay.proof_ok(room, "mac", nonce, good), "signed for the other role")
        self.assertFalse(relay.proof_ok(room, "phone", os.urandom(32), good), "another challenge")
        self.assertFalse(relay.proof_ok(VECTORS[1][3], "phone", nonce, good), "another day's room")
        stranger = answer_for(os.urandom(32), nonce, room, "phone")
        self.assertFalse(relay.proof_ok(room, "phone", nonce, stranger), "a key the room is not named after")
        self.assertFalse(relay.proof_ok(room, "phone", nonce, {"key": "zz", "sig": ""}))
        self.assertFalse(relay.proof_ok(room, "phone", nonce, None))

    def test_a_challenge_answers_once(self):
        n = relay.new_nonce()
        self.assertTrue(relay.take_nonce(n))
        self.assertFalse(relay.take_nonce(n))
        self.assertFalse(relay.take_nonce(os.urandom(32)))


# ---- A live relay and minimal clients

OPEN = []


class WS:
    def __init__(self, port, path):
        self.s = socket.create_connection(("127.0.0.1", port), timeout=5)
        OPEN.append(self.s)
        key = base64.b64encode(os.urandom(16)).decode()
        self.s.sendall(f"GET {path} HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                       f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
        head = b""
        while b"\r\n\r\n" not in head:
            chunk = self.s.recv(1)
            if not chunk:
                break
            head += chunk
        self.status = head.split(b" ")[1].decode() if b" " in head else ""

    def send(self, opcode, data):
        mask = os.urandom(4)
        n = len(data)
        head = struct.pack("!BB", 0x80 | opcode, 0x80 | n) if n < 126 else struct.pack("!BBH", 0x80 | opcode, 0x80 | 126, n)
        self.s.sendall(head + mask + bytes(b ^ mask[i & 3] for i, b in enumerate(data)))

    def recv(self):
        """(opcode, payload), or (None, b"") once the socket is closed."""
        try:
            b0, b1 = self._exact(2)
            n = b1 & 127
            if n == 126:
                n = struct.unpack("!H", self._exact(2))[0]
            elif n == 127:
                n = struct.unpack("!Q", self._exact(8))[0]
            return b0 & 15, self._exact(n)
        except (OSError, EOFError):
            return None, b""

    def _exact(self, n):
        out = b""
        while len(out) < n:
            c = self.s.recv(n - len(out))
            if not c:
                raise EOFError
            out += c
        return out

    def text(self):
        op, data = self.recv()
        while op == 10:
            op, data = self.recv()
        return json.loads(data) if op == 1 else None


def http(port, method, path, body=b""):
    s = socket.create_connection(("127.0.0.1", port), timeout=12)
    s.sendall(f"{method} {path} HTTP/1.1\r\nHost: x\r\nContent-Length: {len(body)}\r\n\r\n".encode() + body)
    data = b""
    while True:
        c = s.recv(65536)
        if not c:
            break
        data += c
    s.close()
    head, _, rest = data.partition(b"\r\n\r\n")
    return int(head.split(b" ")[1]), rest


class Live(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.server = socket.socket()
        cls.server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        cls.server.bind(("127.0.0.1", 0))
        cls.server.listen(16)
        cls.port = cls.server.getsockname()[1]
        threading.Thread(target=cls.accept, daemon=True).start()

    @classmethod
    def accept(cls):
        while True:
            try:
                c, addr = cls.server.accept()
            except OSError:
                return
            threading.Thread(target=relay.serve, args=(c, addr), daemon=True).start()

    @classmethod
    def tearDownClass(cls):
        cls.server.close()

    def tearDown(self):
        while OPEN:
            OPEN.pop().close()

    def signed(self, seed, role, name=None):
        name = name or relay.room_of(relay.ed25519_public(seed))
        ws = WS(self.port, f"/v2/pipe/{name}?role={role}")
        self.assertEqual(ws.status, "101")
        challenge = ws.text()
        nonce = bytes.fromhex(challenge["challenge"])
        ws.send(1, json.dumps(answer_for(seed, nonce, name, role)).encode())
        return ws

    def test_the_pair_meets_and_forwards(self):
        seed = os.urandom(32)
        phone = self.signed(seed, "phone")
        self.assertEqual(phone.text(), {"auth": "ok"})
        mac = self.signed(seed, "mac")
        self.assertEqual(mac.text(), {"auth": "ok"})
        self.assertEqual(phone.text(), {"peer": "up"})
        self.assertEqual(mac.text(), {"peer": "up"})
        phone.send(2, b"sealed")
        self.assertEqual(mac.recv(), (2, b"sealed"))

    def test_a_stranger_cannot_take_a_place(self):
        seed = os.urandom(32)
        name = relay.room_of(relay.ed25519_public(seed))
        phone = self.signed(seed, "phone")
        self.assertEqual(phone.text(), {"auth": "ok"})
        before = relay.stats["refused"]
        # Knowing the room's name (from a log, say) is not enough: the thief's key does not open it.
        thief = self.signed(os.urandom(32), "phone", name=name)
        op, data = thief.recv()
        self.assertEqual(op, 8, "refused with a close frame")
        self.assertEqual(relay.stats["refused"], before + 1)
        # Nor is an answer captured from another connection: each socket has its own challenge.
        replay = WS(self.port, f"/v2/pipe/{name}?role=phone")
        replay.text()
        replay.send(1, json.dumps(answer_for(seed, os.urandom(32), name, "phone")).encode())
        self.assertEqual(replay.recv()[0], 8)
        # Nor the fixed-room path with the same name: that is another room.
        legacy = WS(self.port, f"/v1/pipe/{name}?role=phone")
        self.assertEqual(legacy.status, "101")
        phone.send(2, b"still mine")
        mac = self.signed(seed, "mac")
        self.assertEqual(mac.text(), {"auth": "ok"})
        self.assertEqual(mac.text(), {"peer": "up"})
        phone.send(2, b"hello")
        self.assertEqual(mac.recv(), (2, b"hello"))

    def test_fixed_rooms_work_as_before(self):
        name = os.urandom(16).hex()
        a, b = WS(self.port, f"/v1/pipe/{name}?role=phone"), WS(self.port, f"/v1/pipe/{name}?role=mac")
        self.assertEqual(a.text(), {"peer": "up"})
        b.text()
        b.send(2, b"old")
        self.assertEqual(a.recv(), (2, b"old"))
        status, _ = http(self.port, "POST", f"/v1/join/{name}?role=phone&id=00112233")
        self.assertEqual(status, 404)

    def test_polling_a_signed_room(self):
        seed = os.urandom(32)
        name = relay.room_of(relay.ed25519_public(seed))
        cid = os.urandom(8).hex()
        # Not before answering.
        self.assertEqual(http(self.port, "POST", f"/v2/send/{name}?role=phone&id={cid}")[0], 401)
        status, nonce = http(self.port, "GET", "/v2/challenge")
        self.assertEqual(status, 200)
        proof = dict(answer_for(seed, bytes.fromhex(nonce.decode()), name, "phone"), nonce=nonce.decode())
        self.assertEqual(http(self.port, "POST", f"/v2/join/{name}?role=phone&id={cid}", json.dumps(proof).encode())[0], 200)
        # The same answer again, for another id: the challenge is spent.
        other = os.urandom(8).hex()
        self.assertEqual(http(self.port, "POST", f"/v2/join/{name}?role=phone&id={other}", json.dumps(proof).encode())[0], 401)
        self.assertEqual(http(self.port, "POST", f"/v2/send/{name}?role=phone&id={other}")[0], 401)
        self.assertEqual(http(self.port, "POST", f"/v2/send/{name}?role=phone&id={cid}")[0], 200)
        mac = self.signed(seed, "mac")
        self.assertEqual(mac.text(), {"auth": "ok"})
        self.assertEqual(mac.text(), {"peer": "up"})
        mac.send(2, b"down")
        status, body = http(self.port, "GET", f"/v2/recv/{name}?role=phone&id={cid}")
        self.assertEqual(status, 200)
        self.assertIn(b"down", body)


if __name__ == "__main__":
    unittest.main()
