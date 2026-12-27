"""Read-only CP sampler, publication, development guards and USB snapshot tests."""
from pathlib import Path
import importlib.util,os,subprocess,tempfile,unittest,sys
from unittest.mock import patch
HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[1]

def block(text,needle):
 a=text.index(needle);b=text.index('{',a);n=1;c=b+1
 while n:n+=(text[c]=='{')-(text[c]=='}');c+=1
 return text[a:c]

class RateTests(unittest.TestCase):
 def test_development_build_guard_before_hardware_inputs(self):
  spec=importlib.util.spec_from_file_location('rate_board_build',HERE/'build.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
  for release,play in [('1','1'),('0','0'),('','1')]:
   with patch.dict(os.environ,{'VIOLET_RELEASE':release,'VIOLET_TURNIP_PLAY':play,'VIOLET_GPU_RATE_DIAG':'1','VIOLET_TURNIP_QUALIFY':'0','VIOLET_GPU_CHECK_STAGING':'0'}):
    with self.assertRaises(SystemExit):m.build(Path('/unused'),gpu_firmware=Path('/unused'))
  class ReachedHardwareInput(Exception):pass
  with patch.dict(os.environ,{'VIOLET_RELEASE':'0','VIOLET_TURNIP_PLAY':'1','VIOLET_GPU_RATE_DIAG':'1','VIOLET_TURNIP_QUALIFY':'0','VIOLET_GPU_CHECK_STAGING':'0','VIOLET_TEST_USB_PROMPTS':'0','VIOLET_FOGONA_USB_HOST':'0'}):
   with patch.object(m,'require_touch',side_effect=ReachedHardwareInput):
    with self.assertRaises(ReachedHardwareInput):m.build(Path('/unused'),gpu_firmware=Path('/unused'))

 def test_real_publication_has_no_hardware_write_edge(self):
  source=block((HERE/'gpu_mesh.rs').read_text(),'mod rate_diag {')
  source=source.replace('mod rate_diag {','mod rate_diag {',1)
  harness=r'''
#![allow(dead_code,unused_unsafe,non_upper_case_globals)]
use std::cell::RefCell;
#[path="RATE_PATH"]mod gpu_rate;
const HANDOFF_PA:u32=0xf103f000;
const ticks_per_ms:u32=19200;
thread_local!{static WORDS:RefCell<[u32;1024]>=const{RefCell::new([0xfeedface;1024])};static SAMPLE:RefCell<(u64,u32)>=const{RefCell::new((0,0))};}
fn mmio_r32(r:usize)->u32{SAMPLE.with(|s|{let(c,_)=*s.borrow();match r{gpu_rate::LOW=>c as u32,gpu_rate::HIGH=>(c>>32)as u32,gpu_rate::SELECT=>0,gpu_rate::CONTROL=>1,_=>panic!("not an approved read")}})}
fn ticks()->u32{SAMPLE.with(|s|s.borrow().1)}
fn dram_w32_raw(pa:u32,v:u32){assert!(pa>=HANDOFF_PA+0x300&&pa<HANDOFF_PA+0x330);assert_eq!(pa&3,0);WORDS.with(|s|s.borrow_mut()[((pa-HANDOFF_PA)/4)as usize]=v);}
fn dram_w32(pa:u32,v:u32){dram_w32_raw(pa,v)}fn dsb_sy(){}
PUBLISHER
#[test]fn publication_clears_stale_rate_and_keeps_handoff_bounds(){
 rate_diag::begin(19);WORDS.with(|s|{let s=s.borrow();assert_eq!(s[0x308/4],2);assert_eq!(s[0x320/4],0);assert_eq!(s[0x2fc/4],0xfeedface);assert_eq!(s[0x330/4],0xfeedface)});
 SAMPLE.with(|s|*s.borrow_mut()=(100,100));let a=rate_diag::sample();SAMPLE.with(|s|*s.borrow_mut()=(3200100,192100));let b=rate_diag::sample();rate_diag::finish(19,a,b,19200);
 WORDS.with(|s|{let s=s.borrow();assert_eq!(s[0x300/4]&1,0);assert_eq!(s[0x304/4],gpu_rate::MAGIC);assert_eq!(s[0x308/4],1);assert_eq!(s[0x30c/4],19);assert_eq!(s[0x320/4],320000);assert_eq!(s[0x324/4],1)});
 rate_diag::abort(20);WORDS.with(|s|{let s=s.borrow();assert_eq!(s[0x308/4],9);assert_eq!(s[0x320/4],0);assert_eq!(s[0x328/4],1)});
 rate_diag::begin(21);let a=gpu_rate::Sample{cycles:100,ticks:100};rate_diag::finish(21,Ok(a),Ok(a),19200);WORDS.with(|s|{let s=s.borrow();assert_eq!(s[0x308/4],gpu_rate::Error::Timer as u32);assert_eq!(s[0x320/4],0);assert_eq!(s[0x328/4],2)});
}
'''.replace('RATE_PATH',str(HERE/'gpu_rate.rs')).replace('PUBLISHER',source)
  # The actual module has no selector/clock write API: only handoff stores exist.
  self.assertNotIn('mmio_w',source);self.assertIn('d::sample(mmio_r32',source)
  sys.path.insert(0,str(ROOT/'tools'))
  from run_unit_tests import resolve_rustc
  rustc=resolve_rustc()
  with tempfile.TemporaryDirectory()as tmp:
   p=Path(tmp);(p/'test.rs').write_text(harness);subprocess.run([rustc,'--test',p/'test.rs','-o',p/'test'],check=True);subprocess.run([p/'test'],check=True)

 def test_actual_usb_seqlock_is_bounded_and_fail_closed(self):
  text=(HERE/'fogona_supervisor.h').read_text();helper=block(text,'static bool fg_gpu_rate_snapshot(')
  self.assertIn('if (glass && fg_gpu_rate_snapshot(',text)
  # Fake only volatile handoff reads, enabling deterministic concurrent-publication cases.
  helper=helper.replace('src[0]','edge(src,0)').replace('src[i]','edge(src,i)')
  c=r'''
#include <stdint.h>
#include <stdbool.h>
#include <assert.h>
#include <string.h>
static unsigned calls,mode;
static uint32_t edge(const volatile uint32_t*p,unsigned i){calls++;assert(i<12);if(mode&&i==0)return calls*2;return p[i];}
HELPER
int main(void){uint32_t src[12]={2,0x43505231,1,17,0,0,123,19200,320000,1,0,0},out[12];
 assert(fg_gpu_rate_snapshot(src,out));assert(!memcmp(src,out,sizeof src));
 for(unsigned n=0;n<3;n++){src[0]=n;calls=0;if(n==2)src[1]=0;assert(!fg_gpu_rate_snapshot(src,out));assert(calls<=56);for(unsigned i=0;i<12;i++)assert(!out[i]);}
 src[0]=2;src[1]=0x43505231;mode=1;calls=0;assert(!fg_gpu_rate_snapshot(src,out));assert(calls==56);for(unsigned i=0;i<12;i++)assert(!out[i]);
}
'''.replace('HELPER',helper)
  with tempfile.TemporaryDirectory()as tmp:
   p=Path(tmp);(p/'test.c').write_text(c);subprocess.run([os.environ.get('CC') or 'cc','-O2','-fsanitize=address,undefined',p/'test.c','-o',p/'test'],check=True);subprocess.run([p/'test'],check=True)

if __name__=='__main__':unittest.main()
