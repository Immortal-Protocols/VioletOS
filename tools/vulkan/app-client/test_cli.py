"""Exercise fresh output protection and source validation via actual builder entry."""
from pathlib import Path
import hashlib
import json
import os
import subprocess
import sys
import tempfile
ROOT=Path(__file__).resolve().parents[3]
sys.path.insert(0,str(ROOT/'tools/vulkan'))
import repo_paths
ENTRY=ROOT/'tools/agent-workspace/build'
turnip=repo_paths.turnip_modern_dir(ROOT)
cross=repo_paths.vulkan_cross_dir(ROOT)
# The signer only uses the Turnip build inside this checkout.
if not (ROOT/'build/turnip-modern/mbuild').is_dir() or not (turnip/'mesa-26.3.3/include/vulkan/vulkan.h').is_file() \
        or not (turnip/'mbuild/src/freedreno/vulkan/libvulkan_freedreno.dylib').is_file() \
        or not (cross/'modern/mbuild').is_dir() \
        or not (ROOT/'build/vulkan-sunset/client-output/vkfull-sunset.vbdl').is_file():
    raise SystemExit(print('skipped: needs the offline Turnip, cross-Turnip, and sunset preset builds (tools/vulkan/turnip-modern)'))
parent=ROOT/'build/vulkan-agent-preset';parent.mkdir(parents=True,exist_ok=True)
out=Path(tempfile.mkdtemp(prefix='app-client-tests-',dir=parent));rows=[]
def invoke(source,dest,extra=()):
    return subprocess.run(['sh',str(ENTRY),'--vulkan-app',str(source),'--output',str(dest),*extra],capture_output=True,text=True)
example=ROOT/'tools/vulkan/app-shader/examples/prism-aurora'
for label in ['missing-source','bad-shader','existing-output']:
    source=out/(label+'-source');source.mkdir()
    (source/'game.c').write_text((example/'game.c').read_text())
    if label!='missing-source':(source/'scene.frag').write_text('invalid shader' if label=='bad-shader' else (example/'scene.frag').read_text())
    dest=out/label
    if label=='existing-output':dest.mkdir();(dest/'sentinel').write_text('preserve')
    result=invoke(source,dest)
    assert result.returncode!=0,(label,result.stdout,result.stderr)
    if label=='existing-output':assert (dest/'sentinel').read_text()=='preserve' and len(list(dest.iterdir()))==1
    else:assert not dest.exists()
    rows.append(dict(test=label,passed=True,error=result.stderr[-800:]))
# This trusted test source fails compilation on any host. It must only be
# compiled by the AArch64 cross toolchain; capture uses the fixed trusted stub.
source=out/'cross-only-source';source.mkdir()
(source/'game.c').write_text('#ifndef __aarch64__\n#error User game compiled on host\n#endif\n'+(example/'game.c').read_text())
(source/'scene.frag').write_text((example/'scene.frag').read_text())
r=invoke(source,out/'cross-only');assert r.returncode==0,r.stderr
record=json.loads(r.stdout);assert record['user_game_executed_on_host'] is False
rows.append(dict(test='game-source-cross-only',passed=True,**record))
# Both fresh builds of the same source directory retain identity despite ECDSA randomness.
r=invoke(source,out/'cross-only-repeat');assert r.returncode==0,r.stderr
repeat=json.loads(r.stdout);assert repeat['app_id']==record['app_id']
rows.append(dict(test='stable-app-id',passed=True,app_id=record['app_id']))
# Existing preset entry stays byte-identical and cannot be modified by this mode.
baseline=ROOT/'build/vulkan-sunset/client-output/vkfull-sunset.vbdl';before=hashlib.sha256(baseline.read_bytes()).hexdigest()
# This fixture was built with Rust1.91.1's RELRO-seal startup object. The
# application's selected Rust may differ; strict historical byte parity needs
# the historical startup toolchain, not a changed fixture or a looser assertion.
fixture_rustc=repo_paths.fixture_rustc(ROOT)
assert fixture_rustc.is_file(), 'Historical parity requires the prepared Rust1.91.1 toolchain'
fixture_env=dict(os.environ,VIOLET_HOST_RUSTC=str(fixture_rustc))
r=subprocess.run(['sh',str(ENTRY),'--vulkan-preset','sunset-prism','--output',str(out/'old-preset')],capture_output=True,text=True,env=fixture_env)
assert r.returncode==0,r.stderr
preset=json.loads(r.stdout);assert preset['sha256']==before and hashlib.sha256(baseline.read_bytes()).hexdigest()==before
rows.append(dict(test='prior-preset-byte-parity',passed=True))
report=dict(output=str(out),tests=rows,deployed=False)
(out/'results.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
