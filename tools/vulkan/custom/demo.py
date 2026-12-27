"""Build a visible shader-only modification and record unsupported-feature tests."""
from pathlib import Path
import json,sys
from author import ROOT,preview,validate
OUT=ROOT/'build/vulkan-custom';OUT.mkdir(parents=True,exist_ok=True)
# The shipped sunset preset is Prism Bounce's shader plus one line that recolors
# the same geometry, lighting, controls and gameplay.
warm=(ROOT/'tools/vulkan/sunset/scene.frag').read_text()
needle='outColor=vec4(1.-exp(-col*vign*1.5),1);'
recolor='\n outColor.rgb=pow(outColor.bgr,vec3(.85,1.05,1.3))*vec3(1.15,.90,.65);'
assert warm.count(needle+recolor)==1
original=warm.replace(recolor,'')
before=OUT/'original.frag';after=OUT/'sunset.frag';before.write_text(original);after.write_text(warm)
base=preview(before,'prism-bounce',OUT/'before')
changed=preview(after,'prism-bounce',OUT/'after')
comparisons=[]
for index in (1,20,48):
 a=(OUT/f'before/frame-{index}.rgba').read_bytes();b=(OUT/f'after/frame-{index}.rgba').read_bytes()
 count=sum(any(abs(a[i+c]-b[i+c])>12 for c in range(3)) for i in range(0,len(a),4))
 assert count>1000,count
 assert base['frames'][(1,20,48).index(index)]['game_score']==changed['frames'][(1,20,48).index(index)]['game_score']
 comparisons.append({'frame':index,'pixels_with_visible_color_change':count,'total_pixels':192*384,'score_unchanged':True})
cases={
 'descriptor-texture':('#version 450\nlayout(set=0,binding=0) uniform sampler2D artwork;\n'+original.split('\n',1)[1]).replace(needle,needle+'outColor.rgb+=texture(artwork,vec2(.5)).rgb;'),
 'push-layout':original.replace('vec4 extra;','vec3 extra;'),
 'output-location':original.replace('layout(location=0) out','layout(location=1) out'),
 'vertex-input':original.replace('#version 450','#version 450\nlayout(location=0) in vec3 missing;').replace(needle,needle+'outColor.rgb+=missing;'),
 'invalid-syntax':'#version 450\nvoid main( THIS WILL NOT COMPILE',
 'oversized-source':original+'\n/*'+('x'*131072)+'*/'
}
rejections=[]
for name,source in cases.items():
 file=OUT/(name+'.frag');file.write_text(source)
 try:validate(file,OUT/'rejected'/name)
 except ValueError as exc:rejections.append({'case':name,'rejected':True,'reason':str(exc)})
 else:raise AssertionError('unsupported source accepted: '+name)
record={'status':'passed','change':'Prism Bounce warm sunset palette, original gameplay model unchanged',
 'visible_comparisons':comparisons,'unsupported_tests':rejections,
 'before':base,'after':changed,'phone_installed':False,
 'limitations':'Compatibility validation for this local fullscreen authoring renderer. This is not shader sandboxing, proof of termination, a conformant Vulkan implementation or phone authorization.'}
(OUT/'results.json').write_text(json.dumps(record,indent=2));print(json.dumps({'status':'passed','frames':comparisons,'rejected_cases':len(rejections)},indent=2))

(OUT/'index.html').write_text("""<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Custom shader preview</title><style>
body{background:#10121b;color:#e9e9f1;font:16px system-ui;margin:40px auto;max-width:850px;padding:20px}
h1{font-size:27px}main{display:flex;gap:28px;flex-wrap:wrap}figure{margin:0}img{width:270px;border-radius:12px}
figcaption{padding:12px 0;color:#bdc4dd}a{color:#9dc6ff}p{line-height:1.6}
</style><h1>Prism Bounce shader edit</h1><p>The same game state and controls, rendered with two fragment shaders through real Mac Vulkan.</p>
<main><figure><img src="before/frame-20.png"><figcaption>Original palette</figcaption></figure>
<figure><img src="after/frame-20.png"><figcaption>Custom sunset palette</figcaption></figure></main>
<p>Six unsupported input cases were rejected. This preview did not install a shader on a phone.</p>
<a href="results.json">Validation and frame comparison results</a>""")
