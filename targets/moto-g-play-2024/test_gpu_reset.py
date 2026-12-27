"""Host regression of shipped reset and resource-quarantine code; no hardware."""
from pathlib import Path
import sys,re,subprocess,tempfile
root=Path(__file__).resolve().parents[2];sys.path.insert(0,str(root/'tools'));from run_unit_tests import resolve_rustc
s=(root/'targets/moto-g-play-2024/gpu.rs').read_text()
def block(key):
 a=s.index(key);b=s.index('{',a);n=1;c=b+1
 while n:n+=(s[c]=='{')-(s[c]=='}');c+=1
 return s[a:c]
body='\n'.join(block(k)for k in['    pub fn soft_reset(','    fn serve_again(','    fn restart(']);closes='\n'.join(block('    pub fn '+n+'(')for n in ['gem_close','destroy_handle','destroy_client'])
words=set(re.findall(r'\b(?:A6XX_[A-Z0-9_]+|CP_[A-Z0-9_]+|RB_PA|RB_DWORDS|RPTR_PA|SQE_PA|FENCE_TS_PA|CCU_TS_PA|CCU_DEPTH_TS_PA|RBBM_INT_ENABLE_MASK|GPU_SLOT_IRQ)\b',body))
consts='\n'.join(f'const {w}:{"usize" if w.startswith("A6XX_") else "u32"}={i+100};'for i,w in enumerate(sorted(words)))
t=r'''
#![allow(dead_code,unused_unsafe,non_upper_case_globals)]
use std::cell::RefCell;
@CONSTS@
const SMMU_CB0_FSR_OFF:usize=0x58;const OFFLINE:u32=1;const INVALID:u32=2;const BUSY:u32=3;const DENIED:u32=4;const MAX_BOS:usize=1;
struct H{fail:u32,halts:u32,fences:Vec<(u32,u32)>,reset_writes:u32}
thread_local!{static HW:RefCell<H>=const{RefCell::new(H{fail:0,halts:0,fences:Vec::new(),reset_writes:0})};}
fn mmio_w32(r:usize,v:u32){if r==A6XX_RBBM_SW_RESET_CMD&&v==1{HW.with(|h|h.borrow_mut().reset_writes+=1)}}fn mmio_w64(_:usize,_:u64){}fn mmio_r32(_:usize)->u32{0}fn mmio_byte_r32(_:usize)->u32{0}fn mmio_byte_w32(_:usize,_:u32){}fn pa_to_va(_:u32)->usize{0}fn zero_device_words(_:usize,_:u32){}fn dram_w32(p:u32,v:u32){if[FENCE_TS_PA,CCU_TS_PA,CCU_DEPTH_TS_PA].contains(&p){HW.with(|h|h.borrow_mut().fences.push((p,v)))}}fn dram_r32(_:u32)->u32{0}fn dsb_sy(){}fn irq_ack(_:u32){}fn pm4_pkt7(_:u32,_:u32)->u32{0}fn pm4_pkt4(_:usize,_:u32)->u32{0}
mod gpu_lifetime{pub fn advance()->Option<u32>{Some(2)}}struct Mesh{owner:u32,handle:u32,hidden:u32}impl Mesh{fn invalidate(&mut self){}}
mod gpu_address_space{pub fn retired(_:u32,_:u32,_:impl FnOnce()->bool)->bool{true}}
#[derive(Clone,Copy)]struct Slot{owner:u32,size:u32,last_fence:u32}type BoSlot=Slot;type ResSlot=Slot;impl Slot{const EMPTY:Self=Self{owner:0,size:0,last_fence:0};fn in_use(&self)->bool{self.owner!=0}}
enum WaitCondition{Register(usize,bool)}
struct Gpu{ready:bool,wptr:u32,err_masked:u32,comp_3d_static_ready:bool,resets:u32,next_seqno:u32,bos:[Slot;1],res:[Slot;1],pool_used:u32,clients:[u32;1],mesh:Mesh,flight:Option<()>,legacy_map:u32}
impl Gpu{fn invalidate_lifetime(&mut self){self.ready=false}fn mesh_close(&mut self)->Result<(),u32>{Ok(())}fn release_play(&mut self,_:u32)->Result<(),u32>{Ok(())}fn mesh_reserved(&self,_:u32)->bool{false}
@RESET@
@CLOSES@
fn wait_condition(&mut self,c:WaitCondition,_:u32)->bool{let WaitCondition::Register(reg,_)=c;HW.with(|h|{let mut h=h.borrow_mut();h.halts+=1;!((h.fail==1&&reg==A6XX_GBIF_HALT_ACK)||(h.fail==2&&reg==A6XX_RBBM_GBIF_HALT_ACK))})}
fn recovery_delay_us(&mut self,_:u32)->bool{HW.with(|h|h.borrow().fail!=4)}fn rb_emit(&mut self,_:u32){}fn poll_rb_idle_ms(&mut self,_:u32)->bool{HW.with(|h|h.borrow().fail!=3)}fn get_res(&self,_:u32,_:u32)->Result<Slot,u32>{Ok(self.res[0])}fn wait_fence(&mut self,_:u32,_:u32)->(bool,u32,u32,u32){(false,0,0,0)}
}
fn fresh(fail:u32)->Gpu{HW.with(|h|*h.borrow_mut()=H{fail,halts:0,fences:Vec::new(),reset_writes:0});let slot=Slot{owner:11,size:128,last_fence:0};Gpu{ready:true,wptr:0,err_masked:0,comp_3d_static_ready:false,resets:0,next_seqno:17,bos:[slot],res:[slot],pool_used:256,clients:[11],mesh:Mesh{owner:0,handle:0,hidden:0},flight:None,legacy_map:0}}
#[test]fn every_failed_phase_keeps_fences_and_allocations_owned(){for fail in 1..=4{let mut g=fresh(fail);assert!(!g.soft_reset());assert!(!g.ready);assert_eq!(g.resets,0);HW.with(|h|{let h=h.borrow();assert_eq!(h.halts,2);assert!(h.fences.is_empty());if fail<=2{assert_eq!(h.reset_writes,0)}});assert!(!g.gem_close(1));assert_eq!(g.destroy_handle(11,1),Err(OFFLINE));assert_eq!(g.destroy_client(11),Err(OFFLINE));assert_eq!(g.pool_used,256);assert_eq!(g.bos[0].owner,11);assert_eq!(g.res[0].owner,11);assert_eq!(g.clients[0],11);}}
#[test]fn only_successful_reset_retires_fences(){let mut g=fresh(0);assert!(g.soft_reset());assert!(g.ready);assert_eq!(g.resets,1);HW.with(|h|{let h=h.borrow();assert_eq!(h.halts,2);assert_eq!(h.fences.len(),3);assert!(h.fences.iter().all(|&(_,seq)|seq==17))});}
#[cfg(fogona_vulkan)]#[test]fn a_draw_in_flight_is_never_reset_or_given_a_fence(){let mut g=fresh(0);g.flight=Some(());assert!(!g.soft_reset());assert!(!g.ready);HW.with(|h|{let h=h.borrow();assert_eq!((h.halts,h.reset_writes),(0,0));assert!(h.fences.is_empty())});}
'''.replace('@CONSTS@',consts).replace('@RESET@',body).replace('@CLOSES@',closes)
with tempfile.TemporaryDirectory()as d:
 p=Path(d);(p/'t.rs').write_text(t)
 for cfg in ([],['--cfg','fogona_vulkan']):subprocess.run([resolve_rustc(),'--test',*cfg,p/'t.rs','-o',p/'t'],check=True);subprocess.run([p/'t'],check=True)
