#!/usr/bin/env python3
"""Prepare the pinned Mesa source for the optional offline Mac compiler."""
from pathlib import Path
import argparse
p=argparse.ArgumentParser()
p.add_argument('mesa',type=Path)
a=p.parse_args()
r=a.mesa
here=Path(__file__).resolve().parent
version=(r/'VERSION').read_text().strip()
if version!='24.3.4':raise SystemExit('This experiment requires Mesa 24.3.4')
(r/'src/freedreno/ir3/violet_spirv.c').write_bytes((here/'mesa_ir3_spirv.c').read_bytes())
p=r/'src/freedreno/ir3/meson.build'
s=p.read_text()
fragment=(here/'mesa_ir3_meson.txt').read_text()
if "executable('violet_spirv'" not in s:p.write_text(s+'\n'+fragment)
p=r/'src/freedreno/meson.build'
s=p.read_text()
for dep in ('libarchive','libxml-2.0'):
 s=s.replace(f"dependency('{dep}', allow_fallback: true, required: false)",f"dependency('{dep}', allow_fallback: false, required: false)")
p.write_text(s)
p=r/'src/freedreno/ir3/ir3_disk_cache.c'
s=p.read_text();i=s.index('void\nir3_disk_cache_init');end=s.index('\n}',i)+2
s=s[:i]+'''void
ir3_disk_cache_init(struct ir3_compiler *compiler)
{
   (void)compiler; /* Offline Mac experiment: no ELF build-id or disk cache. */
}'''+s[end:]
p.write_text(s)
print('Prepared pinned Mesa offline fragment compiler; no driver or hardware changes')
