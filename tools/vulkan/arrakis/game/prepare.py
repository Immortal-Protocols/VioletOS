import argparse
import detail
from bench_patch import instrument
import hashlib
import json
import os
from pathlib import Path

HERE = Path(__file__).resolve().parent
SRC = Path(
    os.environ.get("ARRAKIS_ROOT", HERE.parents[3].parent / "port-arrakis")
).resolve()
parser=argparse.ArgumentParser()
parser.add_argument("--backend", choices=("legacy","vulkan"), default="vulkan")
parser.add_argument("--out", type=Path, default=HERE/"build/source")
parser.add_argument("--detail",action="store_true")
args=parser.parse_args()
if args.detail and args.backend!="vulkan":
    parser.error("The detail profile requires Vulkan")
OUT = args.out.resolve()
OUT.mkdir(parents=True, exist_ok=True)
sources = json.loads((HERE / "sources.json").read_text())
patches = {}
for name in sources:
    if not name.endswith((".h", ".c")):
        continue
    data = (SRC / name).read_text()
    if hashlib.sha256(data.encode()).hexdigest() != sources[name]:
        raise ValueError(name + " source changed since snapshot")
    if name == "phone.c":
        data = data.replace('"/data/arrakis-erg"', '"/data/vkarrqa"' if args.backend=='vulkan' else '"/data/arlegacyqa"')
        if args.backend=='legacy':
            patches[name]='Dedicated legacy QA save; matched opt-in timing and replay'
            data=instrument(data,args.backend)
            (OUT/name).write_text(data)
            continue
        data = data.replace(
            "sceneScale(quality);",
            'fprintf(stderr,"arrakis: Vulkan renderer unavailable\\n"); return 70;',
        )
        data = data.replace(
            "present(base,info[2]/4);changed=0;",
            'fprintf(stderr,"arrakis: CPU fallback disabled\\n"); return 71;',
        )
        data = data.replace('gpu_active?"gpu":"cpu"', 'gpu_active?"vulkan":"ERROR"')
        patches[name] = (
            "Dedicated save path; require Vulkan success; disable every CPU presentation fallback; explicit Vulkan telemetry"
        )
        data=instrument(data,args.backend)
    if args.detail and name in detail.CHANGES:
        data=detail.apply(name,data)
        patches[name]="Vulkan material and geometry profile"
    (OUT / name).write_text(data)
(OUT / "provenance.json").write_text(
    json.dumps(
        dict(original_sources=sources, source_snapshot=str(SRC), backend=args.backend, patches=patches, benchmark="Compile AR_BENCH for deterministic timing replay"),
        indent=2,
    )
    + "\n"
)
print(OUT)
