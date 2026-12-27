"""Read only the qualification and health fields. Never copy raw handset logs."""
from pathlib import Path
from argparse import ArgumentParser
import json, hashlib, re

EXPECTED = [
    ("dispatch", 7), ("compute", 0xff3366cc), ("passed", 7), ("dispatch", 8),
    ("rgba", 0x82ff000000), ("rgba", 0xfbeff000000), ("rgba", 0x514ff0000ff),
    ("rgba", 0x52cff00ff00), ("rgba", 0xa20ffff0000), ("passed", 8)
]

def read_run(log, status, end_pa, initfs_len):
    def require_field(data, key, value):
        vals = re.findall("^"+re.escape(key)+r"\s+(0x[0-9a-fA-F]+)\s*$", data, re.M)
        if len(vals)!=1 or int(vals[0],16)!=value:
            raise ValueError(f"{key} missing or unexpected")
    require_field(log,"loader: image_end",end_pa)
    require_field(log,"loader: initfs",initfs_len)
    for key,val in [("gpu_chip_id",0x06010001),("healthy",1),("slot_trial",0),
                    ("gpu_3d_ok",1),("gpu_err",0)]:
        require_field(status,key,val)
    if "gpu: FAILED" in log or "gpu: SMMU_FSR" in log:
        raise ValueError("GPU fault")
    records = [(key,int(raw,16)) for key,raw in re.findall(
        r"^vk: (\w+)\s+(0x[0-9a-fA-F]+)\s*$", log, re.M)]
    if records != EXPECTED:
        raise ValueError("missing, repeated or incorrect GPU result")
    return dict(compute=hex(records[1][1]), rgba=[
        dict(x=(v>>32)%64, y=(v>>32)//64, rgba=(v&0xffffffff).to_bytes(4,"little").hex())
        for k,v in records if k=="rgba"], healthy=True, gpu_fault=False)

if __name__=="__main__":
    p=ArgumentParser()
    p.add_argument("boot",type=Path)
    p.add_argument("out",type=Path)
    p.add_argument("--run",nargs=2,action="append",required=True,type=Path)
    args=p.parse_args()
    if len({f.resolve() for f,_ in args.run}) != len(args.run):
        p.error("duplicate boot log")
    image=args.boot.read_bytes()
    fs=args.boot.with_name("initfs.cpio").read_bytes()
    if image[:8]!=b"ANDROID!" or not fs or fs not in image or b"vk: dispatch" not in image:
        raise ValueError("expected a qualification image")
    end=0x40000000+int.from_bytes(image[4112:4120],"little")
    runs=[read_run(a.read_text(errors='replace'),b.read_text(errors='replace'),end,len(fs))
          for a,b in args.run]
    args.out.write_text(json.dumps(dict(device="G Play 2024 / Adreno 610",
        image_sha256=hashlib.sha256(image).hexdigest(),kind="fixed offline Turnip 26.3.3 boot replay",
        runtime_vulkan=False,runs=runs),indent=2)+"\n")
    print(len(runs),"hardware runs matched")
