//! One file per area. docs/test-map.md says which QEMU assertion each test replaced.
mod abi;
mod shm_ring;
mod audio;
mod bluetooth;
mod headset;
mod btservice;
mod classic;
mod closing;
mod compositor;
mod corewait;
mod lifecycle;
mod memory;
mod procmgr;
mod net;
mod netbridge;
mod ota;
mod policy;
mod places;
mod power;
mod suspend;
mod restart;
mod screen_share;
mod shield;
mod swap;
mod encryption;
mod filebridge;
mod hotswap;
mod integrity;
mod time;
mod trusted_ui;
mod try_first;
mod topedge;
mod turn;
mod ui_tree;
mod usb_access;
mod wifi;
mod phone_internet;
mod voice_header;
mod usb_serial;
mod gpu3d;

mod gpu_address_space;

mod flip_meter;
mod gpu_mesh_layout;
pub mod gpu_async;
#[cfg(fogona_vulkan)]
mod gpu_parked;
