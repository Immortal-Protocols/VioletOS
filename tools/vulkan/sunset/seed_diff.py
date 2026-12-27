"""Compare preset 4's reviewed sparse seed with the original Prism preset."""
from pathlib import Path
import json,struct
ROOT=Path(__file__).resolve().parents[3];out=ROOT/'build/vulkan-sunset'
a=dict(struct.iter_unpack('<II',(ROOT/'build/vulkan-multi/prism-bounce/game.fixed').read_bytes()))
b=dict(struct.iter_unpack('<II',(out/'sunset-prism/game.fixed').read_bytes()))
meta=json.loads((out/'sunset-prism/game.json').read_text());result=[]
for base,bo in meta['buffers'].items():
 base=int(base);changed=sorted(k for k in a.keys()|b.keys() if base<=k<base+bo['size'] and a.get(k,0)!=b.get(k,0))
 if changed:result.append({'bo':bo['name'],'base':hex(base),'changed_start':hex(min(changed)),'changed_end_exclusive':hex(max(changed)+4),'changed_words':len(changed)})
assert {r['bo'] for r in result}=={'pipeline_suballoc','draw cs'}
(out/'seed-diff.json').write_text(json.dumps(result,indent=2));print(json.dumps(result,indent=2))
