"""Host checks for the trusted capture contract, without GPU submission."""
import importlib.util,tempfile,unittest
from pathlib import Path
spec=importlib.util.spec_from_file_location('capture',Path(__file__).with_name('capture.py'))
capture=importlib.util.module_from_spec(spec);spec.loader.exec_module(capture)
class CaptureTests(unittest.TestCase):
 def setUp(self):
  self.tmp=tempfile.TemporaryDirectory();self.addCleanup(self.tmp.cleanup);self.path=Path(self.tmp.name)
  for base,size in ((0xf1100000,4096),(0xf2c00000,8192)):(self.path/f'{base:x}.bin').write_bytes(bytes(size))
  self.log='BO f1100000 4096 2 pipeline_suballoc\nBO f2c00000 8192 0 trusted-data\nIB f2c00000 0 4\nMUTABLE vertices f2c00010 64\nREADBACK f2c01000 64\n'
 def test_records_bounds_and_pitch(self):
  d=capture.metadata(capture.load_record(),self.path,self.log,4,4)
  self.assertEqual(d['reserved'],12288);self.assertEqual(d['readback']['row_pitch'],16)
  self.assertEqual(d['mutable_ranges'][0]['offset'],16)
 def test_rejects_size_bad_mutable_and_code(self):
  for before,after in [('READBACK f2c01000 64','READBACK f2c01000 128'),('MUTABLE vertices f2c00010 64','MUTABLE vertices f2c01ff0 64'),('MUTABLE vertices f2c00010 64','MUTABLE vertices f1100000 64')]:
   with self.assertRaises(ValueError):capture.metadata(capture.load_record(),self.path,self.log.replace(before,after),4,4)
if __name__=='__main__':unittest.main()
