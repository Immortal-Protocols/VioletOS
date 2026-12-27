#!/usr/bin/env python3
"""Run the offline Mesa A610 experiment and retain failures as evidence."""
import argparse
import hashlib
import json
import pathlib
import subprocess
import time

p = argparse.ArgumentParser()
p.add_argument('--compiler', type=pathlib.Path, required=True)
p.add_argument('--examples', type=pathlib.Path, required=True)
p.add_argument('--out', type=pathlib.Path, required=True)
a = p.parse_args()
a.out.mkdir(parents=True, exist_ok=True)
rows = []
sources = list(a.examples.glob('*/scene.spv')) + list(a.examples.glob('*/vertex.spv'))
if (a.examples / 'vertex.spv').is_file():
    sources.append(a.examples / 'vertex.spv')
for src in sorted(sources):
    name = 'fullscreen' if src.parent == a.examples else src.parent.name
    stage = 'vertex' if src.name == 'vertex.spv' else 'fragment'
    dest = a.out / name / stage
    dest.mkdir(parents=True, exist_ok=True)
    binary = dest / 'scene.ir3'
    binary.unlink(missing_ok=True)
    start = time.monotonic()
    try:
        run = subprocess.run([str(a.compiler.resolve()), str(src.resolve()), str(binary.resolve()), stage], stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=120)
        (dest / 'compiler.log').write_bytes(run.stdout + run.stderr)
        code = run.returncode
    except subprocess.TimeoutExpired as exc:
        (dest / 'compiler.log').write_bytes((exc.stdout or b'') + (exc.stderr or b'') + b'\nTIMEOUT\n')
        code = 'timeout'
    row = dict(name=name, stage=stage, result=code, seconds=round(time.monotonic()-start, 4), input_sha256=hashlib.sha256(src.read_bytes()).hexdigest())
    if code == 0 and binary.exists():
        row['binary_bytes'] = binary.stat().st_size
        row['binary_sha256'] = hashlib.sha256(binary.read_bytes()).hexdigest()
    rows.append(row)
    print(json.dumps(row), flush=True)
(a.out / 'results.json').write_text(json.dumps(rows, indent=2) + '\n')
if not rows or any(r['result'] != 0 or not r.get('binary_bytes') for r in rows):
    raise SystemExit(1)
