import gzip,struct,sys,unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).parent))
from build_initfs import reserve_compressed_initfs
class Tests(unittest.TestCase):
 def blob(self):
  packed=gzip.compress(b'public initfs fixture',mtime=0)
  return b'VGZ1'+struct.pack('<I',len(packed))+packed
 def test_default_unchanged_and_reserved_bytes_preserve_exact_archive(self):
  b=self.blob();self.assertEqual(reserve_compressed_initfs(b),b)
  r=reserve_compressed_initfs(b,2);self.assertEqual(len(r),3*1024*1024);self.assertEqual(r[:len(b)],b);self.assertFalse(any(r[len(b):]));n=struct.unpack_from('<I',r,4)[0];self.assertEqual(gzip.decompress(r[8:8+n]),b'public initfs fixture')
 def test_unknown_plain_truncated_and_oversize_refused(self):
  for b,n in [(self.blob(),3),(b'070701',1),(self.blob()[:-1],1)]:
   with self.assertRaises(ValueError):reserve_compressed_initfs(b,n)
  n=31*1024*1024;b=b'VGZ1'+struct.pack('<I',n)+bytes(n)
  with self.assertRaises(ValueError):reserve_compressed_initfs(b,4)
if __name__=='__main__':unittest.main()
