from pathlib import Path
import json,subprocess,tempfile,hashlib
ROOT=Path(__file__).resolve().parents[3];out=ROOT/'build/vulkan-agent-preset';entry=ROOT/'tools/agent-workspace/build';rows=[]
for name,preset,original in [('neon-baseline','neon-run',ROOT/'build/vulkan-play-phone/vkfull-neon.vbdl'),('prism-baseline','prism-bounce',ROOT/'build/vulkan-play-phone/prism-bounce/vkfull-prism.vbdl'),('moon-baseline','moon-lander-vk',ROOT/'build/vulkan-play-phone/moon-lander-vk/vkfull-moon.vbdl')]:
 r=json.loads((out/name/'build.json').read_text());assert Path(r['path']).read_bytes()==original.read_bytes();rows.append(dict(test=name,passed=True,seconds=r['seconds'],sha256=r['sha256']))
mod=json.loads((out/'neon-faster/build.json').read_text());base=json.loads((out/'neon-baseline/build.json').read_text());assert mod['sha256']!=base['sha256'] and mod['archive_sha256']==base['archive_sha256'];rows.append(dict(test='gameplay-mod-same-shader',passed=True,seconds=mod['seconds'],sha256=mod['sha256']))
with tempfile.TemporaryDirectory(dir=out) as d:
 tmp=Path(d)
 for name,args in [('unknown',['other']),('shader',['neon-run','--game',str(ROOT.parent/'VioletOS-vulkan-lab/examples/neon-run/scene.frag')]),('injection',['neon-run;touch BAD']),('existing',['neon-run','--output',str(out/'neon-baseline')])]:
  dest=tmp/name;cmd=['sh',str(entry),'--vulkan-preset',*args]
  if '--output' not in args:cmd+=['--output',str(dest)]
  r=subprocess.run(cmd,capture_output=True,text=True);assert r.returncode!=0 and not dest.exists(),(name,r.stdout,r.stderr);rows.append(dict(test=name,passed=True,error=r.stderr.strip()))
assert hashlib.sha256((ROOT/'build/vulkan-play-phone/vkfull-neon.vbdl').read_bytes()).hexdigest()==base['sha256']
(out/'tests.json').write_text(json.dumps(rows,indent=2)+'\n');print(json.dumps(rows,indent=2))
