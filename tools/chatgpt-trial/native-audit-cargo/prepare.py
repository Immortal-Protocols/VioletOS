#!/usr/bin/env python3
"""Host staging only; never installs or operates a phone."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
SUBPROCESS = REPO/'build/native-worker/std/package/subprocess.py'
SUBPROCESS_SHA = '85d29b2bf0249f5436838298c9a60ee93508b1102e9ac43b001f8a7e7ae8f375'


def prepare(destination, proof=None):
    destination = Path(destination)
    destination.mkdir(parents=True, exist_ok=True)
    stage = destination/'package'
    if stage.exists():
        raise ValueError('Use a fresh output directory; preserving existing staging')
    stage.mkdir()
    if hashlib.sha256(SUBPROCESS.read_bytes()).hexdigest() != SUBPROCESS_SHA:
        raise ValueError('Missing or mismatched proven Python subprocess.py')
    for name in ['main.py','audit_core.py','audit_config.py','audit_bundle.py']:
        shutil.copyfile(HERE/name, stage/name)
        (stage/name).chmod(0o755 if name=='main.py' else 0o644)
    shutil.copyfile(SUBPROCESS,stage/'subprocess.py')
    (stage/'subprocess.py').chmod(0o644)
    if proof:
        proof = Path(proof)
        receipt = json.loads((proof/'receipt.json').read_text())
        program = (proof/'cargo-local-probe').read_bytes()
        if receipt.get('returncode') != 0 or hashlib.sha256(program).hexdigest() != receipt.get('output_sha256'):
            raise ValueError('Proof output does not match successful receipt')
        (stage/'cargo-proof').write_bytes(program)
        (stage/'cargo-proof').chmod(0o755)
        (stage/'cargo-proof.json').write_text(json.dumps(receipt,sort_keys=True))
        (stage/'cargo-proof.json').chmod(0o644)
    spec = importlib.util.spec_from_file_location('vbundle',REPO/'tools/vbundle.py')
    vbundle = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(vbundle)
    bundle = vbundle.pack_bundle(stage,'main.py','caps:\n')
    output = destination/'native-audit.vbdl'
    output.write_bytes(bundle)
    report = {'app_id':'native-audit', 'entry':'main.py','caps':[],
              'bundle':str(output), 'bytes':len(bundle),
              'sha256':hashlib.sha256(bundle).hexdigest(),
              'contains_installed_proof':bool(proof),
              'files':{p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(stage.iterdir())}}
    (destination/'assets.json').write_text(json.dumps(report,indent=2)+'\n')
    return report


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--out',required=True,type=Path)
    p.add_argument('--proof',type=Path,help='Optional host copy containing receipt.json and exact cargo-local-probe')
    args=p.parse_args()
    print(json.dumps(prepare(args.out,args.proof),indent=2))
