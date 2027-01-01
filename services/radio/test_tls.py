#!/usr/bin/env python3
"""Radio's TLS client (tls.c) against a TLS server on this Mac's loopback.

tls.c links only what its two cipher suites need (services/radio/mbedtls), so
nothing else shows whether a handshake still completes, or that what it leaves
out is refused. This builds tls.c for the host with Mbed TLS under Radio's
configuration (build/sel4/mbedtls-4.1.2, there after an image build) and a
trust anchor made here in place of ISRG Root X1, then fetches the UUID page
from a local server on Python's ssl (OpenSSL). Local only (`make
test-radio-tls`), not in CI.
"""
import shutil
import socket
import ssl
import subprocess
import sys
import threading
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "services/radio"))
import build_mbedtls  # noqa: E402
MBEDTLS = build_mbedtls.source_dir(ROOT)
OUT = ROOT / "build/tests/radio-tls"
HOST = "www.uuidgenerator.net"
UUID = "3f2b8c1e-9a4d-4c7b-8e21-0d5f6a7b8c9d"

HARNESS = r"""
#include <arpa/inet.h>
#include <netinet/in.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>
static int fd;
int radio_entropy(unsigned char seed[32]) { arc4random_buf(seed, 32); return 1; }
unsigned radio_unix_time(void) { return (unsigned)time(0); }
int tunnel_read(void *c, unsigned char *b, size_t n) { ssize_t r = read(fd, b, n); return r > 0 ? (int)r : -1; }
int tunnel_write(void *c, const unsigned char *b, size_t n) { ssize_t r = write(fd, b, n); return r > 0 ? (int)r : -1; }
int guest_https(unsigned char uuid[36]);
int main(int argc, char **argv) {
  struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(atoi(argv[1]))};
  inet_pton(AF_INET, "127.0.0.1", &a.sin_addr);
  fd = socket(AF_INET, SOCK_STREAM, 0);
  if (connect(fd, (struct sockaddr *)&a, sizeof a)) return 3;
  unsigned char uuid[37] = {0};
  if (!guest_https(uuid)) return 1;
  puts((char *)uuid);
  return 0;
}
"""


def sh(*args, **kw):
    return subprocess.run([str(a) for a in args], check=True, capture_output=True, **kw)


def anchor(cert_pem, directory):
    """A header like isrg_x1.h (the DER of the one root) for a root made here."""
    der = sh("openssl", "x509", "-in", cert_pem, "-outform", "DER").stdout
    (directory / "isrg_x1.h").write_text(
        "#pragma once\nstatic const unsigned char ISRG_X1[] = {" + ",".join(map(str, der)) + "};\n")


def certificates(d):
    """An RSA root; under it an RSA leaf, and a P-384 CA with a P-256 leaf
    signed with SHA-384 (the shape of the real site's chain); and a stranger."""
    ca_ext = d / "ca.ext"
    ca_ext.write_text("basicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign\n")
    leaf_ext = d / "leaf.ext"
    leaf_ext.write_text(f"basicConstraints=CA:FALSE\nsubjectAltName=DNS:{HOST}\n")
    other_ext = d / "other.ext"
    other_ext.write_text("basicConstraints=CA:FALSE\nsubjectAltName=DNS:elsewhere.test\n")

    def key(name, curve=None):
        if curve:
            sh("openssl", "ecparam", "-name", curve, "-genkey", "-noout", "-out", d / f"{name}.key")
        else:
            sh("openssl", "genrsa", "-out", d / f"{name}.key", "2048")

    def signed(name, by, ext, digest="-sha256"):
        sh("openssl", "req", "-new", "-key", d / f"{name}.key", "-subj", f"/CN={name}", "-out", d / f"{name}.csr")
        sh("openssl", "x509", "-req", "-in", d / f"{name}.csr", "-CA", d / f"{by}.pem", "-CAkey", d / f"{by}.key",
           "-CAcreateserial", "-days", "2", digest, "-extfile", ext, "-out", d / f"{name}.pem")

    for root in ("root", "stranger"):
        key(root)
        sh("openssl", "req", "-new", "-x509", "-key", d / f"{root}.key", "-subj", f"/O=Violet test/CN={root}", "-days", "2",
           "-sha256", "-out", d / f"{root}.pem")
    key("between", "secp384r1"); signed("between", "root", ca_ext)
    key("ec", "prime256v1"); signed("ec", "between", leaf_ext, "-sha384")
    key("rsa"); signed("rsa", "root", leaf_ext)
    key("wrongname"); signed("wrongname", "root", other_ext)
    key("sha1"); signed("sha1", "root", leaf_ext, "-sha1")
    key("unknown"); signed("unknown", "stranger", leaf_ext)
    (d / "ec-chain.pem").write_text((d / "ec.pem").read_text() + (d / "between.pem").read_text())


