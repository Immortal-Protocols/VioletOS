"""Fetch pinned LLVM runtime sources into this task's build directory."""
from pathlib import Path
import hashlib,json,tarfile,urllib.request
ROOT=Path(__file__).resolve().parents[3];base=ROOT/'build/vulkan-cross/runtime';base.mkdir(parents=True,exist_ok=True);record=json.loads(Path(__file__).with_name('runtime-sources.json').read_text());v=record['version']
for filename,digest in record['archives'].items():
 name=filename.split('.')[0];archive=base/filename
 if not archive.exists():urllib.request.urlretrieve(f'https://github.com/llvm/llvm-project/releases/download/llvmorg-{v}/{name}-{v}.src.tar.xz',archive)
 if hashlib.sha256(archive.read_bytes()).hexdigest()!=digest:raise SystemExit(f'Digest mismatch {filename}')
 dest=base/name
 if dest.exists():continue
 dest.mkdir()
 with tarfile.open(archive) as t:
  for member in t.getmembers():
   parts=Path(member.name).parts
   if len(parts)<2:continue
   relative=Path(*parts[1:])
   if relative.is_absolute() or '..' in relative.parts:raise SystemExit('Unsafe source archive member')
   if name=='llvm' and relative.parts[0]!='cmake':continue
   if member.issym() or member.islnk():
    target=Path(member.linkname)
    if target.is_absolute() or '..' in target.parts:raise SystemExit('Unsafe source archive link')
   member.name=str(relative);t.extract(member,dest)
print('Pinned LLVM runtime sources prepared')
