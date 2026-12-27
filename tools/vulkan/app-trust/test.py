"""Exercise the real validator, offline capture, signer and developer trust boundary."""
from pathlib import Path
import os
import subprocess
import sys
import tempfile

from budget import check

HERE = Path(__file__).resolve().parent
COMPILER = HERE.parent / "app-shader"
sys.path.insert(0, str(HERE.parent / "custom"))
from author import validate

def signer(*args, **env):
    return subprocess.run([sys.executable, HERE / "sign.py", *args], capture_output=True,
                          env={**os.environ, **env}, timeout=130)

with tempfile.TemporaryDirectory() as folder:
    d = Path(folder)
    dev = signer("--init", VIOLET_RELEASE="0")
    assert dev.returncode == 0 and len(bytes.fromhex(dev.stdout.decode())) == 65
    assert signer("--init", VIOLET_RELEASE="1").returncode != 0
    for src in sorted((COMPILER / "examples").glob("*/scene.frag")):
        binary, _ = validate(src, d/src.parent.name)
        check(binary.read_bytes())
        print("accepted", src.parent.name)
    source = COMPILER / "examples/prism-aurora"
    for name, bound in (("dynamic", "int(pc.scene.z)"), ("oversized", "64")):
        p = d/(name+".frag")
        p.write_text((source/"scene.frag").read_text().replace("i<8", "i<"+bound))
        binary, _ = validate(p, d/name)
        try:
            check(binary.read_bytes())
        except ValueError as exc:
            print("rejected", name, exc)
        else:
            raise AssertionError(name)
    capture = d/"capture"
    subprocess.run([sys.executable, COMPILER/"build.py", "--source", source, "--out", capture],
                   check=True, timeout=120)
    trial = signer(capture, d/"good.vks")
    assert trial.returncode == 0, trial.stderr
    data = bytearray((capture/"game.fixed").read_bytes())
    data[4] ^= 1
    (capture/"game.fixed").write_bytes(data)
    trial = signer(capture, d/"bad.vks")
    assert trial.returncode != 0 and b"independent compilation" in trial.stderr, trial.stderr
    assert not (d/"bad.vks").exists()
    print("rejected altered capture, no signature issued")
