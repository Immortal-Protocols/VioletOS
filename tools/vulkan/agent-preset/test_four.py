"""Build four reviewed presets via the actual workspace entry; never deploy."""
from pathlib import Path
import hashlib
import json
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[3]
ENTRY = ROOT / 'tools/agent-workspace/build'
BASELINES = {
    'neon-run': ROOT / 'build/vulkan-play-phone/vkfull-neon.vbdl',
    'prism-bounce': ROOT / 'build/vulkan-play-phone/prism-bounce/vkfull-prism.vbdl',
    'moon-lander-vk': ROOT / 'build/vulkan-play-phone/moon-lander-vk/vkfull-moon.vbdl',
    'sunset-prism': ROOT / 'build/vulkan-sunset/client-output/vkfull-sunset.vbdl',
}

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    if not all(p.is_file() for p in BASELINES.values()):
        return print('skipped: needs the four reviewed games (tools/vulkan/play-phone, sunset)')
    parent = ROOT / 'build/vulkan-agent-preset'
    parent.mkdir(parents=True, exist_ok=True)
    out = Path(tempfile.mkdtemp(prefix='four-presets-', dir=parent))
    # Snapshot existing artifacts and never pass their directories as outputs.
    originals = {str(path): digest(path) for path in BASELINES.values()}
    rows, records = [], {}
    for preset, baseline in BASELINES.items():
        dest = out / preset
        started = time.monotonic()
        result = subprocess.run(['sh', str(ENTRY), '--vulkan-preset', preset,
                                 '--output', str(dest)], check=True, capture_output=True, text=True)
        record = json.loads(result.stdout)
        assert Path(record['path']).read_bytes() == baseline.read_bytes(), preset
        records[preset] = record
        rows.append(dict(test=preset + '-byte-parity', passed=True,
                         wall_seconds=round(time.monotonic() - started, 4), **record))
    source = ROOT.parent / 'VioletOS-vulkan-lab/examples/prism-bounce/game.c'
    text = source.read_text()
    assert text.count('vx = .23f;') == 1
    modified = out / 'sunset-game.c'
    modified.write_text(text.replace('vx = .23f;', 'vx = .28f;'))
    started = time.monotonic()
    result = subprocess.run(['sh', str(ENTRY), '--vulkan-preset', 'sunset-prism',
                             '--game', str(modified), '--output', str(out / 'sunset-faster')],
                            check=True, capture_output=True, text=True)
    record = json.loads(result.stdout)
    base = records['sunset-prism']
    assert record['archive_sha256'] == base['archive_sha256']
    assert record['source_sha256'] != base['source_sha256'] and record['sha256'] != base['sha256']
    rows.append(dict(test='sunset-gameplay-mod-fixed-shader', passed=True,
                     wall_seconds=round(time.monotonic() - started, 4), **record))
    # Execute only these two known local game sources, never arbitrary CLI input.
    harness = out / 'check-game.c'
    harness.write_text('#include <stdio.h>\nvoid game_reset(void); void game_uniforms(float *);\n'
                       'int main(void) { float p[12]; game_reset(); game_uniforms(p); '
                       'for(int i=0;i<12;i++) printf("%.6f ",p[i]); return 0; }\n')
    states = []
    for label, game in [('original', source), ('modified', modified)]:
        binary = out / ('host-' + label)
        subprocess.run(['cc', str(harness), str(game), '-lm', '-o', str(binary)], check=True)
        states.append([float(n) for n in subprocess.check_output([str(binary)], text=True).split()])
    assert states[0][8] == .23 and states[1][8] == .28
    assert all(a == b for i, (a, b) in enumerate(zip(*states)) if i != 8)
    rows.append(dict(test='gameplay-model-speed-change', passed=True, before=states[0][8], after=states[1][8]))
    for label, args in [
        ('unknown-shader-preset', ['unreviewed-custom']),
        ('arbitrary-shader-file', ['sunset-prism', '--game', str(ROOT / 'tools/vulkan/sunset/scene.frag')]),
        ('existing-output', ['sunset-prism', '--output', str(out / 'sunset-prism')]),
    ]:
        dest = out / label
        cmd = ['sh', str(ENTRY), '--vulkan-preset', *args]
        if '--output' not in args:
            cmd += ['--output', str(dest)]
        result = subprocess.run(cmd, capture_output=True, text=True)
        assert result.returncode != 0 and not dest.exists(), (label, result.stdout, result.stderr)
        rows.append(dict(test=label, passed=True, error=result.stderr.strip()))
    assert digest(Path(base['path'])) == base['sha256'], 'Rejected collision changed output'
    assert all(digest(Path(path)) == value for path, value in originals.items())
    report = dict(output=str(out), tests=rows, original_outputs_unchanged=True, deployed=False)
    (out / 'tests.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report, indent=2))

if __name__ == '__main__':
    main()
