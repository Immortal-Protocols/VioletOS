//! Opt-in development telemetry, never a clock-control interface.
//! A6XX CP0 is already configured as PERF_CP_ALWAYS_COUNT by the loader/reset.
//! Only these four registers may be read; the injected edge cannot write MMIO.
pub const LOW: usize = 0x400;
pub const HIGH: usize = 0x401;
pub const SELECT: usize = 0x8d0;
pub const CONTROL: usize = 0x500;
pub const RETRIES: usize = 4;
pub const MAGIC: u32 = 0x4350_5231;
pub const OFFSET: u32 = 0x300;
pub const WORDS: usize = 12;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Error { Pending=2, Unstable=3, Disabled=4, Counter=5, Timer=6, Duration=7, Rate=8, Draw=9 }
#[derive(Clone, Copy, Debug)]
pub struct Sample { pub cycles:u64, pub ticks:u32 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate { pub cycles:u64, pub ticks:u32, pub khz:u32 }
/// Stable high/low/high; a bounded retry never stalls the render queue.
pub fn sample(mut read:impl FnMut(usize)->u32,mut now:impl FnMut()->u32)->Result<Sample,Error>{
 if read(SELECT)!=0 || read(CONTROL)!=1{return Err(Error::Disabled)}
 for _ in 0..RETRIES {
  let h=read(HIGH);let l=read(LOW);let next=read(HIGH);
  if h==next {
   let ticks=now();
   if read(SELECT)!=0 || read(CONTROL)!=1{return Err(Error::Disabled)}
   return Ok(Sample{cycles:(u64::from(h)<<32)|u64::from(l),ticks})
  }
 }
 Err(Error::Unstable)
}
/// An effective CP cycle rate over one successful fenced draw, not PLL Hz.
/// Reject resets/wrap, tiny or overlong windows and impossible arithmetic.
pub fn rate(a:Sample,b:Sample,ticks_per_ms:u32)->Result<Rate,Error>{
 if ticks_per_ms==0{return Err(Error::Timer)}
 let ticks=b.ticks.checked_sub(a.ticks).filter(|&v|v>0).ok_or(Error::Timer)?;
 if u64::from(ticks)*100<u64::from(ticks_per_ms) || u64::from(ticks)>u64::from(ticks_per_ms)*250{return Err(Error::Duration)}
 let cycles=b.cycles.checked_sub(a.cycles).filter(|&v|v>0).ok_or(Error::Counter)?;
 let khz=cycles.checked_mul(u64::from(ticks_per_ms)).ok_or(Error::Rate)?/u64::from(ticks);
 if khz==0 || khz>2_000_000{return Err(Error::Rate)}
 Ok(Rate{cycles,ticks,khz:khz as u32})
}

#[cfg(test)]mod tests{
 use super::*;
 #[test]fn exact_320mhz_and_fractional_time(){let r=rate(Sample{cycles:50,ticks:19},Sample{cycles:3_200_050,ticks:192019},19200).unwrap();assert_eq!(r,Rate{cycles:3_200_000,ticks:192000,khz:320000});}
 #[test]fn rejects_wrap_reset_invalid_timer_and_bounds(){
  let a=Sample{cycles:100,ticks:100};
  for c in [0,99,100]{assert_eq!(rate(a,Sample{cycles:c,ticks:200},100),Err(Error::Counter));}
  assert_eq!(rate(a,Sample{cycles:u64::MAX,ticks:200},100),Err(Error::Rate));
  for t in [0,99,100]{assert_eq!(rate(a,Sample{cycles:200,ticks:t},100),Err(Error::Timer));}
  assert_eq!(rate(a,Sample{cycles:200,ticks:200},0),Err(Error::Timer));
  assert_eq!(rate(a,Sample{cycles:200,ticks:101},1000),Err(Error::Duration));
  assert_eq!(rate(a,Sample{cycles:200,ticks:25101},100),Err(Error::Duration));
  assert_eq!(rate(a,Sample{cycles:2_000_101,ticks:200},100),Err(Error::Rate));
 }
 #[test]fn stable_read_only_known_registers(){let mut reads=Vec::new();let s=sample(|r|{reads.push(r);match r{SELECT=>0,CONTROL=>1,HIGH=>3,LOW=>7,_=>panic!("unexpected MMIO")}},||42).unwrap();assert_eq!((s.cycles,s.ticks),((3u64<<32)|7,42));assert_eq!(reads,[SELECT,CONTROL,HIGH,LOW,HIGH,SELECT,CONTROL]);}
 #[test]fn rollover_retries_and_stops(){let mut highs=0;let s=sample(|r|match r{SELECT=>0,CONTROL=>1,HIGH=>{highs+=1;if highs==1{0}else{1}},LOW=>4,_=>unreachable!()},||7).unwrap();assert_eq!(s.cycles,(1u64<<32)|4);assert_eq!(highs,4);let mut reads=0;assert_eq!(sample(|r|match r{SELECT=>0,CONTROL=>1,HIGH=>{reads+=1;reads},LOW=>0,_=>unreachable!()},||0).unwrap_err(),Error::Unstable);assert_eq!(reads,(RETRIES*2)as u32);}
 #[test]fn selector_and_enable_changes_are_rejected(){for v in [1,3,u32::MAX]{assert_eq!(sample(|r|if r==SELECT{v}else{1},||0).unwrap_err(),Error::Disabled);}let mut n=0;assert_eq!(sample(|r|match r{SELECT=>{n+=1;if n==1{0}else{2}},CONTROL=>1,_=>0},||1).unwrap_err(),Error::Disabled);assert_eq!(sample(|r|if r==CONTROL{0}else{0},||0).unwrap_err(),Error::Disabled);}
}
