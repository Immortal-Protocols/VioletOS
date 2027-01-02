"""Blocking GPU wait hardware edge and timer-alias tests; never accesses a device."""
from pathlib import Path
import os,subprocess,tempfile,sys,unittest
HERE=Path(__file__).resolve().parent;ROOT=HERE.parents[1]
def block(s,key):
 a=s.index(key);b=s.index('{',a);n=1;c=b+1
 while n:n+=(s[c]=='{')-(s[c]=='}');c+=1
 return s[a:c]
class WaitTests(unittest.TestCase):
 def test_shipped_hardware_bridge_blocks_irq_timer_faults_and_idle(self):
  s=(HERE/'gpu.rs').read_text();flight=block(s[s.index('/// What the draw in flight (gpu_mesh.rs) asks'):],'impl Gpu {');bridge=s[s.index('#[derive(Clone, Copy)]\nenum WaitCondition'):]
  methods='\n'.join(block(s,'    fn '+n+'(')for n in ['wait_condition','poll_rb_idle_ms','wait_ring_dwords','wait_fence_blocking','wait_tlb_idle','recovery_delay_us'])
  text=r'''
#![allow(dead_code,unused_unsafe,non_upper_case_globals)]
use std::cell::RefCell;
#[path="WAIT_PATH"]mod gpu_wait;#[path="FLIGHT_PATH"]mod gpu_flight;#[path="PROTO_PATH"]mod proto;
mod gpu_lifetime{pub fn current()->u32{5}}
const GPU_SLOT_OPEN_WAKE:u32=4;
const GPU_SLOT_NOTE:u32=3;const GPU_IRQ_BADGE:u32=1<<24;const TK_LIVE:u32=0x314b4954;const ticks_per_ms:u32=1000;
const A6XX_CP_RB_RPTR:usize=1;const A6XX_RBBM_STATUS:usize=2;const A6XX_RBBM_INT_0_STATUS:usize=3;const RBBM_INT_ERR_MASK:u32=4;const RB_MASK:u32=1023;const FENCE_TS_PA:u32=0xf1028040;
struct H{now:u32,ready:u32,fault:u32,irq:bool,live:bool,armed:u32,waits:u32,acks:u32,fsr:u32,fence:Option<u32>,signals:u32}
thread_local!{static HW:RefCell<H>=const{RefCell::new(H{now:0,ready:3500,fault:u32::MAX,irq:true,live:true,armed:0,waits:0,acks:0,fsr:0,fence:None,signals:0})};}
fn reset(irq:bool,ready:u32){HW.with(|h|*h.borrow_mut()=H{now:0,ready,fault:u32::MAX,irq,live:true,armed:0,waits:0,acks:0,fsr:0,fence:None,signals:0})}
fn ticks()->u32{HW.with(|h|h.borrow().now)}
fn timekeeper_live()->u32{HW.with(|h|if h.borrow().live{TK_LIVE}else{0})}
fn timekeeper_arm_ticks(t:u32){HW.with(|h|h.borrow_mut().armed=t)}
fn worker_signal(cap:u32){assert_eq!(cap,4);HW.with(|h|h.borrow_mut().signals+=1)}
fn worker_wait_badge(cap:u32)->u32{assert_eq!(cap,3);HW.with(|h|{let mut h=h.borrow_mut();assert!(h.armed>0);h.waits+=1;let due=h.ready.min(h.fault);let target=h.now+h.armed;if h.irq&&due>h.now&&due<=target{h.now=due;GPU_IRQ_BADGE}else{h.now=target;1<<25}})}
fn mmio_r32(r:usize)->u32{HW.with(|h|{let h=h.borrow();match r{A6XX_CP_RB_RPTR=>if h.now>=h.ready{7}else{0},A6XX_RBBM_STATUS=>if h.now>=h.ready{0}else{2},A6XX_RBBM_INT_0_STATUS=>if h.now>=h.fault{4}else{0},99=>(h.now>=h.ready)as u32,_=>panic!("unexpected register")}})}
fn mmio_byte_r32(r:usize)->u32{assert_eq!(r,88);HW.with(|h|(h.borrow().now<h.borrow().ready)as u32)}
fn dram_r32(pa:u32)->u32{assert_eq!(pa,FENCE_TS_PA);HW.with(|h|{let h=h.borrow();h.fence.unwrap_or((h.now>=h.ready)as u32)})}
struct Recovery{active:bool}struct Gpu{ready:bool,wptr:u32,err_masked:u32,flight:Option<()>,recovery:Recovery}
impl Gpu{METHODS
 fn rb_free_dwords(&self)->u32{HW.with(|h|if h.borrow().now>=h.borrow().ready{1024}else{0})}
 fn smmu_fsr(&mut self)->u32{HW.with(|h|h.borrow().fsr)}
 fn on_irq(&mut self)->u32{HW.with(|h|h.borrow_mut().acks+=1);let s=mmio_r32(A6XX_RBBM_INT_0_STATUS);self.err_masked|=s; s}
}
BRIDGE
FLIGHT
#[test]fn real_bridge_honors_irq_and_bounded_lost_irq(){for irq in [false,true]{reset(irq,3500);let mut g=gpu();assert!(g.wait_fence_blocking(1,10,true));HW.with(|h|{let h=h.borrow();assert_eq!(h.now,if irq{3500}else{10000});assert_eq!(h.waits,1);assert_eq!(h.armed,0);assert_eq!(h.acks,u32::from(irq))})}}
#[test]fn lost_irq_checked_within_one_frame_and_absolute_timeout_preserved(){reset(false,3500);let mut g=gpu();assert!(g.wait_fence_blocking(1,500,true));HW.with(|h|{let h=h.borrow();assert_eq!(h.now,16000);assert_eq!(h.waits,1)});reset(false,u32::MAX);assert!(!g.wait_fence_blocking(1,50,true));HW.with(|h|{let h=h.borrow();assert_eq!(h.now,50000);assert_eq!(h.waits,4)})}
#[test]fn no_fence_times_out_and_no_timer_refuses_without_wait(){reset(false,u32::MAX);let mut g=gpu();assert!(!g.wait_fence_blocking(1,10,true));HW.with(|h|assert_eq!(h.borrow().now,10000));reset(false,3500);HW.with(|h|h.borrow_mut().live=false);assert!(!g.wait_fence_blocking(1,10,true));HW.with(|h|assert_eq!(h.borrow().waits,0));}
#[test]fn ring_idle_tlb_and_recovery_polls_sleep(){for which in 0..5{reset(false,2500);let mut g=gpu();assert!(match which{0=>g.wait_ring_dwords(64),1=>g.poll_rb_idle_ms(10),2=>g.wait_tlb_idle(88),3=>g.wait_condition(WaitCondition::Register(99,true),10),_=>g.recovery_delay_us(100)});HW.with(|h|assert!(h.borrow().waits>0));}}
#[test]fn tlb_sub_ms_timer_keeps_barrier_condition_and_timeout(){reset(false,250);let mut g=gpu();assert!(g.wait_tlb_idle(88));HW.with(|h|{let h=h.borrow();assert_eq!(h.now,300);assert_eq!(h.waits,3)});reset(false,u32::MAX);assert!(!g.wait_tlb_idle(88));HW.with(|h|{let h=h.borrow();assert_eq!(h.now,10000);assert_eq!(h.waits,100)})}
#[test]fn interrupt_fault_never_reports_completion(){reset(true,3500);HW.with(|h|h.borrow_mut().fault=2000);let mut g=gpu();assert!(!g.wait_fence_blocking(1,10,true));HW.with(|h|assert_eq!(h.borrow().now,2000));}
fn gpu()->Gpu{Gpu{ready:true,wptr:7,err_masked:0,flight:Some(()),recovery:Recovery{active:false}}}
fn set(f:impl FnOnce(&mut H)){HW.with(|h|f(&mut h.borrow_mut()))}
/// One look, no wait: this draw's fence exactly, a ring read to its end on an idle GPU, and any fault.
#[test]fn a_look_at_the_draw_in_flight_is_exact_and_never_waits(){
 reset(true,3500);let mut g=gpu();
 let s=g.flight_seen(1);assert_eq!((s.generation,s.fault,s.fence,s.idle),(5,false,false,false));
 set(|h|h.fence=Some(1));let s=g.flight_seen(1);assert_eq!((s.fence,s.idle),(true,false),"the fence is written before the ring idles");
 set(|h|{h.now=3500;h.fence=Some(1)});let s=g.flight_seen(1);assert_eq!((s.fault,s.fence,s.idle),(false,true,true));
 for other in [0,2,u32::MAX]{set(|h|h.fence=Some(other));let s=g.flight_seen(1);assert!(!s.fence&&s.idle&&!s.fault,"fence {other} is not draw 1's")}
 g.wptr=8;assert!(!g.flight_seen(1).idle,"commands are left in the ring");
 HW.with(|h|{let h=h.borrow();assert_eq!((h.waits,h.armed,h.acks,h.signals),(0,0,0,0))});
}
#[test]fn a_fault_beside_the_written_fence_is_seen(){
 for how in 0..4{reset(true,0);let mut g=gpu();set(|h|h.fence=Some(1));assert!(!g.flight_seen(1).fault);
  match how{0=>set(|h|h.fsr=2),1=>set(|h|h.fault=0),2=>g.err_masked=4,_=>g.ready=false}
  let s=g.flight_seen(1);assert!(s.fault&&s.fence,"{how}")}
}
#[test]fn the_flights_timer_wait_and_signal_use_their_own_slots(){
 reset(true,3500);let mut g=gpu();
 assert!(g.flight_timer(4000));assert_eq!(g.flight_wait(),GPU_IRQ_BADGE);HW.with(|h|{let h=h.borrow();assert_eq!((h.now,h.armed,h.acks),(3500,4000,1))});
 reset(false,3500);assert!(g.flight_timer(500));assert_eq!(g.flight_wait(),1<<25);HW.with(|h|{let h=h.borrow();assert_eq!((h.now,h.acks),(500,0),"a timer wake acknowledges nothing")});
 assert!(g.flight_timer(0));HW.with(|h|assert_eq!(h.borrow().armed,0));
 set(|h|h.live=false);assert!(!g.flight_timer(500));HW.with(|h|assert_eq!(h.borrow().armed,0,"no timer page is written"));
 g.flight_signal();HW.with(|h|assert_eq!(h.borrow().signals,1));
}
#[test]fn only_a_draw_in_flight_refuses(){let mut g=gpu();for op in 0..0x40{assert_eq!(g.refuses(op),!gpu_flight::allowed(op))}g.flight=None;assert!((0..0x40).all(|op|!g.refuses(op)))}
'''.replace('WAIT_PATH',str(HERE/'gpu_wait.rs')).replace('METHODS',methods).replace('BRIDGE',bridge).replace('FLIGHT_PATH',str(HERE/'gpu_flight.rs')).replace('PROTO_PATH',str(ROOT/'services/gpu/proto.rs')).replace('FLIGHT',flight)
  sys.path.insert(0,str(ROOT/'tools'));from run_unit_tests import resolve_rustc
  with tempfile.TemporaryDirectory()as tmp:
   p=Path(tmp);(p/'t.rs').write_text(text);subprocess.run([resolve_rustc(),'--edition=2021','--test','--cfg','fogona_vulkan',p/'t.rs','-o',p/'t'],check=True);subprocess.run([p/'t','--skip','gpu_flight::'],check=True)
 def test_gpu_timer_alias_never_grants_sentinel_a_timer(self):
  h=ROOT/'system/supervisor/timekeeper_thread.h';f=block(h.read_text(),'static unsigned timekeeper_token(')
  c='''#include <assert.h>\n#define VIOLET_FOGONA 1\n#include <stdbool.h>\nenum{GPU=31,FINGERPRINT=30,USB_DIAG=21,SENTINEL=26,TK_CLIENTS=27,TK_PROCESS_CLIENTS=27,TK_LIVE=0x314b4954};static unsigned tk_ready=1;static bool tk_fingerprint;static struct{struct{void*page;}c[27];}tk;\n'''+f+'''\nint main(){tk.c[26].page=(void*)1;assert(timekeeper_token(GPU)==TK_LIVE);assert(!timekeeper_token(SENTINEL));assert(!timekeeper_token(32));tk.c[24].page=(void*)1;assert(timekeeper_token(24)==TK_LIVE);assert(!timekeeper_token(FINGERPRINT));tk.c[21].page=(void*)1;assert(timekeeper_token(USB_DIAG)==TK_LIVE&&!timekeeper_token(FINGERPRINT));tk_fingerprint=true;assert(timekeeper_token(FINGERPRINT)==TK_LIVE&&!timekeeper_token(USB_DIAG));tk_ready=0;assert(!timekeeper_token(GPU)&&!timekeeper_token(FINGERPRINT));}\n'''
  with tempfile.TemporaryDirectory()as tmp:
   p=Path(tmp);(p/'t.c').write_text(c);subprocess.run([os.environ.get('CC') or 'cc','-O2','-Wall','-Wextra','-Werror',p/'t.c','-o',p/'t'],check=True);subprocess.run([p/'t'],check=True)
if __name__=='__main__':unittest.main()
