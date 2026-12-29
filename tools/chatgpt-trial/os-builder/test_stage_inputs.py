import importlib.util,json,struct,sys,tempfile,unittest
from pathlib import Path
spec=importlib.util.spec_from_file_location('stage_os_inputs',Path(__file__).with_name('stage_inputs.py'));m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
spec=importlib.util.spec_from_file_location('repack_os',m.ROOT/'tools/chatgpt-trial/os-artifact/repack.py');r=importlib.util.module_from_spec(spec);spec.loader.exec_module(r)
class Tests(unittest.TestCase):
 def fixture(self,root):
  k=bytearray(4096);k[56:60]=b'ARM\x64';k[64:72]=b'FGIMAGE1';k[104:112]=b'FGINITFS';k[256:268]=b'VIOLETSYSVER';struct.pack_into('<II',k,268,1,0xfffffffe)
  raw=r.entry('etc/kept',b'exact')+r.entry('etc/violet-commit',b'1'*40)+r.entry('TRAILER!!!',b'',0);p=r.stored_gzip(raw);a=b'VGZ1'+struct.pack('<I',len(p))+p
  parts,_=r.build(k,a,{'kernel':r.sha(k),'initfs':r.sha(a)});boot=b''.join(parts)
  n,rd=struct.unpack_from('<II',boot,8);at=(4096+n+4095)&~4095
  b=root/'base.img';f=root/'base.vgz';b.write_bytes(boot);f.write_bytes(boot[at:at+rd]);return b,f
 def test_exact_kit_and_anchor_have_separate_identity(self):
  with tempfile.TemporaryDirectory() as t:
   d=Path(t);b,f=self.fixture(d);out=d/'kit';receipt=m.stage(b,f,'1'*40,out)
   self.assertEqual((out/'package/main.py').stat().st_mode & 0o777,0o755);pins=(out/'package/pins.json').read_bytes();self.assertEqual(receipt['pins_sha256'],m.digest(pins));self.assertEqual((out/'initfs-extra'/m.ANCHOR).read_text(),m.digest(pins));self.assertEqual(receipt['bundle_sha256'],m.digest((out/'os-inputs.vbdl').read_bytes()));self.assertLess(receipt['kernel_bytes'],m.MAX_KERNEL);self.assertLess(receipt['initfs_bytes'],m.MAX_INITFS)
   with self.assertRaises(FileExistsError):m.stage(b,f,'1'*40,out)
 def test_embedded_reserved_span_and_anchor_baseline(self):
  with tempfile.TemporaryDirectory() as t:
   d=Path(t);b,f=self.fixture(d);boot=b.read_bytes();size=struct.unpack_from('<I',boot,8)[0];k=bytearray(boot[4096:4096+size]);k[72:104]=bytes(32);k[112:152]=bytes(40)
   data=f.read_bytes().ljust(4096,b'\0');offset=len(k);k+=data;k[72:104]=bytes.fromhex(m.digest(k));header=bytearray(boot[:4096]);struct.pack_into('<II',header,8,len(k),0);b.write_bytes(header+k);f.write_bytes(data)
   out=d/'embedded';result=m.stage(b,f,'1'*40,out);self.assertEqual(result['embedded_offset'],offset);self.assertEqual(result['embedded_capacity'],4096)
   image=m.ota_bundle.fogona_image(out/'anchored-baseline-boot.img');self.assertEqual(struct.unpack_from('<I',image,12)[0],0)
   start=4096+offset;vgz=image[start:start+4096];n=struct.unpack_from('<I',vgz,4)[0];import zlib
   entries={n:data for n,data,_ in r.entries(zlib.decompress(vgz[8:8+n],31))};self.assertEqual(entries[m.ANCHOR].decode(),result['pins_sha256']);self.assertEqual(entries['etc/kept'],b'exact')
 def test_reservation_is_bounded_and_never_overwrites(self):
  spec=importlib.util.spec_from_file_location('reserve_os',Path(__file__).with_name('reserve_initfs.py'));v=importlib.util.module_from_spec(spec);spec.loader.exec_module(v)
  with tempfile.TemporaryDirectory() as t:
   d=Path(t);_,f=self.fixture(d);o=d/'reserved';n=v.reserve(f,o,2);self.assertEqual(n,3*1024*1024);self.assertTrue(o.read_bytes().startswith(f.read_bytes()))
   with self.assertRaises(FileExistsError):v.reserve(f,o,2)
   with self.assertRaises(ValueError):v.reserve(f,d/'bad',100)
 def test_bad_source_ramdisk_stamp_and_test_images_refused(self):
  with tempfile.TemporaryDirectory() as t:
   d=Path(t);b,f=self.fixture(d)
   with self.assertRaises(ValueError):m.stage(b,f,'dirty+source',d/'bad')
   f.write_bytes(f.read_bytes()+b'corrupt')
   with self.assertRaises(ValueError):m.stage(b,f,'1'*40,d/'bad')
   b,f=self.fixture(d);x=bytearray(b.read_bytes());x[4096+300]^=1;b.write_bytes(x)
   with self.assertRaises(ValueError):m.stage(b,f,'1'*40,d/'bad')
if __name__=='__main__':unittest.main()
