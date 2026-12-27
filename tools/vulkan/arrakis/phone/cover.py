"""Render Arrakis's title screen with its own fonts, geometry and shaders."""
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
import tempfile

here = Path(__file__).resolve().parent
root = here.parents[3]
game = here.parent / 'game'
out = root / 'build/arrakis-cover'
out.mkdir(exist_ok=True)
sys.path.insert(0, str(root / 'tools'))
import vbundle

def render(variant):
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        tmp = Path(tmp)
        # Only the export copy gets static title text. It has no input controls.
        src = tmp / 'build/source'
        sp.run([sys.executable, game / 'prepare.py', '--out', src], check=True)
        menu = src / 'menu.h'
        text = menu.read_text()
        assert text.count('"BEGIN"') == 1
        menu.write_text(text.replace('"BEGIN"', '"LOADING"'))
        text = (game / 'export.c').read_text()
        assert text.count('tick(1);\n if(strcmp') == 1
        (tmp / 'export.c').write_text(text.replace('tick(1);\n if(strcmp',
              'typeMode=COVER;typeTime=2.f;tick(1);\n if(strcmp'))
        sp.run(['clang','-O2','-ffast-math','-fwrapv','-I',root/'apps/lib/violet/include',
                '-I', game, tmp/'export.c','-o',tmp/'export'], check=True)
        sp.run([tmp/'export','cover',tmp/'frame'],check=True)
        mvk = root.parent/'VioletOS-vulkan-lab/.tools/MoltenVK/MoltenVK/dynamic/dylib/macOS/libMoltenVK.dylib'
        sp.run([root/f'build/vulkan-arrakis-renderer-{variant}/arrakis-mac',tmp/'frame'],
               env=dict(os.environ, AR_RGBA=str(tmp/'cover.bgra'), MVK_CONFIG_LOG_LEVEL='1',
                        VIOLET_VULKAN_LIBRARY=str(mvk)), check=True)
        sp.run(['rustc','--edition=2021','-O',here/'cover.rs','-o',tmp/'encode'],check=True)
        sp.run([tmp/'encode',tmp/'cover.bgra',out/'launch.idx'],check=True)

if __name__=='__main__':
    import hashlib, json
    original = root / 'build/arrakis-phone'
    meta = json.loads((original/'bundle.json').read_text())
    if meta['variant'] not in ('fast','reuse','detail') or meta['benchmark']:
        raise SystemExit('Build the interactive --fast, --reuse or --detail game first')
    render(meta['variant'])
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        tmp = Path(tmp)
        shutil.copy2(original/'main',tmp/'main')
        if vbundle.pack_bundle(tmp,'main','caps: audio-out\n') != (original/'arrakis.vbdl').read_bytes():
            raise SystemExit('Inputs changed since game build')
        shutil.copy2(out/'launch.idx',tmp/'launch.idx')
        blob = vbundle.pack_bundle(tmp,'main','caps: audio-out\n')
    meta.update(bytes=len(blob),sha256=hashlib.sha256(blob).hexdigest(),
                game_sha256=hashlib.sha256((original/'main').read_bytes()).hexdigest(),cover=True)
    (out/'arrakis.vbdl').write_bytes(blob)
    (out/'bundle.json').write_text(json.dumps(meta,indent=2)+'\n')
    print(meta)
