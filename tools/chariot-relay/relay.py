#!/usr/bin/env python3
"""The Violet Agent relay (docs/agent-protocol.md): pairs a phone and a Mac
in a room and forwards their WebSocket messages. Standard library only, so it
runs as a Chariot agent app (see deploy.sh) or locally:

    python3 tools/chariot-relay/relay.py --port 8787

It never sees keys or plaintext; the two ends encrypt end to end.

Two kinds of room (docs/agent-protocol.md#relay):
- /v1/...: a fixed room anyone who knows its name may join. Pairing uses these,
  and so do phones and Macs from before signed rooms.
- /v2/...: a signed room. Its name is a hash of an Ed25519 public key, and a
  connection joins only after signing this relay's challenge with that key, so
  only the phone and Mac that share the room key can take a place in it. The
  name changes every day, so it cannot be used to follow a phone.

With --stun PORT it also answers STUN binding requests (RFC 5389) on UDP, the
rendezvous the two ends use to learn their public addresses before they punch
a direct path. A Chariot carries HTTPS only, so there the ends use public STUN
servers instead; a relay on a host with UDP can be its own.
"""
import argparse
import base64
import hashlib
import hmac
import json
import os
import re
import socket
import struct
import threading
import time

GUID = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
ROOM = re.compile(r"^/v([12])/pipe/([0-9a-f]{32})\?role=(phone|mac)$")
POLL = re.compile(r"^/v([12])/(send|recv|join)/([0-9a-f]{32})\?role=(phone|mac)&id=([0-9a-f]{8,32})$")
AUTH_WAIT = 10  # a signed room's challenge must be answered within this
NONCE_TTL = 60  # an unused challenge for a polling client lasts this long
POLL_ONLY = False  # --poll-only: refuse WebSockets, as a Chariot's proxy does (tests)
WAIT = 8  # a Chariot's proxy ends requests after about 12 s
IDLE = 60
MAX_MESSAGE = 1 << 20

rooms = {}  # room -> {"phone": Conn, "mac": Conn}; a signed room's name starts with "2"
lock = threading.Lock()
stats = {"connections": 0, "forwarded": 0, "bytes": 0, "legacy": 0, "signed": 0, "refused": 0}
nonces = {}  # a polling client's challenge -> when it was issued
signed_ids = {}  # (room, role, id) of a polling client that answered its challenge -> last seen

# ---- Ed25519 (RFC 8032), standard library only: verifying a join costs a few ms.

