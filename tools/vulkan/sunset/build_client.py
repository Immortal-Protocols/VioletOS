"""Private preset-4 full Turnip client build using the reviewed shared wrapper."""
from pathlib import Path
import json,subprocess as sp,sys,hashlib
ROOT=Path(__file__).resolve().parents[3]
OUT=ROOT/'build/vulkan-sunset';HERE=ROOT/'tools/vulkan/sunset'
meta=json.loads((OUT/'sunset-prism/game.json').read_text())
assert meta['reproduced_captures']==3 and meta['width']==192 and meta['height']==384
assert len(meta['pushes'])==1 and meta['pushes'][0]['words']==16
assert meta['spirv_sha256']['fragment']==json.loads((OUT/'reviewed/validation.json').read_text())['sha256']
assert hashlib.sha256((OUT/'sunset-prism/game.fixed').read_bytes()).hexdigest()==meta['fixture_sha256']
private=OUT/'client';private.mkdir(exist_ok=True)
phone=ROOT/'tools/vulkan/play-phone'
config="""from pathlib import Path
ROOT=Path(__file__).resolve().parents[3]
def selection():
 out=ROOT/'build/vulkan-sunset/client-output'
 capture=ROOT/'build/vulkan-sunset/sunset-prism'
 return 'sunset-prism',4,'vkg-sunset','vkfull-sunset',out,capture,capture
"""
(private/'config.py').write_text(config)
s=(phone/'build.py').read_text()
assert "game=lab/'examples'/slug/'game.c'" in s
s=s.replace("game=lab/'examples'/slug/'game.c'","game=lab/'examples/prism-bounce/game.c'")
s=s.replace("str(source/'build_hook.py')","str(Path(__file__).parent/'build_hook.py')")
(private/'build.py').write_text(s)
(private/'build_hook.py').write_text((phone/'build_hook.py').read_text())
sp.run([sys.executable,private/'build.py','--full-turnip'],check=True)
out=OUT/'client-output'
assert (out/'vkfull-sunset.vbdl').is_file()
summary={'preset':4,'title':'Prism Sunset Vulkan','app_id':'vkfull-sunset',
 'bundle':str(out/'vkfull-sunset.vbdl'),'bundle_bytes':(out/'vkfull-sunset.vbdl').stat().st_size,
 'fixture_sha256':meta['fixture_sha256'],'spirv_sha256':meta['spirv_sha256'],
 'constant_bytes':64,'phone_executed':False,'validation':'same exact pinned command matching as existing full Turnip clients'}
(OUT/'client.json').write_text(json.dumps(summary,indent=2))
print(json.dumps(summary))
