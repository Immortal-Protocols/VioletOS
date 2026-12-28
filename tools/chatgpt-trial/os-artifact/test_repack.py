import unittest,sys,struct,zlib
from pathlib import Path
sys.path.insert(0,str(Path(__file__).parent));import repack as r
class Tests(unittest.TestCase):
 def fixture(self):
  k=bytearray(4096);k[56:60]=b'ARM\x64';k[64:72]=b'FGIMAGE1';k[104:112]=b'FGINITFS'
  raw=r.entry('etc',b'',0o40755)+r.entry('etc/kept',b'keep exact')+r.entry('TRAILER!!!',b'',0)
  p=r.stored_gzip(raw);a=b'VGZ1'+struct.pack('<I',len(p))+p
  return bytes(k),a,{'kernel':r.sha(k),'initfs':r.sha(a)}
 def test_new_note_preserves_every_other_file_and_hashes_image(self):
  k,a,p=self.fixture();parts,receipt=r.build(k,a,p);image=b''.join(parts)
  self.assertEqual(receipt['sha256'],r.sha(image));self.assertFalse(receipt['applied']);self.assertFalse(receipt['signed'])
  ks,rs=struct.unpack_from('<II',image,8);newk=image[4096:4096+ks];ram=image[4096+ks:4096+ks+rs]
  self.assertEqual(newk[120:152],bytes.fromhex(r.sha(ram)))
  zeroed=newk[:72]+bytes(32)+newk[104:];self.assertEqual(newk[72:104],bytes.fromhex(r.sha(zeroed)))
  entries={n:d for n,d,_ in r.entries(zlib.decompress(ram[8:],31))};self.assertEqual(entries['etc/kept'],b'keep exact');self.assertIn(r.NOTE,entries)
 def test_bad_input_and_duplicate_entries_rejected(self):
  k,a,p=self.fixture()
  with self.assertRaises(ValueError):r.build(k+b'x',a,p)
  with self.assertRaises(ValueError):list(r.entries(r.entry('x',b'a')+r.entry('x',b'b')+r.entry('TRAILER!!!',b'',0)))
if __name__=='__main__':unittest.main()
