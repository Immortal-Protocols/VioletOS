//! The phone's own bundle reader (runtime/open/bundle.rs) over a whole bundle, built for this Mac. Used by games_handoff.py.
#![allow(dead_code)]
extern crate alloc;
#[path = "../../runtime/open/bundle.rs"]
mod bundle;
fn main() {
    let data = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let meta = bundle::parse_metadata(&data).expect("the phone refuses this bundle");
    let h = bundle::parse_header(&data).unwrap();
    assert!(h.chunked() && h.total_size as usize == data.len());
    let (start, end) = (h.payload_start().unwrap() as usize, h.metadata_end().unwrap() as usize);
    let n = (data.len() - start).div_ceil(1 << 16);
    let good = (0..n).filter(|&k| bundle::check_chunk(&h, &data[..end], k as u32, &data[start + (k << 16)..(start + ((k + 1) << 16)).min(data.len())])).count();
    assert_eq!(good, n, "the phone refuses a chunk");
    println!("ok {} files {n} chunks", meta.files.len());
}
