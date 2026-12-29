"""Prove capture does not compile or execute application C on the host."""
from pathlib import Path
import subprocess as sp,sys,json,tempfile
ROOT=Path(__file__).resolve().parents[3];HERE=Path(__file__).resolve().parent
if str(ROOT/'tools/vulkan') not in sys.path:sys.path.insert(0,str(ROOT/'tools/vulkan'))
import repo_paths
turnip=repo_paths.turnip_modern_dir(ROOT)
if not (turnip/'mesa-26.3.3/include/vulkan/vulkan.h').is_file() or not (turnip/'mbuild/src/freedreno/vulkan/libvulkan_freedreno.dylib').is_file():
    raise SystemExit(print('skipped: needs the offline Turnip build (tools/vulkan/turnip-modern)'))
out=ROOT/'build/vulkan-app-shader-input-test'
out.mkdir(parents=True,exist_ok=True)
with tempfile.TemporaryDirectory(dir=out) as t:
 source=Path(t)/'source';source.mkdir()
 (source/'game.c').write_text('#error Application C must never be compiled or executed on the host\n')
 (source/'scene.frag').write_bytes((HERE/'examples/prism-aurora/scene.frag').read_bytes())
 capture=Path(t)/'capture'
 p=sp.run([sys.executable,HERE/'build.py','--source',source,'--out',capture],capture_output=True,text=True,timeout=120)
 (out/'run.log').write_text(p.stdout+p.stderr)
 assert p.returncode==0,(p.stdout,p.stderr)
 data=json.loads((capture/'game.json').read_text())
 assert data['reproduced_captures']==3
 assert data['capture_input_kind'].startswith('trusted fixed capture_game.c')
 (out/'results.json').write_text(json.dumps({'passed':True,'application_c':'contains compile-time #error','host_compilation_or_execution':False,'three_modes_reproduced':True},indent=2))
print('capture passes while input game.c deliberately cannot compile; trusted stub is the only host gameplay code')
