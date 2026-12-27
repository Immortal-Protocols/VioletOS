//! Lost-wake-safe blocking policy. Notification/timer operations are the only
//! hardware edge; no spin/yield fallback is permitted if the timer is absent.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum State{Ready,Pending,Failed}
pub trait Edge{
 fn now(&mut self)->u32;
 fn poll(&mut self)->State;
 fn arm(&mut self,ticks:u32)->bool;
 fn cancel(&mut self);
 fn wait(&mut self)->u32;
 fn woke(&mut self,badge:u32);
}
pub fn until(e:&mut impl Edge,timeout:u32,quantum:u32)->bool{
 let start=e.now();
 let result=loop{
  let state=e.poll();
  if state!=State::Pending{break state==State::Ready}
  let gone=e.now().wrapping_sub(start);
  if gone>=timeout||quantum==0{break false}
  if !e.arm((timeout-gone).min(quantum).max(1)){break false}
  // IRQ completion may precede arming. A later signal remains latched until
  // wait, closing the condition-check-to-block race without losing a wake.
  let state=e.poll();
  if state!=State::Pending{break state==State::Ready}
  if e.now().wrapping_sub(start)>=timeout{break false}
  let badge=e.wait();e.cancel();e.woke(badge);
 };
 e.cancel();result

}
#[cfg(test)]mod tests{
 use super::*;
 #[derive(Default)]struct Fake{now:u32,ready_at:u32,fail_at:Option<u32>,armed:u32,waits:u32,arms:u32,cancels:u32,irq:bool,unavailable:bool,complete_on_arm:bool,complete_before_wait:bool,stale:bool,last:u32}
 impl Edge for Fake{
 fn now(&mut self)->u32{self.now}
 fn poll(&mut self)->State{if self.fail_at.is_some_and(|n|self.now>=n){State::Failed}else if self.now>=self.ready_at{State::Ready}else{State::Pending}}
 fn arm(&mut self,t:u32)->bool{self.arms+=1;self.armed=t;if self.complete_on_arm{self.ready_at=self.now} !self.unavailable}
 fn cancel(&mut self){self.cancels+=1;self.armed=0}
 fn wait(&mut self)->u32{assert!(self.armed>0);self.waits+=1;if self.stale{self.stale=false;return 4}if self.complete_before_wait{self.ready_at=self.now;return 1}self.now+=if self.irq{self.armed.min(self.ready_at-self.now)}else{self.armed};if self.irq&&self.now>=self.ready_at{1}else{2}}
 fn woke(&mut self,b:u32){self.last=b}
 }
 #[test]fn ready_never_blocks(){let mut f=Fake::default();assert!(until(&mut f,10,1));assert_eq!(f.waits,0);}
 #[test]fn irq_fast_and_lost_irq_timer_fallback(){for irq in [true,false]{let mut f=Fake{ready_at:7,irq,..Default::default()};assert!(until(&mut f,10,4));assert_eq!(f.now,if irq{7}else{8});assert_eq!(f.waits,2);assert_eq!(f.armed,0);}}
 #[test]fn completion_on_arm_does_not_wait(){let mut f=Fake{ready_at:9,complete_on_arm:true,..Default::default()};assert!(until(&mut f,10,1));assert_eq!(f.waits,0);assert_eq!(f.armed,0);}
 #[test]fn completion_between_recheck_and_wait_is_latched(){let mut f=Fake{ready_at:9,complete_before_wait:true,..Default::default()};assert!(until(&mut f,10,1));assert_eq!(f.waits,1);}
 #[test]fn no_irq_and_no_completion_times_out_by_timer(){let mut f=Fake{ready_at:u32::MAX,..Default::default()};assert!(!until(&mut f,10,3));assert_eq!(f.now,10);assert_eq!(f.waits,4);assert_eq!(f.armed,0);}
 #[test]fn stale_wake_rechecks_without_resetting_deadline(){let mut f=Fake{ready_at:u32::MAX,stale:true,..Default::default()};assert!(!until(&mut f,5,2));assert_eq!(f.now,5);assert_eq!(f.waits,4);}
 #[test]fn missing_timer_fails_closed_without_waiting(){let mut f=Fake{ready_at:10,unavailable:true,..Default::default()};assert!(!until(&mut f,5,1));assert_eq!(f.waits,0);assert_eq!(f.armed,0);}
 #[test]fn fault_stops_before_more_waits(){let mut f=Fake{ready_at:100,fail_at:Some(3),..Default::default()};assert!(!until(&mut f,10,1));assert_eq!(f.waits,3);}
 #[test]fn timer_counter_wrap_is_bounded(){struct Wrap{n:u32,arms:u32}impl Edge for Wrap{fn now(&mut self)->u32{self.n}fn poll(&mut self)->State{State::Pending}fn arm(&mut self,t:u32)->bool{self.arms=t;true}fn cancel(&mut self){}fn wait(&mut self)->u32{self.n=self.n.wrapping_add(self.arms);0}fn woke(&mut self,_:u32){}}let mut f=Wrap{n:u32::MAX-2,arms:0};assert!(!until(&mut f,6,2));assert_eq!(f.n,3);}
}
