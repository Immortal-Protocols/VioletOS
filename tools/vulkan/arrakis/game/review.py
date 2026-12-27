"""Build a local synchronized shot review. Reject missing images or changed game poses."""
import json
from pathlib import Path
import struct
import sys

folder = Path(sys.argv[1])
variants = ["legacy", "vulkan"] + sys.argv[2:]
reference = json.loads((folder/"browser.json").read_text())
poses = {int(k): v for k,v in reference["frames"].items() if int(k)}
if list(poses) != [30,180,330,360,390,420,450,480,510,540]:
    raise ValueError("Incomplete reference poses")
for v in variants:
    lines = (folder/(v+".poses")).read_text().splitlines()
    if len(lines)!=len(poses):
        raise ValueError(v+" collection incomplete")
    for line,(n,pose) in zip(lines,poses.items()):
        label,backend,frame,scene,phase,distance,mass = line.split()
        if (label,backend,int(frame),int(scene)) != ("arshot","legacy" if v=="legacy" else "vulkan",n,pose["scene"]):
            raise ValueError(line)
        for field,x,eps in [("phase",phase,2e-6),("dist",distance,2e-5),("mass",mass,2e-5)]:
            if not abs(pose[field]-float(x)) <= eps:
                raise ValueError((v,n,field,x,pose[field]))
for v in ["browser", *variants]:
    for n in poses:
        path=folder/f"{v}-{n}.png"
        with path.open("rb") as f:
            header=f.read(24)
        if header[:8]!=b"\x89PNG\r\n\x1a\n" or struct.unpack(">II",header[16:24])!=((720,1528) if v=="browser" else (360,800)):
            raise ValueError(path)
template=Path(__file__).with_name('review.html').read_text()
(folder/'index.html').write_text(template.replace('/*DATA*/',json.dumps([["browser",*variants],list(poses)])))
print(f"Verified {len(poses)} poses across {1+len(variants)} views")