_P = 2**255 - 19
_L = 2**252 + 27742317777372353535851937790883648493
_D = -121665 * pow(121666, _P - 2, _P) % _P
_I = pow(2, (_P - 1) // 4, _P)


def _add(a, b):
    x1, y1, z1, t1 = a
    x2, y2, z2, t2 = b
    A, B = (y1 - x1) * (y2 - x2) % _P, (y1 + x1) * (y2 + x2) % _P
    C, D = 2 * t1 * t2 * _D % _P, 2 * z1 * z2 % _P
    E, F, G, H = B - A, D - C, D + C, B + A
    return (E * F % _P, G * H % _P, F * G % _P, E * H % _P)


def _mul(s, p):
    q = (0, 1, 1, 0)
    while s:
        if s & 1:
            q = _add(q, p)
        p, s = _add(p, p), s >> 1
    return q


def _x(y, sign):
    xx = (y * y - 1) * pow(_D * y * y + 1, _P - 2, _P) % _P
    x = pow(xx, (_P + 3) // 8, _P)
    if (x * x - xx) % _P:
        x = x * _I % _P
    if (x * x - xx) % _P:
        return None
    if x & 1 != sign:
        x = _P - x
    return None if x == 0 and sign else x


_GY = 4 * pow(5, _P - 2, _P) % _P
_G = (_x(_GY, 0), _GY, 1, _x(_GY, 0) * _GY % _P)


def _enc(p):
    zi = pow(p[2], _P - 2, _P)
    x, y = p[0] * zi % _P, p[1] * zi % _P
    return (y | (x & 1) << 255).to_bytes(32, "little")


def _dec(b):
    y = int.from_bytes(b, "little")
    sign, y = y >> 255, y & ((1 << 255) - 1)
    x = None if y >= _P else _x(y, sign)
    return None if x is None else (x, y, 1, x * y % _P)


def _same(a, b):
    return (a[0] * b[2] - b[0] * a[2]) % _P == 0 and (a[1] * b[2] - b[1] * a[2]) % _P == 0


def _h(*parts):
    return int.from_bytes(hashlib.sha512(b"".join(parts)).digest(), "little")


def _expand(seed):
    h = hashlib.sha512(seed).digest()
    a = int.from_bytes(h[:32], "little")
    return (a & ((1 << 254) - 8)) | (1 << 254), h[32:]


def ed25519_public(seed):
    return _enc(_mul(_expand(seed)[0], _G))


def ed25519_sign(seed, message):
    a, prefix = _expand(seed)
    pub = _enc(_mul(a, _G))
    r = _h(prefix, message) % _L
    big_r = _enc(_mul(r, _G))
    s = (r + _h(big_r, pub, message) * a) % _L
    return big_r + s.to_bytes(32, "little")


def ed25519_verify(pub, message, sig):
    if len(pub) != 32 or len(sig) != 64:
        return False
    a, r = _dec(pub), _dec(sig[:32])
    s = int.from_bytes(sig[32:], "little")
    if a is None or r is None or s >= _L:
        return False
    k = _h(sig[:32], pub, message) % _L
    return _same(_mul(s, _G), _add(r, _mul(k, a)))


# ---- Signed rooms (docs/agent-protocol.md#signed-rooms)

DAY = 86400


def room_seed(key, epoch):
    """The day's signing seed of a pair's 32-byte room key (what the clients derive)."""
    return hmac.new(key, b"chariot relay seed v2" + epoch.to_bytes(8, "big"), hashlib.sha256).digest()


def room_of(pub):
    """The name of the room a public key opens."""
    return hashlib.sha256(b"chariot room v2" + pub).digest()[:16].hex()


def join_message(nonce, room, role):
    return b"chariot join v2" + nonce + bytes.fromhex(room) + role[:1].encode()


def proof_ok(room, role, nonce, answer):
    """Whether `answer` ({"key", "sig"} in hex) signs this challenge for this room with the key it is named after."""
    try:
        pub, sig = bytes.fromhex(answer["key"]), bytes.fromhex(answer["sig"])
    except (KeyError, TypeError, ValueError, AttributeError):
        return False
    return len(pub) == 32 and room_of(pub) == room and ed25519_verify(pub, join_message(nonce, room, role), sig)


def new_nonce():
    nonce = os.urandom(32)
    with lock:
        now = time.monotonic()
        for n, at in list(nonces.items()):
            if now - at > NONCE_TTL:
                del nonces[n]
        if len(nonces) < 100000:
            nonces[nonce] = now
    return nonce


def take_nonce(nonce):
    """True once for a challenge this relay issued within NONCE_TTL: a replayed answer is refused."""
    with lock:
        at = nonces.pop(nonce, None)
    return at is not None and time.monotonic() - at <= NONCE_TTL


def log(*a):
    print(time.strftime("%H:%M:%S"), *a, flush=True)


class Conn:
    def __init__(self, sock, room, role):
        self.sock, self.room, self.role = sock, room, role
        self.send_lock = threading.Lock()
        self.closed = False

    def send(self, opcode, payload):
        n = len(payload)
        if n < 126:
            head = struct.pack("!BB", 0x80 | opcode, n)
        elif n < 65536:
            head = struct.pack("!BBH", 0x80 | opcode, 126, n)
        else:
            head = struct.pack("!BBQ", 0x80 | opcode, 127, n)
        with self.send_lock:
            if self.closed:
                return
            try:
                self.sock.sendall(head + payload)
            except OSError:
                self.close()

    def close(self):
        if not self.closed:
            self.closed = True
            try:
                self.sock.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            self.sock.close()


class PollConn:
    """A connection over plain HTTP, for proxies that refuse WebSockets (a
    Chariot's): POST /v1/send/ROOM?role=R&id=ID carries messages up, and a
    GET /v1/recv/... held for up to 8 s brings them down. Each message is a
    kind byte (1 text, 2 binary), a 4-byte big-endian length and the bytes.
    A new ID for a role is a new connection; one that stops polling for 45 s
    is gone."""

    def __init__(self, room, role, cid):
        self.room, self.role, self.id = room, role, cid
        self.queue = []
        self.cond = threading.Condition()
        self.closed = False
        self.seen = time.monotonic()
        self.waiting = 0

    def send(self, opcode, payload):
        with self.cond:
            if not self.closed:
                self.queue.append((opcode, payload))
                self.cond.notify_all()

    def close(self):
        with self.cond:
            self.closed = True
            self.cond.notify_all()

    def take(self):
        with self.cond:
            self.waiting += 1
            deadline = time.monotonic() + WAIT
            while not self.queue and not self.closed and time.monotonic() < deadline:
                self.cond.wait(deadline - time.monotonic())
            self.waiting -= 1
            self.seen = time.monotonic()
            out, size = [], 0
            while self.queue and size < MAX_MESSAGE:
                op, data = self.queue.pop(0)
                out.append(struct.pack("!BI", op, len(data)) + data)
                size += len(data)
            return b"".join(out), self.closed


def join(conn):
    """Put a connection in its room; tell both ends if the other is there."""
    with lock:
        slot = rooms.setdefault(conn.room, {})
        old = slot.get(conn.role)
        slot[conn.role] = conn
        other = slot.get("mac" if conn.role == "phone" else "phone")
        stats["connections"] += 1
        stats["signed" if conn.room.startswith("2") else "legacy"] += 1
    if old:
        old.close()
    if other and not other.closed:
        for c in (conn, other):
            c.send(1, b'{"peer":"up"}')
    return old


def leave(conn):
    with lock:
        slot = rooms.get(conn.room, {})
        peer = None
        if slot.get(conn.role) is conn:
            del slot[conn.role]
            peer = slot.get("mac" if conn.role == "phone" else "phone")
        if not slot:
            rooms.pop(conn.room, None)
    log(f"{conn.room[:8]} {conn.role} gone")
    if peer and not peer.closed:
        peer.send(1, b'{"peer":"down"}')


def forward(conn, data):
    peer = peer_of(conn)
    if peer and not peer.closed:
        peer.send(2, data)
        stats["forwarded"] += 1
        stats["bytes"] += len(data)


def reaper():
    while True:
        time.sleep(5)
        with lock:
            stale = [c for slot in rooms.values() for c in slot.values()
                     if isinstance(c, PollConn) and not c.waiting and time.monotonic() - c.seen > 45]
            for k, seen in list(signed_ids.items()):
                if time.monotonic() - seen > 120:
                    del signed_ids[k]
        for c in stale:
            c.close()
            leave(c)


VERBOSE = False


def answer(sock, status, body=b"", kind=b"application/octet-stream"):
    sock.sendall(b"HTTP/1.1 %s\r\nContent-Type: %s\r\nCache-Control: no-store\r\nContent-Length: %d\r\nConnection: close\r\n\r\n"
                 % (status.encode(), kind, len(body)) + body)


def poll(sock, version, kind, name, role, cid, body):
    if VERBOSE:
        log(f"{name[:8]} v{version} {role} {cid} {kind} {len(body)} B")
    room = name
    if version == "2":
        # A signed room: the connection (its id) answers a challenge once, then polls as in v1.
        room = "2" + name
        if kind == "join":
            try:
                reply = json.loads(body)
                nonce = bytes.fromhex(reply["nonce"])
            except (ValueError, KeyError, TypeError):
                reply, nonce = None, b""
            if reply is not None and take_nonce(nonce) and proof_ok(name, role, nonce, reply):
                with lock:
                    signed_ids[(name, role, cid)] = time.monotonic()
                return answer(sock, "200 OK")
            stats["refused"] += 1
            log(f"{name[:8]} {role} refused: no valid answer to the challenge")
            return answer(sock, "401 Unauthorized")
        with lock:
            known = (name, role, cid) in signed_ids
            if known:
                signed_ids[(name, role, cid)] = time.monotonic()
        if not known:
            return answer(sock, "401 Unauthorized")
    elif kind == "join":
        return answer(sock, "404 Not Found")
    with lock:
        conn = rooms.get(room, {}).get(role)
    if not isinstance(conn, PollConn) or conn.id != cid or conn.closed:
        conn = PollConn(room, role, cid)
        replaced = join(conn)
        log(f"{room[:8]} {role} polling" + (" (replacing)" if replaced else ""))
    conn.seen = time.monotonic()
    if kind == "send":
        at = 0
        while at + 5 <= len(body):
            op, n = struct.unpack_from("!BI", body, at)
            if op == 2:
                forward(conn, body[at + 5:at + 5 + n])
            at += 5 + n
        out = b""
    else:
        out, closed = conn.take()
        if closed and not out:
            sock.sendall(b"HTTP/1.1 410 Gone\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            return
    sock.sendall(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nCache-Control: no-store\r\nContent-Length: %d\r\nConnection: close\r\n\r\n" % len(out) + out)


def read_exact(sock, n):
    buf = b""
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            raise EOFError
        buf += chunk
    return buf


def frames(sock):
    """Yield (opcode, payload) for each complete message."""
    message, kind = b"", None
    while True:
        b0, b1 = read_exact(sock, 2)
        fin, opcode, masked, n = b0 & 0x80, b0 & 0x0F, b1 & 0x80, b1 & 0x7F
        if n == 126:
            n = struct.unpack("!H", read_exact(sock, 2))[0]
        elif n == 127:
            n = struct.unpack("!Q", read_exact(sock, 8))[0]
        if n > MAX_MESSAGE:
            raise EOFError
        mask = read_exact(sock, 4) if masked else None
        data = read_exact(sock, n)
        if mask:
            data = bytes(b ^ mask[i & 3] for i, b in enumerate(data))
        if opcode >= 8:
            yield opcode, data
            continue
        if opcode:
            kind = opcode
        message += data
        if len(message) > MAX_MESSAGE:
            raise EOFError
        if fin:
            yield kind, message
            message, kind = b"", None


def peer_of(conn):
    with lock:
        other = "mac" if conn.role == "phone" else "phone"
        return rooms.get(conn.room, {}).get(other)


def serve(sock, addr):
    sock.settimeout(IDLE)
    try:
        head = b""
        while b"\r\n\r\n" not in head:
            chunk = sock.recv(4096)
            if not chunk or len(head) > 16384:
                return sock.close()
            head += chunk
        lines = head.split(b"\r\n\r\n")[0].decode("latin-1").split("\r\n")
        method, path = lines[0].split(" ")[:2]
        headers = {k.strip().lower(): v.strip() for k, v in (l.split(":", 1) for l in lines[1:] if ":" in l)}
        if path == "/health" or path == "/":
            body = json.dumps({"ok": True, "rooms": len(rooms), **stats}).encode()
            sock.sendall(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: %d\r\nConnection: close\r\n\r\n%s" % (len(body), body))
            return sock.close()
        p = POLL.match(path)
        if p:
            body = head.split(b"\r\n\r\n", 1)[1]
            want = int(headers.get("content-length", "0") or 0)
            if want > MAX_MESSAGE * 2:
                return sock.close()
            while len(body) < want:
                chunk = sock.recv(65536)
                if not chunk:
                    return sock.close()
                body += chunk
            sock.settimeout(WAIT + 10)
            poll(sock, *p.groups(), body)
            return sock.close()
        if path == "/v2/challenge":
            answer(sock, "200 OK", new_nonce().hex().encode(), b"text/plain")
            return sock.close()
        m = ROOM.match(path)
        key = headers.get("sec-websocket-key")
        if m and POLL_ONLY:
            # As a Chariot's proxy answers an upgrade: the clients poll instead.
            sock.sendall(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            return sock.close()
        if method != "GET" or not m or not key or "websocket" not in headers.get("upgrade", "").lower():
            sock.sendall(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            return sock.close()
        accept = base64.b64encode(hashlib.sha1(key.encode() + GUID).digest())
        sock.sendall(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: " + accept + b"\r\n\r\n")
    except (OSError, ValueError, EOFError):
        return sock.close()
    version, room, role = m.groups()
    if version == "2":
        room = signed_join(sock, room, role)
        if room is None:
            return sock.close()
    conn = Conn(sock, room, role)
    old = join(conn)
    log(f"{room[:8]} {role} connected from {addr[0]}" + (" (replacing)" if old else ""))
    try:
        for opcode, data in frames(sock):
            if opcode == 8:
                break
            if opcode == 9:
                conn.send(10, data)
                continue
            if opcode == 2:
                forward(conn, data)
    except (OSError, EOFError, ValueError):
        pass
    conn.close()
    leave(conn)


def signed_join(sock, name, role):
    """Challenge a WebSocket for a signed room: the name to put it in, or None (it was refused)."""
    nonce = os.urandom(32)
    probe = Conn(sock, name, role)
    probe.send(1, json.dumps({"challenge": nonce.hex()}).encode())
    sock.settimeout(AUTH_WAIT)
    try:
        for opcode, data in frames(sock):
            if opcode == 9:
                probe.send(10, data)
                continue
            if opcode != 1:
                break
            try:
                reply = json.loads(data)
            except ValueError:
                break
            if proof_ok(name, role, nonce, reply):
                sock.settimeout(IDLE)
                probe.send(1, b'{"auth":"ok"}')
                return "2" + name
            break
    except (OSError, EOFError, ValueError):
        pass
    stats["refused"] += 1
    log(f"{name[:8]} {role} refused: no valid answer to the challenge")
    probe.send(8, struct.pack("!H", 1008))
    return None


def stun_server(host, port):
    """Answer STUN binding requests with the sender's address (XOR-MAPPED-ADDRESS)."""
    u = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    u.bind((host, port))
    log(f"STUN on udp {host}:{port}")
    while True:
        data, (ip, p) = u.recvfrom(2048)
        if len(data) < 20 or data[0:2] != b"\x00\x01" or data[4:8] != b"\x21\x12\xa4\x42":
            continue
        xip = struct.unpack(">I", socket.inet_aton(ip))[0] ^ 0x2112A442
        attr = struct.pack(">HHBBHI", 0x0020, 8, 0, 1, p ^ 0x2112, xip)
        u.sendto(struct.pack(">HH", 0x0101, len(attr)) + data[4:20] + attr, (ip, p))
        stats["stun"] = stats.get("stun", 0) + 1


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--host", default=os.environ.get("HOST", "0.0.0.0"))
    ap.add_argument("--port", type=int, default=int(os.environ.get("PORT", "8787")))
    ap.add_argument("--poll-only", action="store_true", help="refuse WebSockets, like a Chariot's proxy")
    ap.add_argument("--verbose", action="store_true", help="log every poll request")
    ap.add_argument("--stun", type=int, default=0, metavar="PORT", help="also answer STUN on this UDP port")
    args = ap.parse_args()
    global POLL_ONLY, VERBOSE
    POLL_ONLY, VERBOSE = args.poll_only, args.verbose
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind((args.host, args.port))
    s.listen(64)
    log(f"Violet Agent relay on {args.host}:{s.getsockname()[1]}")
    threading.Thread(target=reaper, daemon=True).start()
    if args.stun:
        threading.Thread(target=stun_server, args=(args.host, args.stun), daemon=True).start()
    while True:
        c, addr = s.accept()
        c.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        threading.Thread(target=serve, args=(c, addr), daemon=True).start()


if __name__ == "__main__":
    main()
