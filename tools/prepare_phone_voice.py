"""Prepare the pinned read-only voice bundle from explicit local model inputs."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import tempfile

import vbundle
ROOT = Path(__file__).resolve().parents[1]
LOCK = ROOT / 'image/phone-voice-files.json'


def prepare(voice, asr, turn, output):
    lock = json.loads(LOCK.read_text())['files']
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        for name, expected in lock.items():
            source = (Path(turn)/'model.safetensors' if name == 'smart-turn.safetensors' else
                      Path(asr if name.startswith('agent.ptt-') else voice)/name)
            data = source.read_bytes()
            if len(data) != expected['bytes'] or hashlib.sha256(data).hexdigest() != expected['sha256']:
                raise ValueError('Voice asset differs from the pinned model: '+name)
            if name == 'smart-turn.safetensors':
                for i, offset in enumerate(range(0,len(data),7<<20)):
                    (root/('agent.turn-v3-'+chr(97+i))).write_bytes(data[offset:offset+(7<<20)])
            else:
                (root/name).write_bytes(data)
        # A data bundle uses the normal installer but has no microphone grant.
        (root/'run.py').write_text('#!/bin/python3\n# Voice data is consumed by Violet Agent.\n')
        (root/'run.py').chmod(0o755)
        shutil.copyfile(ROOT/'image/phone-voice-notices.txt',root/'NOTICE.txt')
        for notice in (ROOT/'image/phone-voice-licenses').iterdir():
            shutil.copyfile(notice,root/notice.name)
        for asset in root.iterdir():
            asset.chmod(0o755 if asset.name == 'run.py' else 0o644)
        output = Path(output)
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_bytes(vbundle.pack_bundle(root,'run.py','caps:\n'))
        return output


if __name__ == '__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--voice',type=Path,required=True)
    p.add_argument('--asr',type=Path,required=True)
    p.add_argument('--turn',type=Path,required=True)
    p.add_argument('--out',type=Path,required=True)
    a=p.parse_args()
    print(prepare(a.voice,a.asr,a.turn,a.out))
