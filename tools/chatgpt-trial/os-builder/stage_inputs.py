#!/usr/bin/env python3
"""Stage pinned, non-secret OS assembler inputs. Never signs, installs or contacts a device.

Build a base with a reserved embedded initfs span, then stage its immutable package
and built-in anchor before the final normal OS build. The base archive excludes
that anchor, avoiding recursive image hashes. Python/Cargo tool packages remain
separate. The phone-owned signing key is generated only by Agent on the phone.
"""
import argparse, hashlib, importlib.util, json, re, struct, sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[3]
sys.path.insert(0,str(ROOT/'tools'))
import ota_bundle, vbundle
MAX_KERNEL=32*1024*1024
MAX_INITFS=32*1024*1024
MAX_RAW=64*1024*1024
ANCHOR='etc/violet-os-inputs.sha256'
def digest(b):return hashlib.sha256(b).hexdigest()
def stage(boot,initfs,source,out):
    if not re.fullmatch('[0-9a-f]{40}',source):raise ValueError('source must be a clean recorded commit ID')
    rawboot=Path(boot).read_bytes();image=ota_bundle.fogona_image(boot)
    ksize,rsize=struct.unpack_from('<II',image,8)
    kernel=bytearray(image[4096:4096+ksize]);ramdisk=Path(initfs).read_bytes()
    if rsize:
        offset=(4096+ksize+4095)&~4095
        if ramdisk!=image[offset:offset+rsize]:raise ValueError('initfs does not match the base boot image')
        embedded=None
    else:
        embedded=kernel.find(ramdisk)
        if embedded<152 or embedded%16 or kernel.find(ramdisk,embedded+1)>=0:raise ValueError('embedded initfs does not match one exact aligned kernel span')
        if kernel[112:152]!=bytes(40):raise ValueError('embedded base has external ramdisk metadata')
    if len(kernel)>MAX_KERNEL or len(ramdisk)>MAX_INITFS:raise ValueError('input exceeds on-phone 32/32MiB bounds')
    if kernel[104:112]!=b'FGINITFS':raise ValueError('base loader does not support this initfs format')
    stamp=bytes(kernel[72:104]);kernel[72:104]=bytes(32)
    if hashlib.sha256(kernel).digest()!=stamp:raise ValueError('base kernel stamp does not verify')
    code=bytes(kernel) if embedded is None else bytes(kernel[:embedded]+kernel[embedded+len(ramdisk):])
    if ota_bundle.TEST_MARK in code:raise ValueError('USB test-prompt images are not eligible')
    if ramdisk[:4]!=b'VGZ1':raise ValueError('expected VGZ1 initfs')
    end=8+int.from_bytes(ramdisk[4:8],'little')
    if end>len(ramdisk) or any(ramdisk[end:]):raise ValueError('invalid reserved initfs span')
    import zlib
    inflater=zlib.decompressobj(31);raw=inflater.decompress(ramdisk[8:end],MAX_RAW+1)
    if len(raw)>MAX_RAW or inflater.unconsumed_tail or not inflater.eof or inflater.unused_data:raise ValueError('initfs exceeds bounds or has a malformed gzip stream')
    spec=importlib.util.spec_from_file_location('os_repack',ROOT/'tools/chatgpt-trial/os-artifact/repack.py');r=importlib.util.module_from_spec(spec);spec.loader.exec_module(r)
    files=list(r.entries(raw))
    if any(n==ANCHOR for n,_,_ in files):raise ValueError('base already contains the anchor; use the pre-anchor base archive')
    recorded=next((data.decode('ascii').strip() for n,data,_ in files if n=='etc/violet-commit'),None)
    if recorded!=source:raise ValueError('source ID does not match the base archive recorded commit')
    version=ota_bundle.image_version(code)
    kernel[112:152]=bytes(40)
    pins={'schema':1,'target':'fogona','source':source,'kernel':digest(kernel),'initfs':digest(ramdisk),'base_boot_sha256':digest(rawboot),'security_version':version,'layout':'ramdisk' if embedded is None else 'embedded'}
    if embedded is not None:pins['embedded_offset']=embedded
    encoded=json.dumps(pins,sort_keys=True,separators=(',',':')).encode();anchor=digest(encoded)
    out=Path(out);out.mkdir(parents=True,exist_ok=False);package=out/'package';package.mkdir()
    for name,data in [('template.bin',kernel),('initfs.vgz',ramdisk),('pins.json',encoded),('main.py',b'#!/bin/python3\n# Read-only OS build inputs, invoked only by the built-in Agent.\n')]:
        p=package/name;p.write_bytes(data);p.chmod(0o755 if name=='main.py' else 0o444)
    bundle=vbundle.pack_bundle(package,'main.py','caps:\n');(out/'os-inputs.vbdl').write_bytes(bundle)
    anchorfile=out/'initfs-extra'/ANCHOR;anchorfile.parent.mkdir(parents=True);anchorfile.write_text(anchor);anchorfile.chmod(0o444)
    receipt={'schema':1,'app_id':'os-inputs','role':'os-build-inputs','entry':'main.py','caps':[],'source':source,'bundle_bytes':len(bundle),'bundle_sha256':digest(bundle),'pins_sha256':anchor,'built_in_anchor':ANCHOR,'kernel_bytes':len(kernel),'initfs_bytes':len(ramdisk),'expanded_base_bytes':len(raw),'security_version':version,'signed':False,'device_access':False}
    if embedded is not None:
        # Public unsigned factory baseline: preserve every base entry and add
        # only the trusted anchor; no note or user data enters this step.
        changed=b''.join((r.entry(ANCHOR,anchor.encode())+blob) if n=='TRAILER!!!' else blob for n,_,blob in files)
        packed=zlib.compressobj(9,zlib.DEFLATED,31);gz=packed.compress(changed)+packed.flush()
        init=b'VGZ1'+struct.pack('<I',len(gz))+gz
        if len(init)>len(ramdisk):raise ValueError('trusted anchor does not fit reserved span')
        init=init.ljust(len(ramdisk),b'\0');anchored=bytearray(kernel);anchored[embedded:embedded+len(init)]=init
        (out/'anchored-baseline-Image').write_bytes(anchored)
        anchored[72:104]=hashlib.sha256(anchored).digest()
        baseline=bytearray(image);baseline[4096:4096+len(anchored)]=anchored
        (out/'anchored-baseline-boot.img').write_bytes(baseline);(out/'anchored-baseline-initfs.cpio').write_bytes(init)
        receipt['anchored_baseline_sha256']=digest(baseline);receipt['embedded_offset']=embedded;receipt['embedded_capacity']=len(ramdisk)
    (out/'receipt.json').write_text(json.dumps(receipt,indent=2)+'\n');return receipt
if __name__=='__main__':
    a=argparse.ArgumentParser(description=__doc__);a.add_argument('--boot',type=Path,required=True);a.add_argument('--initfs',type=Path,required=True);a.add_argument('--source',required=True);a.add_argument('--out',type=Path,required=True);v=a.parse_args()
    try:print(json.dumps(stage(v.boot,v.initfs,v.source,v.out),indent=2))
    except (ValueError,OSError) as e:a.exit(2,f'{e}\n')
