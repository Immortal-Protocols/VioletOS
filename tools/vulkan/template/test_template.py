import copy
import importlib.util
from pathlib import Path
import struct
import tempfile
import unittest

spec=importlib.util.spec_from_file_location('template_capture',Path(__file__).with_name('capture.py'))
capture=importlib.util.module_from_spec(spec);spec.loader.exec_module(capture)

class RelocationTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name);self.pa=0xf2ca8000
        self.pushes={'zero':bytes(64).hex(),'sentinel':struct.pack('<16f',*range(1001,1017)).hex(),'game':struct.pack('<16f',192,384,1,*range(13)).hex()}
        base=bytearray(1024);struct.pack_into('<4I',base,16,0x70b60013,0x04384000,0,0)
        self.images=[]
        for mode in ('zero','sentinel','game'):
            directory=self.root/mode;directory.mkdir();b=bytearray(base);b[32:96]=bytes.fromhex(self.pushes[mode]);(directory/f'{self.pa:x}.bin').write_bytes(b)
            self.images.append({'buffers':{self.pa:{'size':1024,'flags':131,'name':'draw sub cs'}},'commands':[{'base':self.pa,'offset':0,'bytes':1024}],'readback':{'base':0xf2c58000,'bytes':192*384*4}})
    def identify(self):
        return capture.identify(*(self.root/m for m in ('zero','sentinel','game')),self.images,self.pushes)
    def test_all_sixteen_constants_match_and_no_other_bytes_change(self):
        self.assertEqual(self.identify()[0]['address'],self.pa+32)
    def test_changed_nonconstant_data_is_rejected(self):
        p=self.root/'game'/f'{self.pa:x}.bin';b=bytearray(p.read_bytes());b[100]=1;p.write_bytes(b)
        with self.assertRaisesRegex(ValueError,'non-push changes'):self.identify()
    def test_packet_header_change_is_rejected(self):
        for mode in ('zero','sentinel','game'):
            p=self.root/mode/f'{self.pa:x}.bin';b=bytearray(p.read_bytes());b[16]=0;p.write_bytes(b)
        with self.assertRaisesRegex(ValueError,'reviewed immediate'):self.identify()
    def test_code_as_patch_destination_is_rejected(self):
        for image in self.images:image['buffers'][self.pa]['name']='pipeline_suballoc'
        with self.assertRaisesRegex(ValueError,'reviewed immediate'):self.identify()
    def test_different_primary_ib_is_rejected(self):
        self.images[2]['commands'][0]['bytes']=512
        with self.assertRaisesRegex(ValueError,'shape changed'):self.identify()
    def test_duplicate_sentinel_words_are_rejected(self):
        self.pushes['sentinel']=struct.pack('<16f',*[1001]*16).hex()
        with self.assertRaisesRegex(ValueError,'uniquely'):self.identify()

if __name__=='__main__':unittest.main()
