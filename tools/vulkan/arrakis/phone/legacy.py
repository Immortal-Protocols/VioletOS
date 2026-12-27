"""Build the reference Adreno game with the identical scripted chase."""
from pathlib import Path
import hashlib
import json
import subprocess
import sys
import tempfile

here = Path(__file__).resolve().parent
root = here.parents[3]
shots = "--shots" in sys.argv
out = root / ("build/arrakis-reference-shots" if shots else "build/arrakis-reference")
out.mkdir(exist_ok=True)
sys.path.insert(0, str(root / "tools"))
import build_initfs
import elf_check
import vbundle

subprocess.run([sys.executable, here.parent / "game/prepare.py",
                "--backend", "legacy", "--out", out / "source"], check=True)
cc, flags, link, tail = build_initfs.c_toolchain("aarch64")
with tempfile.TemporaryDirectory(dir=out) as tmp:
    app = Path(tmp) / "main"
    subprocess.run([cc, *flags, "-O3", "-D_GNU_SOURCE", "-DAR_BENCH=1",
                    *(["-DAR_SHOTS=1", "-DAR_CLOSEUP=1"] if shots else []),
                    "-ffast-math", "-fno-math-errno", "-fno-strict-aliasing", "-fwrapv",
                    "-I" + str(root / "apps/lib/violet/include"),
                    *link, out / "source/phone.c", *tail, "-o", app], check=True)
    issues = elf_check.problems(elf_check.inspect(app.read_bytes(), "aarch64"))
    if issues:
        raise ValueError(issues)
    app.chmod(0o755)
    blob = vbundle.pack_bundle(Path(tmp), "main", "caps: audio-out\n")
(out / "arrakis.vbdl").write_bytes(blob)
(out / "bundle.json").write_text(json.dumps(dict(
    variant="legacy", benchmark=True, shots=shots, bytes=len(blob),
    sha256=hashlib.sha256(blob).hexdigest()), indent=2) + "\n")
