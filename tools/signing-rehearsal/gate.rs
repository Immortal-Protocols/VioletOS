//! The phone's own signature checks, built for this Mac and pinned to one image's keys. Used by rehearse.py.
//! The GPU service's gate takes the order of services/gpu/process.rs: a mesh magic goes to the mesh check, the rest to
//! the full-screen one. A refusal's name says which step refused. Hardware state and ownership are not modelled.
#![allow(dead_code)]
extern crate verify;
use verify::{check, ota, Cache, KEYS, TARGET};
#[path = "../../targets/moto-g-play-2024/gpu_mesh_layout.rs"]
mod layout;
#[path = "../../targets/moto-g-play-2024/gpu_play_map.rs"]
mod map;
#[path = "../../targets/moto-g-play-2024/gpu_mesh_signature.rs"]
mod mesh_signature;
#[path = "../../targets/moto-g-play-2024/gpu_program.rs"]
mod program;
mod shader_key {
    include!(env!("SHADER_KEY_RS"));
}
extern "C" {
    fn package_sha256(data: *const u8, len: usize, digest: *mut u8);
    fn package_p256_verify(key: *const u8, digest: *const u8, signature: *const u8) -> i32;
}
fn dram_w32_raw(_: u32, _: u32) { unreachable!("nothing is installed here") }
fn dsb_sy() {}
fn sha256(data: &[u8]) -> [u8; 32] {
    let mut out = [0; 32];
    unsafe { package_sha256(data.as_ptr(), data.len(), out.as_mut_ptr()) };
    out
}
fn p256(key: &[u8; 65], hash: &[u8; 32], signature: &[u8; 64]) -> bool {
    unsafe { package_p256_verify(key.as_ptr(), hash.as_ptr(), signature.as_ptr()) == 1 }
}
const MESH: [&[u8]; 5] = [b"VKM2A610", b"VKM3A610", b"VKM4A610", b"VKM5A610", b"VKM6A610"];
fn gpu(data: &[u8]) -> &'static str {
    let key = &shader_key::PUBLIC;
    if MESH.iter().any(|m| data.starts_with(m)) {
        let Some(payload) = mesh_signature::verified(data, key) else { return "DENIED" };
        // gpu_mesh.rs takes the size from the app's render target; here from the program itself.
        let (w, h) = (layout::word(&payload[8..]), layout::word(&payload[12..]));
        return if layout::Layout::decode(payload, w, h).is_some() { "ok" } else { "INVALID" };
    }
    if program::Program::parse(data, key).is_some() { "ok" } else { "DENIED" }
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&args[2]).unwrap();
    match args[1].as_str() {
        "gpu" => println!("{}", gpu(&data)),
        // Every byte changed in turn, one bit each: how many were still taken.
        "sweep" => {
            assert_eq!(gpu(&data), "ok");
            let n = std::thread::available_parallelism().map_or(4, |n| n.get());
            let taken: usize = std::thread::scope(|s| {
                let jobs: Vec<_> = (0..n).map(|t| { let mut d = data.clone(); s.spawn(move || {
                    (t..d.len()).step_by(n).filter(|&i| {
                        let bit = 1 << (i % 8);
                        d[i] ^= bit; let ok = gpu(&d) == "ok"; d[i] ^= bit; ok
                    }).count()
                })}).collect();
                jobs.into_iter().map(|j| j.join().unwrap()).sum()
            });
            println!("{} changed, {taken} taken", data.len());
        }
        "package" => println!("{:?}", check(&data, TARGET, KEYS, sha256, p256, &mut Cache::new())),
        // floor and slot sectors, then the image's digest as Storage would read it back.
        "update" => {
            let floor = args[3].parse().unwrap();
            match ota::check(&data[..ota::MANIFEST], TARGET, KEYS, floor, 196_600, sha256, p256) {
                Ok(m) if ota::matches(&m, &sha256(&data[512..])).is_ok() => println!("ok version {} key {}", m.version, m.key_id),
                Ok(_) => println!("Digest"),
                Err(e) => println!("{e:?}"),
            }
        }
        other => panic!("{other}"),
    }
}
