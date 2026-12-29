#!/usr/bin/env python3
"""Prepare verified Cargo and notices for a PRIVATE QA initfs merge; no OS edits."""
import argparse
import hashlib
import json
from pathlib import Path
import tarfile

REPO = Path(__file__).resolve().parents[3]
BASE = REPO/'build/native-worker/multifile'
ARCHIVE_SHA = 'e3ae80cf22b65ec80e4879f6f1f4e29c15d5658f418882fbc2d4c08c0c140c51'
CARGO_SHA = '20f417f4cd545542210a46048ac6b7f861cc8bf0bc093f4bcb66976f3f1ce3b4'


def stage(out):
    archive=BASE/'cargo-1.98.0-aarch64-unknown-linux-musl.tar.gz'
    cargo=(BASE/'cargo-small').read_bytes()
    assert hashlib.sha256(cargo).hexdigest()==CARGO_SHA,'Cargo binary hash mismatch'
    assert hashlib.sha256(archive.read_bytes()).hexdigest()==ARCHIVE_SHA,'Official archive hash mismatch'
    files={'bin/cargo':(cargo,0o755)}
    with tarfile.open(archive) as t:
        for name in ['LICENSE-MIT','LICENSE-APACHE','LICENSE-THIRD-PARTY']:
            member='cargo-1.98.0-aarch64-unknown-linux-musl/'+name
            files['etc/licenses/cargo/'+name]=(t.extractfile(member).read(),0o444)
    out=Path(out)
    if out.exists():raise ValueError('Use a fresh output directory')
    for name,(data,mode) in files.items():
        p=out/name;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(data);p.chmod(mode)
    return {name:{'bytes':len(data),'sha256':hashlib.sha256(data).hexdigest()} for name,(data,mode) in files.items()}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--out',required=True,type=Path)
    print(json.dumps(stage(p.parse_args().out),indent=2))
