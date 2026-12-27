"""Mac preview using only trusted reference game code, plus input policy tests."""
from pathlib import Path
import importlib.util,json,hashlib,subprocess as sp,sys
ROOT=Path(__file__).resolve().parents[3];HERE=Path(__file__).resolve().parent
OUT=ROOT/'build/vulkan-app-shader-tests';OUT.mkdir(parents=True,exist_ok=True)
spec=importlib.util.spec_from_file_location('app_author_test',HERE.parent/'custom/author.py')
author=importlib.util.module_from_spec(spec);spec.loader.exec_module(author)
reports=[]
for slug,reference in [('prism-aurora','prism-bounce'),('moon-lacuna','moon-lander-vk'),('prism-aurora-update','prism-bounce')]:
 source=HERE/'examples'/slug
 # author.preview compiles the fixed trusted reference model, never this input's game.c.
 preview=author.preview(source/'scene.frag',reference,OUT/slug)
 reports.append({'example':slug,'trusted_preview_game':reference,'preview':preview})
a=(OUT/'prism-aurora/frame-48.rgba').read_bytes();b=(OUT/'prism-aurora-update/frame-48.rgba').read_bytes()
changed=sum(any(abs(a[i+c]-b[i+c])>6 for c in range(3)) for i in range(0,len(a),4))
assert changed>100,changed
assert (HERE/'examples/prism-aurora/game.c').read_bytes()==(HERE/'examples/prism-aurora-update/game.c').read_bytes()
base=(HERE/'examples/prism-aurora/scene.frag').read_text()
cases={
 'include':'#version 450\n#include "/this/local/file/must/not/be/read"\nvoid main(){}',
 'commented-include':'#version 450\n#/**/include "/must/not/be/read"\nvoid main(){}',
 'continued-include':'#version 450\n#inc'+chr(92)+'\nlude "/must/not/be/read"\nvoid main(){}',
 'descriptor':base.replace('#version 450','#version 450\nlayout(set=0,binding=0)uniform sampler2D forbidden;').replace('outColor=vec4','col+=texture(forbidden,vec2(.5)).rgb;outColor=vec4'),
 'wrong-push':base.replace('vec4 extra;','vec3 extra;'),
 'wrong-output':base.replace('layout(location=0) out','layout(location=1) out'),
 'invalid':'#version 450\nThis is not a GLSL program'
}
rejected=[]
for name,text in cases.items():
 p=OUT/(name+'.frag');p.write_text(text)
 try:author.validate(p,OUT/'rejected'/name)
 except ValueError as e:rejected.append({'case':name,'reason':str(e)})
 else:raise AssertionError(name+' was accepted')
for name in ('include','continued-include','commented-include'):
 assert not (OUT/'rejected'/name/'custom.spv').exists()
record={'mac_vulkan_previews':reports,'shader_only_update_changed_pixels':changed,'update_game_unchanged':True,
 'policy_rejections':rejected,'no_application_game_c_host_execution':True}
(OUT/'results.json').write_text(json.dumps(record,indent=2));print(json.dumps({'previews':3,'update_changed_pixels':changed,'rejections':len(rejected)}))
