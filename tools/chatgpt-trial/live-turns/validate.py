"""Run the native Rust probe against the existing local Mac reference clips.
No network or handset access. Numerical parity only, not conversational accuracy.
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import numpy as np

root = Path(sys.argv[1]).resolve()
probe = Path(sys.argv[2]).resolve()
vad = Path(sys.argv[3]).resolve()
reference = json.loads((root / 'reference.json').read_text())
rows = []
env = dict(os.environ, GEMM_PACKED_LHS_CACHE_MB='0')
for i, clip in enumerate(reference['clips']):
    output = root / f'{i}.rust.json'
    subprocess.run([str(probe), reference['model_directory'], str(vad), clip['file'], str(output)], env=env, check=True)
    result = json.loads(output.read_text())
    expected = np.fromfile(root / f'{i}.reference.f32', dtype='<f4')
    actual = np.fromfile(clip['file'] + '.features.f32', dtype='<f4')
    error = abs(result['smart_turn_probability'] - clip['probability'])
    mel_error = float(np.max(np.abs(expected - actual)))
    assert error < 1e-4, (clip['text'], error)
    assert mel_error < 1e-3, (clip['text'], mel_error)
    rows.append({'clip': clip['text'], 'probability_error': error, 'mel_max_error': mel_error,
                 'warm_ms': result['smart_turn_warm_ms'],
                 'vad_us_per_frame': result['vad_ms'] * 1000 / result['vad_frames']})
(root / 'comparison.json').write_text(json.dumps(rows, indent=2))
print(json.dumps(rows, indent=2))
