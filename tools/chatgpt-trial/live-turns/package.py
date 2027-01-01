"""Stage the existing Smart Turn checkpoint as phone-sized data files.
Only writes the requested local output directory. Never opens a phone.
"""
import hashlib
import json
from pathlib import Path
import sys

EXPECTED = '12d072e170f17145340ffcc4318530249faca9704748d16130a325ddb7ac2cd6'
source, output = map(Path, sys.argv[1:3])
data = source.read_bytes()
if len(data) != 32_010_016 or hashlib.sha256(data).hexdigest() != EXPECTED:
    raise SystemExit('This is not the Smart Turn checkpoint supported by the trial.')
output.mkdir(parents=True, exist_ok=True)
rows = []
for i, offset in enumerate(range(0, len(data), 7 << 20)):
    part = data[offset:offset + (7 << 20)]
    name = f'agent.turn-v3-{chr(97+i)}'
    path = output / name
    path.write_bytes(part)
    rows.append({'name': name, 'source': str(path.resolve()), 'destination': f'/data/{name}',
                 'bytes': len(part), 'sha256': hashlib.sha256(part).hexdigest()})
manifest = {'checkpoint_sha256': EXPECTED, 'checkpoint_bytes': len(data), 'files': rows,
            'reuse': '/data/agent.ptt-c2e03f26-vad'}
(output / 'manifest.json').write_text(json.dumps(manifest, indent=2))
print(json.dumps(manifest, indent=2))