def client(d):
    """tls.c as it is in the tree, beside the test's trust anchor, on Mbed TLS
    built as Radio builds it (its configuration; the host's C library)."""
    shutil.copy(ROOT / "services/radio/tls.c", d / "tls.c")
    (d / "harness.c").write_text(HARNESS)
    objects = d / "mbedtls"
    objects.mkdir(exist_ok=True)
    public = ["-DNDEBUG", *build_mbedtls.include_flags(ROOT, freestanding=False)]
    library = ["cc", "-O1", "-w", *public, *build_mbedtls._private_flags(ROOT)]

    def compile(source):
        target = objects / (str(source.relative_to(MBEDTLS)).replace("/", "_")[:-2] + ".o")
        if not target.exists():
            sh(*library, "-c", source, "-o", target)
        return target

    with ThreadPoolExecutor(8) as pool:
        built = list(pool.map(compile, build_mbedtls.sources(ROOT)))
    archive = d / "libmbedtls.a"
    if not archive.exists():
        sh("ar", "rcs", archive, *built)
    sh("cc", "-O1", "-w", *public, "-I", d, "-I", ROOT / "services/radio", d / "tls.c",
       ROOT / "services/radio/mbedtls/platform.c", d / "harness.c", archive, "-o", d / "client")
    return d / "client"


def fetch(program, d, certificate, key, ciphers, body=UUID):
    """Serve one connection with `ciphers` and return the client's (exit code, output)."""
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.options |= getattr(ssl, "OP_NO_TLSv1_3", 0)
    # Security level 0: the server offers and signs whatever it is given, so
    # what is refused is refused by the client under test.
    try:
        context.set_ciphers(ciphers + ":@SECLEVEL=0")
    except ssl.SSLError:  # a Python whose TLS library has no security levels
        context.set_ciphers(ciphers)
    context.load_cert_chain(d / certificate, d / key)
    listener = socket.socket()
    listener.bind(("127.0.0.1", 0))
    listener.listen(1)
    listener.settimeout(10)

    def serve():
        try:
            raw, _ = listener.accept()
            raw.settimeout(10)
            with context.wrap_socket(raw, server_side=True) as peer:
                request = b""
                while b"\r\n\r\n" not in request:
                    piece = peer.recv(4096)
                    if not piece:
                        return
                    request += piece
                if not request.startswith(b"GET /api/version4 HTTP/1.1\r\n"):
                    return
                peer.sendall(f"HTTP/1.1 200 OK\r\nContent-Length: {len(body)}\r\nConnection: close\r\n\r\n{body}".encode())
        except (OSError, ssl.SSLError):
            pass

    thread = threading.Thread(target=serve, daemon=True)
    thread.start()
    result = subprocess.run([str(program), str(listener.getsockname()[1])], capture_output=True, text=True, timeout=20)
    thread.join(10)
    listener.close()
    return result.returncode, result.stdout.strip()


def main():
    if not (MBEDTLS / "library").is_dir():
        sys.exit("Mbed TLS's source is missing: run make qemu-image (or make setup) first")
    OUT.mkdir(parents=True, exist_ok=True)
    certificates(OUT)
    anchor(OUT / "root.pem", OUT)
    program = client(OUT)
    ok = (0, UUID)
    cases = [
        ("ECDHE-ECDSA with AES-128-GCM, a P-256 leaf under a P-384 CA", "ec-chain.pem", "ec.key", "ECDHE-ECDSA-AES128-GCM-SHA256", True),
        ("ECDHE-RSA with AES-128-GCM", "rsa.pem", "rsa.key", "ECDHE-RSA-AES128-GCM-SHA256", True),
        ("a server that also offers other suites", "rsa.pem", "rsa.key",
         "ECDHE-RSA-CHACHA20-POLY1305:ECDHE-RSA-AES256-GCM-SHA384:ECDHE-RSA-AES128-GCM-SHA256:AES128-SHA", True),
        ("a server with only ChaCha20-Poly1305", "rsa.pem", "rsa.key", "ECDHE-RSA-CHACHA20-POLY1305", False),
        ("a server with only AES-256-GCM", "rsa.pem", "rsa.key", "ECDHE-RSA-AES256-GCM-SHA384", False),
        ("a server with only CBC suites", "rsa.pem", "rsa.key", "ECDHE-RSA-AES128-SHA256:ECDHE-RSA-AES128-SHA:AES128-SHA", False),
        ("a server with only RSA key exchange", "rsa.pem", "rsa.key", "AES128-GCM-SHA256", False),
        ("a certificate for another name", "wrongname.pem", "wrongname.key", "ECDHE-RSA-AES128-GCM-SHA256", False),
        ("a certificate from an unknown root", "unknown.pem", "unknown.key", "ECDHE-RSA-AES128-GCM-SHA256", False),
        ("a certificate signed with SHA-1", "sha1.pem", "sha1.key", "ECDHE-RSA-AES128-GCM-SHA256", False),
    ]
    failed = False
    for name, certificate, key, ciphers, good in cases:
        got = fetch(program, OUT, certificate, key, ciphers)
        right = got == ok if good else got[0] == 1 and not got[1]
        failed |= not right
        print(f"{'ok  ' if right else 'FAIL'} {'fetched' if good else 'refused'}: {name}" + ("" if right else f" (got {got})"))
    got = fetch(program, OUT, "rsa.pem", "rsa.key", "ECDHE-RSA-AES128-GCM-SHA256", body="not a uuid")
    if got != (1, ""):
        failed = True
        print(f"FAIL refused: a page that is not a UUID (got {got})")
    if failed:
        sys.exit("Radio's TLS client: FAILED")
    print("Radio's TLS client: both suites fetch the page; other suites (CBC among them), names, roots and "
          "SHA-1 signatures are refused")


if __name__ == "__main__":
    main()
