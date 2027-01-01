#!/usr/bin/env python3
"""Stage a pinned capless Violet SDK using exact matching Rust1.98.0 inputs."""
from pathlib import Path
import argparse,hashlib,json,os,shutil,subprocess,sys
ROOT=Path(__file__).resolve().parents[3]
def main():
 p=argparse.ArgumentParser();p.add_argument('--rustc-root',type=Path,required=True);p.add_argument('--cargo',type=Path,required=True);p.add_argument('--cc',type=Path,required=True);p.add_argument('--out',type=Path,required=True);a=p.parse_args();out=a.out.resolve();tc=a.rustc_root.resolve()
 if (out/'package').exists():raise ValueError('Use fresh output; preserving previous package')
 version=subprocess.check_output([str(tc/'bin/rustc'),'--version'],text=True).strip()
 if not version.startswith('rustc 1.98.0 '):raise ValueError('SDK must match phone Rust1.98.0 exactly')
 env=os.environ.copy();env.update(RUSTC=str(tc/'bin/rustc'),CARGO_TARGET_DIR=str(out/'target'),CC_aarch64_unknown_linux_musl=str(a.cc.resolve()))
 env['CARGO_PROFILE_RELEASE_LTO']='false'
 env['RUSTFLAGS']=' '.join('--remap-path-prefix='+str(s)+'='+d for s,d in [(ROOT,'/violet'),(Path.home()/'.cargo/registry','/registry'),(out,'/violet-sdk-build')])
 subprocess.run([str(a.cargo.resolve()),'build','--manifest-path',str(ROOT/'apps/Cargo.toml'),'-p','violet','--target','aarch64-unknown-linux-musl','--release','--offline','--locked'],env=env,check=True)
 stage=out/'package';(stage/'lib').mkdir(parents=True);files={}
 for f in sorted((out/'target/aarch64-unknown-linux-musl/release/deps').glob('*.rlib')):
  d=stage/'lib'/f.name;shutil.copyfile(f,d);files[str(d.relative_to(stage))]=hashlib.sha256(d.read_bytes()).hexdigest()
 pins={'schema':1,'target':'aarch64-unknown-linux-musl','rustc':'1.98.0','files':files,'lto':False,'violet_source_tree':subprocess.check_output(['git','rev-parse','HEAD:apps/lib/violet'],cwd=ROOT,text=True).strip(),'cargo_lock_sha256':hashlib.sha256((ROOT/'apps/Cargo.lock').read_bytes()).hexdigest()}
 (stage/'pins.json').write_text(json.dumps(pins,sort_keys=True,indent=2)+'\n');(stage/'main.py').write_text("#!/bin/python3\nimport json,violet\np=json.loads(open('/apps/violet-sdk/pins.json').read())\ns=violet.Screen();s.fill(violet.rgb(18,28,38));s.header('Violet SDK')\ns.text(28,240,'Game build libraries',size=40)\ns.text(28,330,'Rust '+p['rustc'],size=30)\ns.text(28,395,str(len(p['files']))+' installed library files',size=27)\ns.text(28,490,'Used by Violet to build Rust games.',size=24)\ns.show()\nfor e in violet.events():pass\n");(stage/'main.py').chmod(0o755)
 sys.path.insert(0,str(ROOT/'tools'));import vbundle
 raw=vbundle.pack_bundle(stage,'main.py','caps:\n');bundle=out/'violet-sdk.vbdl';bundle.write_bytes(raw);receipt={'package':'violet-sdk','path':str(bundle),'bytes':len(raw),'sha256':hashlib.sha256(raw).hexdigest()};(out/'receipt.json').write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt))
if __name__=='__main__':main()
