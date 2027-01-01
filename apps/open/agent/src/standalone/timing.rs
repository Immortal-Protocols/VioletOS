//! Optional timing diagnostics. Shipping builds perform no timing I/O.
#![allow(dead_code, unused_variables)]
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use violet::device::monotonic_us as now;
static ACTIVE:AtomicBool=AtomicBool::new(false);
static NEW:AtomicBool=AtomicBool::new(false);
static SEEN:AtomicUsize=AtomicUsize::new(0);
static FINAL:AtomicBool=AtomicBool::new(false);
static PAINT:AtomicBool=AtomicBool::new(false);
static BYTES:AtomicUsize=AtomicUsize::new(0);
pub fn at(event:&str,us:u64,n:usize){#[cfg(feature="phone-timing")] println!("VT {event} {us} {n}");}
pub fn mark(event:&str,n:usize){if cfg!(feature="phone-timing"){at(event,now(),n);}}
pub fn release(live: bool){
    if !cfg!(feature="phone-timing") { return; }
    ACTIVE.store(true, Relaxed);
    NEW.store(false, Relaxed);
    SEEN.store(0, Relaxed);
    mark("release",live as usize);
    // Classify the surface without logging any other app identity.
    let surface = match violet::sys("front").trim() {
        "ok agent" => "from_chat",
        "ok home" | "ok apps" => "from_home",
        s if s.starts_with("ok ") => "from_other",
        _ => "from_unknown",
    };
    mark(surface, live as usize);
}
pub fn active()->bool{ACTIVE.load(Relaxed)}
pub fn changed(bytes:usize,done:bool){
    BYTES.store(bytes,Relaxed);
    FINAL.store(done,Relaxed);
    NEW.store(true,Relaxed);
}
pub fn visible(){if NEW.load(Relaxed){PAINT.store(true,Relaxed);}}
pub fn submitted(){
    if PAINT.swap(false,Relaxed)&& NEW.swap(false,Relaxed){
        let n=BYTES.load(Relaxed);
        if FINAL.load(Relaxed){mark("final_frame",n);}
        else if SEEN.swap(n,Relaxed)!=n{mark("partial_frame",n);}
    }
}
pub fn end(){ACTIVE.store(false,Relaxed);}
