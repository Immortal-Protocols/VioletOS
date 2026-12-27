"""Host test of real development GPU meter; no device access."""
from pathlib import Path
import subprocess, tempfile, sys, unittest
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools'))
from run_unit_tests import resolve_rustc

class MeterTests(unittest.TestCase):
 def test_condition_counts_timing_wrap_and_publication_bounds(self):
  source = r'''
#![allow(dead_code,unused_unsafe,non_upper_case_globals)]
use std::cell::RefCell;
const HANDOFF_PA:u32=0xf103f000;const GPU_IRQ_BADGE:u32=1<<24;const ticks_per_ms:u32=19200;
mod gpu_rate{pub const OFFSET:u32=0x300;pub const WORDS:usize=12;}
#[path="METER"]mod meter;
thread_local!{static CLOCK:RefCell<u32>=const{RefCell::new(0)};static EDGE:RefCell<(u32,u32)>=const{RefCell::new((0,0))};static MEM:RefCell<[u32;1024]>=const{RefCell::new([0xfeedface;1024])};}
fn ticks()->u32{CLOCK.with(|c|*c.borrow())}
fn worker_wait_badge(cap:u32)->u32{assert_eq!(cap,3);EDGE.with(|e|{let(dt,b)=*e.borrow();CLOCK.with(|c|{let old=*c.borrow();*c.borrow_mut()=old.wrapping_add(dt)});b})}
fn dram_w32_raw(pa:u32,v:u32){assert!(pa>=HANDOFF_PA+0x340&&pa<HANDOFF_PA+0x3c8);assert_eq!(pa&3,0);MEM.with(|m|m.borrow_mut()[((pa-HANDOFF_PA)/4)as usize]=v)}
fn dram_w32(pa:u32,v:u32){dram_w32_raw(pa,v)}fn dsb_sy(){}
#[test]fn all_conditions_stay_separate_and_publish_as_one_snapshot(){
 CLOCK.with(|c|*c.borrow_mut()=u32::MAX-10);let started=meter::start();
 for condition in 0..6{let badge=if condition==0{GPU_IRQ_BADGE}else if condition==5{GPU_IRQ_BADGE|(1<<25)}else{1<<25};EDGE.with(|e|*e.borrow_mut()=(condition as u32+1,badge));assert_eq!(meter::wait(3,condition),badge)}
 meter::finish(started,true,false);
 MEM.with(|m|{let m=m.borrow();let b=0x340/4;assert_eq!(m[b],2);assert_eq!(&m[b+1..b+10],&[1,21,21,6,2,5,21,0,19200]);for c in 0..6{assert_eq!(&m[b+10+c*4..b+14+c*4],&[1,c as u32+1,u32::from(c==0||c==5),u32::from(c!=0)])}assert_eq!(m[b-1],0xfeedface);assert_eq!(m[0x3c8/4],0xfeedface)});
 // A mesh draw answered at the kick: one call and one draw, when it retires.
 // A poll served meanwhile is a call of its own and publishes nothing.
 CLOCK.with(|c|*c.borrow_mut()=100);let poll=meter::start();CLOCK.with(|c|*c.borrow_mut()=105);meter::finish(poll,false,false);
 MEM.with(|m|assert_eq!(m.borrow()[0x340/4],2));
 meter::flight(500,400,[3,1,2]);
 MEM.with(|m|{let m=m.borrow();let b=0x340/4;assert_eq!(m[b],4);assert_eq!(&m[b+1..b+10],&[3,526,421,9,3,7,521,0,19200]);assert_eq!(&m[b+10..b+18],&[4,401,2,2,1,2,0,1]);assert_eq!(m[0x3c8/4],0xfeedface)});
}
'''.replace('METER',str(ROOT/'targets/moto-g-play-2024/gpu_meter.rs'))
  with tempfile.TemporaryDirectory() as tmp:
   p=Path(tmp);(p/'t.rs').write_text(source);subprocess.run([resolve_rustc(),'--edition=2021','--test',p/'t.rs','-o',p/'t'],check=True);subprocess.run([p/'t'],check=True)
if __name__=='__main__': unittest.main()
