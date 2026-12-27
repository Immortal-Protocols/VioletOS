//! Hardware-accelerated 3D GPU SDK for VioletOS (`/dev/violet/gpu`, ABI v1)
//! with a transparent software 3D fallback for QEMU, Moto G Pure, and macOS.
//!
//! Apps build a compact `V3D1` command stream with [`PassBuilder`], upload
//! static meshes/textures once (`create_buffer` + `upload_buffer`,
//! `create_texture` + `upload_texture`), submit the pass to a render target
//! (`submit_pass`), and present zero-copy via `present` / `present_with_screen`.
use std::collections::HashMap;
use std::io;
use std::mem::size_of;
use std::time::Instant;

use crate::canvas::{copy_u32, fill_u32, Canvas, Color, Rect};
use crate::device::Screen;

pub const DEVICE_PATH: &str = "/dev/violet/gpu";
pub const ABI_VERSION: u32 = 1;
pub const PASS_MAGIC: u32 = 0x5633_4431; // "V3D1"

pub const MAX_BUF_BYTES: u32 = 8 * 1024 * 1024;
pub const MAX_TEX_DIM: u32 = 1024;
pub const MAX_TARGET_W: u32 = 720;
pub const MAX_TARGET_H: u32 = 1600;
pub const MAX_DRAWS_PER_PASS: u32 = 512;
pub const MAX_VERTS_PER_DRAW: u32 = 196_605;
pub const MAX_PASS_STREAM: usize = 65_536;

// Caps feature bits
pub const FEAT_DEPTH: u32 = 1 << 0;
pub const FEAT_TEX2D: u32 = 1 << 1;
pub const FEAT_INDEXED: u32 = 1 << 2;
pub const FEAT_BLEND: u32 = 1 << 3;
pub const FEAT_A2D_SCALE_PRESENT: u32 = 1 << 4;
pub const FEAT_ALL: u32 = FEAT_DEPTH | FEAT_TEX2D | FEAT_INDEXED | FEAT_BLEND | FEAT_A2D_SCALE_PRESENT;

// Buffer usage flags
pub const BUF_VERTEX: u32 = 1 << 0;
pub const BUF_INDEX: u32 = 1 << 1;
pub const BUF_DYNAMIC: u32 = 1 << 2;

// Texture format
pub const TEX_FMT_RGBA8888: u32 = 0;

// Render target flags
pub const TARGET_HAS_DEPTH: u32 = 1 << 0;

// Pass clear flags
pub const CLEAR_COLOR: u32 = 1 << 0;
pub const CLEAR_DEPTH: u32 = 1 << 1;

// Built-in pipelines
pub const PIPE_LIT_MESH: u32 = 0;
pub const PIPE_UNLIT_COLOR: u32 = 1;
pub const PIPE_HUD_2D: u32 = 2;

// Pipeline state flags
pub const STATE_DEPTH_TEST: u32 = 1 << 0;
pub const STATE_DEPTH_WRITE: u32 = 1 << 1;
pub const STATE_CULL_BACK: u32 = 1 << 2;
pub const STATE_CULL_FRONT: u32 = 1 << 3;
pub const STATE_BLEND_ALPHA: u32 = 1 << 4;
pub const STATE_BLEND_ADD: u32 = 1 << 5;
pub const STATE_DEPTH_LEQUAL: u32 = 1 << 6;

// Sampler flags
pub const SAMPLER_LINEAR: u32 = 1 << 0;
pub const SAMPLER_REPEAT: u32 = 1 << 1;

// Index element types
pub const INDEX_U16: u32 = 0;
pub const INDEX_U32: u32 = 1;

// TLV command tags
pub const CMD_VIEWPORT: u16 = 1;
pub const CMD_SCISSOR: u16 = 2;
pub const CMD_PIPELINE: u16 = 3;
pub const CMD_UNIFORMS: u16 = 4;
pub const CMD_BIND_TEX: u16 = 5;
pub const CMD_BIND_VB: u16 = 6;
pub const CMD_BIND_IB: u16 = 7;
pub const CMD_DRAW: u16 = 8;
pub const CMD_DRAW_INDEXED: u16 = 9;

// ---- C-ABI Structs (byte-exact with services/gpu/proto.rs and violet_gpu.h) ----

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caps {
    pub abi_ver: u32,
    pub chip_id: u32,
    pub max_tex_dim: u32,
    pub max_buf_bytes: u32,
    pub pool_total_bytes: u32,
    pub max_draws_per_pass: u32,
    pub features: u32,
    pub _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CreateBufReq {
    pub size: u32,
    pub usage: u32,
    pub handle_out: u32,
    pub aligned_size_out: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct UploadBufReq {
    pub handle: u32,
    pub dst_off: u32,
    pub len: u32,
    pub _pad: u32,
    pub src_ptr: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CreateTexReq {
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub flags: u32,
    pub handle_out: u32,
    pub pitch_out: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct UploadTexReq {
    pub handle: u32,
    pub y: u32,
    pub rows: u32,
    pub src_stride: u32,
    pub src_ptr: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CreateTargetReq {
    pub width: u32,
    pub height: u32,
    pub flags: u32,
    pub handle_out: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SubmitPassReq {
    pub target: u32,
    pub stream_len: u32,
    pub flags: u32,
    pub fence_out: u32,
    pub gpu_us_out: u32,
    pub _pad: u32,
    pub stream_ptr: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PresentReq {
    pub target: u32,
    pub y: u32,
    pub h: u32,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DestroyReq {
    pub handle: u32,
    pub _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub passes: u64,
    pub draws: u64,
    pub resets: u32,
    pub faults: u32,
    pub last_us: u32,
    pub max_us: u32,
    pub pool_used: u32,
    pub pool_total: u32,
    pub _pad: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PassHeader {
    pub magic: u32,
    pub clear_flags: u32,
    pub clear_color: u32,
    pub clear_depth: f32,
    pub cmd_count: u32,
    pub _reserved: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Uniforms {
    pub mvp: [[f32; 4]; 4],
    pub model: [[f32; 4]; 4],
    pub light_dir: [f32; 4],
    pub light_color: [f32; 4],
    pub ambient_color: [f32; 4],
    pub fog_color: [f32; 4],
    pub fog_params: [f32; 4],
}

impl Default for Uniforms {
    fn default() -> Self {
        Self {
            mvp: Mat4::IDENTITY.0,
            model: Mat4::IDENTITY.0,
            light_dir: [0.408, 0.816, 0.408, 0.0],
            light_color: [1.0, 0.97, 0.92, 0.0],
            ambient_color: [0.20, 0.22, 0.28, 1.0],
            fog_color: [0.05, 0.06, 0.11, 0.0],
            fog_params: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct LitVertex {
    pub pos: [f32; 3],
    pub norm: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ColorVertex {
    pub pos: [f32; 3],
    pub _pad: f32,
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct HudVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

const _: () = assert!(size_of::<Caps>() == 32);
const _: () = assert!(size_of::<CreateBufReq>() == 16);
const _: () = assert!(size_of::<UploadBufReq>() == 24);
const _: () = assert!(size_of::<CreateTexReq>() == 24);
const _: () = assert!(size_of::<UploadTexReq>() == 24);
const _: () = assert!(size_of::<CreateTargetReq>() == 16);
const _: () = assert!(size_of::<SubmitPassReq>() == 32);
const _: () = assert!(size_of::<PresentReq>() == 16);
const _: () = assert!(size_of::<DestroyReq>() == 8);
const _: () = assert!(size_of::<Stats>() == 48);
const _: () = assert!(size_of::<PassHeader>() == 32);
const _: () = assert!(size_of::<Uniforms>() == 208);
const _: () = assert!(size_of::<LitVertex>() == 48);
const _: () = assert!(size_of::<ColorVertex>() == 32);
const _: () = assert!(size_of::<HudVertex>() == 32);

/// View any plain-old-data slice as little-endian bytes for buffer upload.
pub fn as_bytes<T: Copy>(slice: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(slice.as_ptr() as *const u8, std::mem::size_of_val(slice)) }
}

// ---- Typed Resource Handles ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Buffer(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Texture(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Target(pub u32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PassResult {
    pub fence: u32,
    pub gpu_us: u32,
}

// ---- 3D Math (zero external dependencies) ----

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3(pub f32, pub f32, pub f32);

impl Vec3 {
    pub const ZERO: Vec3 = Vec3(0.0, 0.0, 0.0);
    pub const UP: Vec3 = Vec3(0.0, 1.0, 0.0);

    #[inline]
    pub fn add(self, o: Vec3) -> Vec3 {
        Vec3(self.0 + o.0, self.1 + o.1, self.2 + o.2)
    }
    #[inline]
    pub fn sub(self, o: Vec3) -> Vec3 {
        Vec3(self.0 - o.0, self.1 - o.1, self.2 - o.2)
    }
    #[inline]
    pub fn scale(self, s: f32) -> Vec3 {
        Vec3(self.0 * s, self.1 * s, self.2 * s)
    }
    #[inline]
    pub fn dot(self, o: Vec3) -> f32 {
        self.0 * o.0 + self.1 * o.1 + self.2 * o.2
    }
    #[inline]
    pub fn cross(self, o: Vec3) -> Vec3 {
        Vec3(
            self.1 * o.2 - self.2 * o.1,
            self.2 * o.0 - self.0 * o.2,
            self.0 * o.1 - self.1 * o.0,
        )
    }
    #[inline]
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    #[inline]
    pub fn normalize(self) -> Vec3 {
        let l = self.len();
        if l > 1e-7 { self.scale(1.0 / l) } else { Vec3(0.0, 1.0, 0.0) }
    }
    #[inline]
    pub fn to_array(self) -> [f32; 3] {
        [self.0, self.1, self.2]
    }
}

/// Column-major 4×4 matrix (`m[col][row]`), matching GLSL/IR3 `c0..c3`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4(pub [[f32; 4]; 4]);

impl Mat4 {
    pub const IDENTITY: Mat4 = Mat4([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);

    #[inline]
    pub fn mul(self, b: Mat4) -> Mat4 {
        let a = self.0;
        let b = b.0;
        let mut out = [[0.0f32; 4]; 4];
        for c in 0..4 {
            for r in 0..4 {
                out[c][r] = a[0][r] * b[c][0] + a[1][r] * b[c][1] + a[2][r] * b[c][2] + a[3][r] * b[c][3];
            }
        }
        Mat4(out)
    }

    #[inline]
    pub fn mul_vec4(self, v: [f32; 4]) -> [f32; 4] {
        let m = self.0;
        [
            m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2] + m[3][0] * v[3],
            m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2] + m[3][1] * v[3],
            m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2] + m[3][2] * v[3],
            m[0][3] * v[0] + m[1][3] * v[1] + m[2][3] * v[2] + m[3][3] * v[3],
        ]
    }

    #[inline]
    pub fn mul_dir(self, n: [f32; 3]) -> Vec3 {
        let m = self.0;
        Vec3(
            m[0][0] * n[0] + m[1][0] * n[1] + m[2][0] * n[2],
            m[0][1] * n[0] + m[1][1] * n[1] + m[2][1] * n[2],
            m[0][2] * n[0] + m[1][2] * n[1] + m[2][2] * n[2],
        )
    }

    pub fn translate(x: f32, y: f32, z: f32) -> Mat4 {
        let mut m = Self::IDENTITY.0;
        m[3] = [x, y, z, 1.0];
        Mat4(m)
    }

    pub fn scale(x: f32, y: f32, z: f32) -> Mat4 {
        Mat4([
            [x, 0.0, 0.0, 0.0],
            [0.0, y, 0.0, 0.0],
            [0.0, 0.0, z, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    pub fn rotate_x(rad: f32) -> Mat4 {
        let (s, c) = rad.sin_cos();
        Mat4([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, c, s, 0.0],
            [0.0, -s, c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    pub fn rotate_y(rad: f32) -> Mat4 {
        let (s, c) = rad.sin_cos();
        Mat4([
            [c, 0.0, -s, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [s, 0.0, c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    pub fn rotate_z(rad: f32) -> Mat4 {
        let (s, c) = rad.sin_cos();
        Mat4([
            [c, s, 0.0, 0.0],
            [-s, c, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    /// Right-handed perspective matrix for OpenGL NDC Z `[-1, 1]` and
    /// Y-down screen viewport (`yscale = +h/2`, so `m[1][1] = -f` keeps world `+Y` up).
    pub fn perspective(fov_y_rad: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
        let f = 1.0 / (fov_y_rad * 0.5).tan();
        let nf = 1.0 / (near - far);
        Mat4([
            [f / aspect, 0.0, 0.0, 0.0],
            [0.0, -f, 0.0, 0.0],
            [0.0, 0.0, (far + near) * nf, -1.0],
            [0.0, 0.0, 2.0 * far * near * nf, 0.0],
        ])
    }

    /// Right-handed look-at view matrix.
    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
        let f = target.sub(eye).normalize();
        let s = f.cross(up).normalize();
        let u = s.cross(f);
        Mat4([
            [s.0, u.0, -f.0, 0.0],
            [s.1, u.1, -f.1, 0.0],
            [s.2, u.2, -f.2, 0.0],
            [-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0],
        ])
    }

    /// 2D orthographic projection mapping `(left..right, top..bottom)` into NDC `(-1..1, -1..1)`
    /// for `PIPE_HUD_2D` (`yscale = +h/2` viewport).
    pub fn ortho_2d(left: f32, right: f32, bottom: f32, top: f32) -> Mat4 {
        let rl = right - left;
        let bt = bottom - top;
        Mat4([
            [2.0 / rl, 0.0, 0.0, 0.0],
            [0.0, 2.0 / bt, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [-(right + left) / rl, -(bottom + top) / bt, 0.0, 1.0],
        ])
    }
}

// ---- Pass Command Stream Builder ----

pub struct PassBuilder {
    buf: Vec<u8>,
    cmd_count: u32,
    overflow: bool,
}

impl PassBuilder {
    pub fn new(clear_color: Option<Color>, clear_depth: Option<f32>) -> Self {
        let mut clear_flags = 0u32;
        if clear_color.is_some() {
            clear_flags |= CLEAR_COLOR;
        }
        if clear_depth.is_some() {
            clear_flags |= CLEAR_DEPTH;
        }
        let hdr = PassHeader {
            magic: PASS_MAGIC,
            clear_flags,
            clear_color: clear_color.unwrap_or(0),
            clear_depth: clear_depth.unwrap_or(1.0),
            cmd_count: 0,
            _reserved: [0; 3],
        };
        let mut buf = Vec::with_capacity(4096);
        buf.extend_from_slice(as_bytes(&[hdr]));
        Self { buf, cmd_count: 0, overflow: false }
    }

    pub fn clear_reuse(&mut self, clear_color: Option<Color>, clear_depth: Option<f32>) {
        self.buf.clear();
        self.cmd_count = 0;
        self.overflow = false;
        let mut clear_flags = 0u32;
        if clear_color.is_some() {
            clear_flags |= CLEAR_COLOR;
        }
        if clear_depth.is_some() {
            clear_flags |= CLEAR_DEPTH;
        }
        let hdr = PassHeader {
            magic: PASS_MAGIC,
            clear_flags,
            clear_color: clear_color.unwrap_or(0),
            clear_depth: clear_depth.unwrap_or(1.0),
            cmd_count: 0,
            _reserved: [0; 3],
        };
        self.buf.extend_from_slice(as_bytes(&[hdr]));
    }

    fn emit(&mut self, tag: u16, payload: &[u8]) {
        let total = 4 + payload.len();
        debug_assert!(total % 4 == 0 && total <= u16::MAX as usize);
        if self.overflow || self.buf.len() + total > MAX_PASS_STREAM {
            self.overflow = true;
            return;
        }
        self.buf.extend_from_slice(&tag.to_le_bytes());
        self.buf.extend_from_slice(&(total as u16).to_le_bytes());
        self.buf.extend_from_slice(payload);
        self.cmd_count += 1;
    }

    pub fn viewport(&mut self, x: u32, y: u32, w: u32, h: u32) -> &mut Self {
        self.emit(CMD_VIEWPORT, as_bytes(&[x, y, w, h]));
        self
    }

    pub fn scissor(&mut self, x: u32, y: u32, w: u32, h: u32) -> &mut Self {
        self.emit(CMD_SCISSOR, as_bytes(&[x, y, w, h]));
        self
    }

    pub fn pipeline(&mut self, pipeline_id: u32, state_flags: u32) -> &mut Self {
        self.emit(CMD_PIPELINE, as_bytes(&[pipeline_id, state_flags, 0u32]));
        self
    }

    pub fn uniforms(&mut self, u: &Uniforms) -> &mut Self {
        self.emit(CMD_UNIFORMS, as_bytes(&[*u]));
        self
    }

    pub fn bind_texture(&mut self, tex: Texture, sampler_flags: u32) -> &mut Self {
        self.emit(CMD_BIND_TEX, as_bytes(&[tex.0, sampler_flags]));
        self
    }

    pub fn bind_vertex_buffer(&mut self, buf: Buffer, offset_bytes: u32, stride_bytes: u32) -> &mut Self {
        self.emit(CMD_BIND_VB, as_bytes(&[buf.0, offset_bytes, stride_bytes]));
        self
    }

    pub fn bind_index_buffer(&mut self, buf: Buffer, offset_bytes: u32, index_type: u32) -> &mut Self {
        self.emit(CMD_BIND_IB, as_bytes(&[buf.0, offset_bytes, index_type]));
        self
    }

    pub fn draw(&mut self, first_vertex: u32, vertex_count: u32) -> &mut Self {
        self.emit(CMD_DRAW, as_bytes(&[first_vertex, vertex_count]));
        self
    }

    pub fn draw_indexed(&mut self, first_index: u32, index_count: u32, base_vertex: i32) -> &mut Self {
        self.emit(CMD_DRAW_INDEXED, as_bytes(&[first_index, index_count, base_vertex as u32]));
        self
    }

    pub fn finish(&mut self) -> io::Result<&[u8]> {
        if self.overflow {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "pass stream exceeded 64 KiB"));
        }
        self.buf[16..20].copy_from_slice(&self.cmd_count.to_le_bytes());
        Ok(&self.buf)
    }
}

// ---- Hardware ioctl helpers (Linux / VioletOS) ----

#[cfg(target_os = "linux")]
mod hw {
    use super::*;
    use std::fs::{File, OpenOptions};
    use std::os::fd::AsRawFd;

    const fn ioc(dir: u32, nr: u32, sz: usize) -> libc::c_ulong {
        ((dir as libc::c_ulong) << 30)
            | ((sz as libc::c_ulong) << 16)
            | ((b'V' as libc::c_ulong) << 8)
            | (nr as libc::c_ulong)
    }

    const IOC_GET_CAPS: libc::c_ulong = ioc(2, 0x80, size_of::<Caps>());
    const IOC_CREATE_BUF: libc::c_ulong = ioc(3, 0x81, size_of::<CreateBufReq>());
    const IOC_UPLOAD_BUF: libc::c_ulong = ioc(1, 0x82, size_of::<UploadBufReq>());
    const IOC_CREATE_TEX: libc::c_ulong = ioc(3, 0x83, size_of::<CreateTexReq>());
    const IOC_UPLOAD_TEX: libc::c_ulong = ioc(1, 0x84, size_of::<UploadTexReq>());
    const IOC_CREATE_TARGET: libc::c_ulong = ioc(3, 0x85, size_of::<CreateTargetReq>());
    const IOC_SUBMIT_PASS: libc::c_ulong = ioc(3, 0x86, size_of::<SubmitPassReq>());
    const IOC_PRESENT: libc::c_ulong = ioc(1, 0x87, size_of::<PresentReq>());
    const IOC_DESTROY: libc::c_ulong = ioc(1, 0x88, size_of::<DestroyReq>());
    const IOC_GET_STATS: libc::c_ulong = ioc(2, 0x89, size_of::<Stats>());

    pub struct HwDevice {
        file: File,
        pub caps: Caps,
    }

    impl HwDevice {
        pub fn open() -> io::Result<Self> {
            let file = OpenOptions::new().read(true).write(true).open(DEVICE_PATH)?;
            let mut caps = Caps::default();
            let rc = unsafe { libc::ioctl(file.as_raw_fd(), IOC_GET_CAPS as _, &mut caps) };
            if rc != 0 {
                return Err(io::Error::last_os_error());
            }
            if caps.abi_ver != ABI_VERSION {
                return Err(io::Error::new(io::ErrorKind::Unsupported, "unsupported GPU ABI version"));
            }
            Ok(Self { file, caps })
        }

        pub fn create_buf(&self, size: u32, usage: u32) -> io::Result<u32> {
            let mut req = CreateBufReq { size, usage, handle_out: 0, aligned_size_out: 0 };
            let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), IOC_CREATE_BUF as _, &mut req) };
            if rc != 0 { return Err(io::Error::last_os_error()); }
            Ok(req.handle_out)
        }

        pub fn upload_buf(&self, handle: u32, dst_off: u32, data: &[u8]) -> io::Result<()> {
            let req = UploadBufReq {
                handle,
                dst_off,
                len: data.len() as u32,
                _pad: 0,
                src_ptr: data.as_ptr() as u64,
            };
            let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), IOC_UPLOAD_BUF as _, &req) };
            if rc != 0 { return Err(io::Error::last_os_error()); }
            Ok(())
        }

        pub fn create_tex(&self, width: u32, height: u32, flags: u32) -> io::Result<(u32, u32)> {
            let mut req = CreateTexReq { width, height, format: TEX_FMT_RGBA8888, flags, handle_out: 0, pitch_out: 0 };
            let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), IOC_CREATE_TEX as _, &mut req) };
            if rc != 0 { return Err(io::Error::last_os_error()); }
            Ok((req.handle_out, req.pitch_out))
        }

        pub fn upload_tex(&self, handle: u32, y: u32, rows: u32, src_stride: u32, data: &[u8]) -> io::Result<()> {
            let req = UploadTexReq { handle, y, rows, src_stride, src_ptr: data.as_ptr() as u64 };
            let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), IOC_UPLOAD_TEX as _, &req) };
            if rc != 0 { return Err(io::Error::last_os_error()); }
            Ok(())
        }

        pub fn create_target(&self, width: u32, height: u32, flags: u32) -> io::Result<u32> {
            let mut req = CreateTargetReq { width, height, flags, handle_out: 0 };
            let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), IOC_CREATE_TARGET as _, &mut req) };
            if rc != 0 { return Err(io::Error::last_os_error()); }
            Ok(req.handle_out)
        }

        pub fn submit_pass(&self, target: u32, stream: &[u8]) -> io::Result<PassResult> {
            let mut req = SubmitPassReq {
                target,
                stream_len: stream.len() as u32,
                flags: 0,
                fence_out: 0,
                gpu_us_out: 0,
                _pad: 0,
                stream_ptr: stream.as_ptr() as u64,
            };
            let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), IOC_SUBMIT_PASS as _, &mut req) };
            if rc != 0 { return Err(io::Error::last_os_error()); }
            Ok(PassResult { fence: req.fence_out, gpu_us: req.gpu_us_out })
        }

        pub fn present(&self, target: u32, y: u32, h: u32) -> io::Result<()> {
            let req = PresentReq { target, y, h, flags: 0 };
            let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), IOC_PRESENT as _, &req) };
            if rc != 0 { return Err(io::Error::last_os_error()); }
            Ok(())
        }

        pub fn destroy(&self, handle: u32) -> io::Result<()> {
            let req = DestroyReq { handle, _pad: 0 };
            let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), IOC_DESTROY as _, &req) };
            if rc != 0 { return Err(io::Error::last_os_error()); }
            Ok(())
        }

        pub fn stats(&self) -> io::Result<Stats> {
            let mut st = Stats::default();
            let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), IOC_GET_STATS as _, &mut st) };
            if rc != 0 { return Err(io::Error::last_os_error()); }
            Ok(st)
        }
    }
}

// ---- Software 3D Rasterizer Fallback (executes exact V3D1 command streams) ----

struct SwTexture {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

struct SwTarget {
    w: u32,
    h: u32,
    color: Vec<u32>,
    depth: Option<Vec<f32>>,
}

struct SoftwareGpu {
    next_handle: u32,
    buffers: HashMap<u32, Vec<u8>>,
    textures: HashMap<u32, SwTexture>,
    targets: HashMap<u32, SwTarget>,
    stats: Stats,
}

#[derive(Clone, Copy)]
struct ShadedVert {
    clip: [f32; 4],
    uv: [f32; 2],
    color: [f32; 4],
}

impl ShadedVert {
    #[inline]
    fn lerp(a: ShadedVert, b: ShadedVert, t: f32) -> ShadedVert {
        let s = 1.0 - t;
        ShadedVert {
            clip: [
                a.clip[0] * s + b.clip[0] * t,
                a.clip[1] * s + b.clip[1] * t,
                a.clip[2] * s + b.clip[2] * t,
                a.clip[3] * s + b.clip[3] * t,
            ],
            uv: [a.uv[0] * s + b.uv[0] * t, a.uv[1] * s + b.uv[1] * t],
            color: [
                a.color[0] * s + b.color[0] * t,
                a.color[1] * s + b.color[1] * t,
                a.color[2] * s + b.color[2] * t,
                a.color[3] * s + b.color[3] * t,
            ],
        }
    }
}

impl SoftwareGpu {
    fn new() -> Self {
        Self {
            next_handle: 1,
            buffers: HashMap::new(),
            textures: HashMap::new(),
            targets: HashMap::new(),
            stats: Stats::default(),
        }
    }

    fn alloc_handle(&mut self) -> u32 {
        let h = self.next_handle;
        self.next_handle = self.next_handle.wrapping_add(1).max(1);
        h
    }

    fn create_buf(&mut self, size: u32) -> io::Result<u32> {
        if size == 0 || size > MAX_BUF_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid buffer size"));
        }
        let h = self.alloc_handle();
        self.buffers.insert(h, vec![0u8; size as usize]);
        self.stats.pool_used = self.stats.pool_used.saturating_add(size);
        Ok(h)
    }

    fn upload_buf(&mut self, handle: u32, dst_off: u32, data: &[u8]) -> io::Result<()> {
        let buf = self.buffers.get_mut(&handle).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "unknown buffer"))?;
        let end = (dst_off as usize).checked_add(data.len()).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "overflow"))?;
        if end > buf.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "buffer upload out of bounds"));
        }
        buf[dst_off as usize..end].copy_from_slice(data);
        Ok(())
    }

    fn create_tex(&mut self, w: u32, h: u32) -> io::Result<(u32, u32)> {
        if w == 0 || h == 0 || w > MAX_TEX_DIM || h > MAX_TEX_DIM {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid texture dims"));
        }
        let id = self.alloc_handle();
        let bytes = (w as usize) * (h as usize) * 4;
        self.textures.insert(id, SwTexture { w, h, rgba: vec![255u8; bytes] });
        self.stats.pool_used = self.stats.pool_used.saturating_add(bytes as u32);
        Ok((id, w * 4))
    }

    fn upload_tex(&mut self, handle: u32, y: u32, rows: u32, src_stride: u32, data: &[u8]) -> io::Result<()> {
        let tex = self.textures.get_mut(&handle).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "unknown texture"))?;
        if y.saturating_add(rows) > tex.h {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "texture rows out of bounds"));
        }
        let row_bytes = (tex.w as usize) * 4;
        let stride = if src_stride == 0 { row_bytes } else { src_stride as usize };
        if stride < row_bytes || (rows as usize) * stride > data.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid texture upload stride"));
        }
        for r in 0..rows as usize {
            let dst_off = ((y as usize) + r) * row_bytes;
            let src_off = r * stride;
            tex.rgba[dst_off..dst_off + row_bytes].copy_from_slice(&data[src_off..src_off + row_bytes]);
        }
        Ok(())
    }

    fn create_target(&mut self, w: u32, h: u32, flags: u32) -> io::Result<u32> {
        if w == 0 || h == 0 || w > MAX_TARGET_W || h > MAX_TARGET_H {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid target dims"));
        }
        let id = self.alloc_handle();
        let n = (w as usize) * (h as usize);
        let depth = if (flags & TARGET_HAS_DEPTH) != 0 { Some(vec![1.0f32; n]) } else { None };
        self.targets.insert(id, SwTarget { w, h, color: vec![0xff00_0000; n], depth });
        Ok(id)
    }

    fn destroy(&mut self, handle: u32) -> io::Result<()> {
        if let Some(b) = self.buffers.remove(&handle) {
            self.stats.pool_used = self.stats.pool_used.saturating_sub(b.len() as u32);
            return Ok(());
        }
        if let Some(t) = self.textures.remove(&handle) {
            self.stats.pool_used = self.stats.pool_used.saturating_sub(t.rgba.len() as u32);
            return Ok(());
        }
        if self.targets.remove(&handle).is_some() {
            return Ok(());
        }
        Err(io::Error::new(io::ErrorKind::InvalidInput, "unknown handle"))
    }

    fn submit_pass(&mut self, target_id: u32, stream: &[u8]) -> io::Result<PassResult> {
        let t0 = Instant::now();
        if stream.len() < size_of::<PassHeader>() || stream.len() > MAX_PASS_STREAM || (stream.len() & 3) != 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad pass stream size"));
        }
        let hdr: PassHeader = unsafe { std::ptr::read_unaligned(stream.as_ptr() as *const PassHeader) };
        if hdr.magic != PASS_MAGIC {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad pass magic"));
        }

        // Temporarily take target out of map so we can borrow buffers & textures cleanly.
        let mut target = self.targets.remove(&target_id).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "unknown target"))?;

        let res = self.execute_pass(&mut target, &hdr, &stream[size_of::<PassHeader>()..]);
        self.targets.insert(target_id, target);
        let draws = res?;

        let elapsed_us = t0.elapsed().as_micros().min(u32::MAX as u128) as u32;
        self.stats.passes += 1;
        self.stats.draws += draws as u64;
        self.stats.last_us = elapsed_us;
        if elapsed_us > self.stats.max_us {
            self.stats.max_us = elapsed_us;
        }
        Ok(PassResult { fence: self.stats.passes as u32, gpu_us: elapsed_us })
    }

    fn execute_pass(&self, target: &mut SwTarget, hdr: &PassHeader, body: &[u8]) -> io::Result<u32> {
        let (tw, th) = (target.w, target.h);
        if (hdr.clear_flags & CLEAR_COLOR) != 0 {
            fill_u32(&mut target.color, hdr.clear_color);
        }
        if (hdr.clear_flags & CLEAR_DEPTH) != 0 {
            if let Some(d) = target.depth.as_mut() {
                d.fill(hdr.clear_depth.clamp(0.0, 1.0));
            }
        }

        let mut vp = [0u32, 0u32, tw, th];
        let mut sc = [0i32, 0i32, tw as i32, th as i32];
        let mut pipe_id = PIPE_LIT_MESH;
        let mut state_flags = 0u32;
        let mut uniforms = Uniforms::default();
        let mut tex_handle = 0u32;
        let mut sampler_flags = 0u32;
        let mut vb: Option<(u32, u32, u32)> = None;
        let mut ib: Option<(u32, u32, u32)> = None;
        let mut draws = 0u32;

        let mut off = 0usize;
        let mut seen_cmds = 0u32;
        while off < body.len() {
            if off + 4 > body.len() {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "truncated TLV header"));
            }
            let tag = u16::from_le_bytes([body[off], body[off + 1]]);
            let sz = u16::from_le_bytes([body[off + 2], body[off + 3]]) as usize;
            if sz < 4 || (sz & 3) != 0 || off + sz > body.len() {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid TLV size"));
            }
            let p = &body[off + 4..off + sz];
            let rd_u32 = |i: usize| u32::from_le_bytes(p[i..i + 4].try_into().unwrap());
            match tag {
                CMD_VIEWPORT if sz == 20 => vp = [rd_u32(0), rd_u32(4), rd_u32(8), rd_u32(12)],
                CMD_SCISSOR if sz == 20 => {
                    let (x, y, w, h) = (rd_u32(0) as i32, rd_u32(4) as i32, rd_u32(8) as i32, rd_u32(12) as i32);
                    sc = [x.max(0), y.max(0), (x + w).min(tw as i32), (y + h).min(th as i32)];
                }
                CMD_PIPELINE if sz == 16 => {
                    pipe_id = rd_u32(0);
                    state_flags = rd_u32(4);
                }
                CMD_UNIFORMS if sz == 212 => {
                    uniforms = unsafe { std::ptr::read_unaligned(p.as_ptr() as *const Uniforms) };
                }
                CMD_BIND_TEX if sz == 12 => {
                    tex_handle = rd_u32(0);
                    sampler_flags = rd_u32(4);
                }
                CMD_BIND_VB if sz == 16 => vb = Some((rd_u32(0), rd_u32(4), rd_u32(8))),
                CMD_BIND_IB if sz == 16 => ib = Some((rd_u32(0), rd_u32(4), rd_u32(8))),
                CMD_DRAW if sz == 12 => {
                    let first = rd_u32(0);
                    let count = rd_u32(4);
                    if count < 3 || count % 3 != 0 || count > MAX_VERTS_PER_DRAW || draws >= MAX_DRAWS_PER_PASS {
                        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid draw count"));
                    }
                    let (vb_h, vb_off, stride) = vb.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no VB bound"))?;
                    let vbuf = self.buffers.get(&vb_h).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "unknown VB"))?;
                    let tex = if tex_handle != 0 { self.textures.get(&tex_handle) } else { None };
                    raster_draw(target, vp, sc, pipe_id, state_flags, &uniforms, tex, sampler_flags, vbuf, vb_off, stride, None, first, count, 0)?;
                    draws += 1;
                }
                CMD_DRAW_INDEXED if sz == 16 => {
                    let first_idx = rd_u32(0);
                    let count = rd_u32(4);
                    let base_v = rd_u32(8) as i32;
                    if count < 3 || count % 3 != 0 || count > MAX_VERTS_PER_DRAW || draws >= MAX_DRAWS_PER_PASS {
                        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid indexed draw count"));
                    }
                    let (vb_h, vb_off, stride) = vb.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no VB bound"))?;
                    let (ib_h, ib_off, idx_type) = ib.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no IB bound"))?;
                    let vbuf = self.buffers.get(&vb_h).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "unknown VB"))?;
                    let ibuf = self.buffers.get(&ib_h).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "unknown IB"))?;
                    let tex = if tex_handle != 0 { self.textures.get(&tex_handle) } else { None };
                    raster_draw(target, vp, sc, pipe_id, state_flags, &uniforms, tex, sampler_flags, vbuf, vb_off, stride, Some((ibuf.as_slice(), ib_off, idx_type)), first_idx, count, base_v)?;
                    draws += 1;
                }
                _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "unknown or malformed TLV command")),
            }
            off += sz;
            seen_cmds += 1;
        }
        if hdr.cmd_count != 0 && hdr.cmd_count != seen_cmds {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "cmd_count mismatch"));
        }
        Ok(draws)
    }
}

#[inline]
fn shade_vertex(pipe_id: u32, u: &Uniforms, vbuf: &[u8], vb_off: u32, stride: u32, idx: u32) -> io::Result<ShadedVert> {
    let at = (vb_off as usize)
        .checked_add((idx as usize).checked_mul(stride as usize).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "vb overflow"))?)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "vb overflow"))?;
    let expected = match pipe_id {
        PIPE_LIT_MESH => size_of::<LitVertex>(),
        PIPE_UNLIT_COLOR => size_of::<ColorVertex>(),
        PIPE_HUD_2D => size_of::<HudVertex>(),
        _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid pipeline")),
    };
    if stride as usize != expected || at + expected > vbuf.len() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "vertex read out of bounds"));
    }
    let mvp = Mat4(u.mvp);
    let alpha_mul = u.ambient_color[3];
    match pipe_id {
        PIPE_LIT_MESH => {
            let v: LitVertex = unsafe { std::ptr::read_unaligned(vbuf.as_ptr().add(at) as *const LitVertex) };
            let clip = mvp.mul_vec4([v.pos[0], v.pos[1], v.pos[2], 1.0]);
            let wn = Mat4(u.model).mul_dir(v.norm).normalize();
            let ldir = Vec3(u.light_dir[0], u.light_dir[1], u.light_dir[2]).normalize();
            let ndotl = wn.dot(ldir).max(0.0);
            let lr = u.ambient_color[0] + u.light_color[0] * ndotl;
            let lg = u.ambient_color[1] + u.light_color[1] * ndotl;
            let lb = u.ambient_color[2] + u.light_color[2] * ndotl;
            Ok(ShadedVert {
                clip,
                uv: v.uv,
                color: [
                    (v.color[0] * lr).clamp(0.0, 1.0),
                    (v.color[1] * lg).clamp(0.0, 1.0),
                    (v.color[2] * lb).clamp(0.0, 1.0),
                    (v.color[3] * alpha_mul).clamp(0.0, 1.0),
                ],
            })
        }
        PIPE_UNLIT_COLOR => {
            let v: ColorVertex = unsafe { std::ptr::read_unaligned(vbuf.as_ptr().add(at) as *const ColorVertex) };
            let clip = mvp.mul_vec4([v.pos[0], v.pos[1], v.pos[2], 1.0]);
            Ok(ShadedVert {
                clip,
                uv: [0.0, 0.0],
                color: [
                    v.color[0].clamp(0.0, 1.0),
                    v.color[1].clamp(0.0, 1.0),
                    v.color[2].clamp(0.0, 1.0),
                    (v.color[3] * alpha_mul).clamp(0.0, 1.0),
                ],
            })
        }
        PIPE_HUD_2D => {
            let v: HudVertex = unsafe { std::ptr::read_unaligned(vbuf.as_ptr().add(at) as *const HudVertex) };
            let clip = mvp.mul_vec4([v.pos[0], v.pos[1], 0.0, 1.0]);
            Ok(ShadedVert {
                clip,
                uv: v.uv,
                color: [
                    v.color[0].clamp(0.0, 1.0),
                    v.color[1].clamp(0.0, 1.0),
                    v.color[2].clamp(0.0, 1.0),
                    v.color[3].clamp(0.0, 1.0),
                ],
            })
        }
        _ => unreachable!(),
    }
}

#[inline]
fn sample_tex(tex: &SwTexture, u: f32, v: f32, sampler_flags: u32) -> [f32; 4] {
    let repeat = (sampler_flags & SAMPLER_REPEAT) != 0;
    let linear = (sampler_flags & SAMPLER_LINEAR) != 0;
    let wrap = |c: f32| if repeat { c.rem_euclid(1.0) } else { c.clamp(0.0, 1.0) };
    let (uu, vv) = (wrap(u), wrap(v));
    let (wf, hf) = (tex.w as f32, tex.h as f32);
    let fetch = |ix: i32, iy: i32| -> [f32; 4] {
        let x = if repeat { ix.rem_euclid(tex.w as i32) as usize } else { ix.clamp(0, tex.w as i32 - 1) as usize };
        let y = if repeat { iy.rem_euclid(tex.h as i32) as usize } else { iy.clamp(0, tex.h as i32 - 1) as usize };
        let o = (y * tex.w as usize + x) * 4;
        [
            tex.rgba[o] as f32 * (1.0 / 255.0),
            tex.rgba[o + 1] as f32 * (1.0 / 255.0),
            tex.rgba[o + 2] as f32 * (1.0 / 255.0),
            tex.rgba[o + 3] as f32 * (1.0 / 255.0),
        ]
    };
    if !linear {
        let ix = (uu * wf).floor() as i32;
        let iy = (vv * hf).floor() as i32;
        return fetch(ix, iy);
    }
    let fx = uu * wf - 0.5;
    let fy = vv * hf - 0.5;
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let c00 = fetch(x0, y0);
    let c10 = fetch(x0 + 1, y0);
    let c01 = fetch(x0, y0 + 1);
    let c11 = fetch(x0 + 1, y0 + 1);
    let mut out = [0.0f32; 4];
    for i in 0..4 {
        let top = c00[i] + (c10[i] - c00[i]) * tx;
        let bot = c01[i] + (c11[i] - c01[i]) * tx;
        out[i] = top + (bot - top) * ty;
    }
    out
}

/// Clip triangle against OpenGL near plane `z_clip + w_clip >= 0` (returns 0, 1, or 2 triangles).
fn clip_near(tri: [ShadedVert; 3]) -> ([ShadedVert; 4], usize) {
    let mut out = [tri[0]; 4];
    let mut n = 0usize;
    for i in 0..3 {
        let a = tri[i];
        let b = tri[(i + 1) % 3];
        let da = a.clip[2] + a.clip[3];
        let db = b.clip[2] + b.clip[3];
        let ia = da >= 0.0 && a.clip[3] > 1e-6;
        let ib = db >= 0.0 && b.clip[3] > 1e-6;
        if ia {
            out[n] = a;
            n += 1;
        }
        if ia != ib {
            let denom = da - db;
            let t = if denom.abs() > 1e-7 { (da / denom).clamp(0.0, 1.0) } else { 0.5 };
            out[n] = ShadedVert::lerp(a, b, t);
            n += 1;
        }
    }
    (out, n)
}

#[allow(clippy::too_many_arguments)]
fn raster_draw(
    target: &mut SwTarget,
    vp: [u32; 4],
    sc: [i32; 4],
    pipe_id: u32,
    state_flags: u32,
    u: &Uniforms,
    tex: Option<&SwTexture>,
    sampler_flags: u32,
    vbuf: &[u8],
    vb_off: u32,
    stride: u32,
    ib: Option<(&[u8], u32, u32)>,
    first: u32,
    count: u32,
    base_vertex: i32,
) -> io::Result<()> {
    let vp_x0 = vp[0] as i32;
    let vp_y0 = vp[1] as i32;
    let vp_x1 = (vp[0] + vp[2]) as i32;
    let vp_y1 = (vp[1] + vp[3]) as i32;
    let clip_x0 = vp_x0.max(sc[0]).max(0);
    let clip_y0 = vp_y0.max(sc[1]).max(0);
    let clip_x1 = vp_x1.min(sc[2]).min(target.w as i32);
    let clip_y1 = vp_y1.min(sc[3]).min(target.h as i32);
    if clip_x0 >= clip_x1 || clip_y0 >= clip_y1 {
        return Ok(());
    }

    let xscale = vp[2] as f32 * 0.5;
    let xoff = vp[0] as f32 + xscale;
    let yscale = vp[3] as f32 * 0.5;
    let yoff = vp[1] as f32 + yscale;

    let depth_test = (state_flags & STATE_DEPTH_TEST) != 0 && target.depth.is_some();
    let depth_write = (state_flags & STATE_DEPTH_WRITE) != 0 && target.depth.is_some();
    let depth_lequal = (state_flags & STATE_DEPTH_LEQUAL) != 0;
    let cull_back = (state_flags & STATE_CULL_BACK) != 0;
    let cull_front = (state_flags & STATE_CULL_FRONT) != 0;
    let blend_alpha = (state_flags & STATE_BLEND_ALPHA) != 0;
    let blend_add = (state_flags & STATE_BLEND_ADD) != 0;
    let use_tex = pipe_id != PIPE_UNLIT_COLOR && tex.is_some();
    let fog_start = u.fog_params[0];
    let fog_inv = u.fog_params[1];
    let use_fog = pipe_id == PIPE_LIT_MESH && fog_inv > 0.0;

    let read_index = |k: u32| -> io::Result<u32> {
        match ib {
            None => Ok(first + k),
            Some((ibuf, ib_off, idx_type)) => {
                let elem = if idx_type == INDEX_U16 { 2usize } else if idx_type == INDEX_U32 { 4usize } else {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad index type"));
                };
                let at = ib_off as usize + (first + k) as usize * elem;
                if at + elem > ibuf.len() {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "index out of bounds"));
                }
                let raw = if elem == 2 {
                    u16::from_le_bytes([ibuf[at], ibuf[at + 1]]) as i64
                } else {
                    u32::from_le_bytes(ibuf[at..at + 4].try_into().unwrap()) as i64
                };
                let v = raw + base_vertex as i64;
                if v < 0 || v > u32::MAX as i64 {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "negative vertex index"));
                }
                Ok(v as u32)
            }
        }
    };

    let tw = target.w as usize;
    let mut k = 0u32;
    while k < count {
        let v0 = shade_vertex(pipe_id, u, vbuf, vb_off, stride, read_index(k)?)?;
        let v1 = shade_vertex(pipe_id, u, vbuf, vb_off, stride, read_index(k + 1)?)?;
        let v2 = shade_vertex(pipe_id, u, vbuf, vb_off, stride, read_index(k + 2)?)?;
        k += 3;

        let (poly, n) = clip_near([v0, v1, v2]);
        if n < 3 {
            continue;
        }
        let tri_count = n - 2;
        for ti in 0..tri_count {
            let tv = [poly[0], poly[ti + 1], poly[ti + 2]];
            let inv_w = [1.0 / tv[0].clip[3], 1.0 / tv[1].clip[3], 1.0 / tv[2].clip[3]];
            let sx = [
                tv[0].clip[0] * inv_w[0] * xscale + xoff,
                tv[1].clip[0] * inv_w[1] * xscale + xoff,
                tv[2].clip[0] * inv_w[2] * xscale + xoff,
            ];
            let sy = [
                tv[0].clip[1] * inv_w[0] * yscale + yoff,
                tv[1].clip[1] * inv_w[1] * yscale + yoff,
                tv[2].clip[1] * inv_w[2] * yscale + yoff,
            ];
            let sz = [
                (tv[0].clip[2] * inv_w[0] * 0.5 + 0.5).clamp(0.0, 1.0),
                (tv[1].clip[2] * inv_w[1] * 0.5 + 0.5).clamp(0.0, 1.0),
                (tv[2].clip[2] * inv_w[2] * 0.5 + 0.5).clamp(0.0, 1.0),
            ];

            // Screen-space signed area: <0 is visual CCW (front), >0 is visual CW (back).
            let area = (sx[1] - sx[0]) * (sy[2] - sy[0]) - (sy[1] - sy[0]) * (sx[2] - sx[0]);
            if area.abs() < 1e-4 {
                continue;
            }
            if cull_back && area > 0.0 {
                continue;
            }
            if cull_front && area < 0.0 {
                continue;
            }
            let inv_area = 1.0 / area;

            let min_x = (sx[0].min(sx[1]).min(sx[2]).floor() as i32).max(clip_x0);
            let max_x = (sx[0].max(sx[1]).max(sx[2]).ceil() as i32).min(clip_x1 - 1);
            let min_y = (sy[0].min(sy[1]).min(sy[2]).floor() as i32).max(clip_y0);
            let max_y = (sy[0].max(sy[1]).max(sy[2]).ceil() as i32).min(clip_y1 - 1);
            if min_x > max_x || min_y > max_y {
                continue;
            }

            // Edge function increments (sign-normalized so inside means >= 0).
            let sign = if area < 0.0 { -1.0 } else { 1.0 };
            let e0_dx = (sy[1] - sy[2]) * sign;
            let e0_dy = (sx[2] - sx[1]) * sign;
            let e1_dx = (sy[2] - sy[0]) * sign;
            let e1_dy = (sx[0] - sx[2]) * sign;
            let e2_dx = (sy[0] - sy[1]) * sign;
            let e2_dy = (sx[1] - sx[0]) * sign;
            let norm = sign * inv_area;

            let px0 = min_x as f32 + 0.5;
            let py0 = min_y as f32 + 0.5;
            let mut row_e0 = ((sx[2] - sx[1]) * (py0 - sy[1]) - (sy[2] - sy[1]) * (px0 - sx[1])) * sign;
            let mut row_e1 = ((sx[0] - sx[2]) * (py0 - sy[2]) - (sy[0] - sy[2]) * (px0 - sx[2])) * sign;
            let mut row_e2 = ((sx[1] - sx[0]) * (py0 - sy[0]) - (sy[1] - sy[0]) * (px0 - sx[0])) * sign;

            // Pre-multiply attributes by inv_w for perspective-correct interpolation.
            let uv_w = [
                [tv[0].uv[0] * inv_w[0], tv[0].uv[1] * inv_w[0]],
                [tv[1].uv[0] * inv_w[1], tv[1].uv[1] * inv_w[1]],
                [tv[2].uv[0] * inv_w[2], tv[2].uv[1] * inv_w[2]],
            ];
            let col_w = [
                [tv[0].color[0] * inv_w[0], tv[0].color[1] * inv_w[0], tv[0].color[2] * inv_w[0], tv[0].color[3] * inv_w[0]],
                [tv[1].color[0] * inv_w[1], tv[1].color[1] * inv_w[1], tv[1].color[2] * inv_w[1], tv[1].color[3] * inv_w[1]],
                [tv[2].color[0] * inv_w[2], tv[2].color[1] * inv_w[2], tv[2].color[2] * inv_w[2], tv[2].color[3] * inv_w[2]],
            ];

            for y in min_y..=max_y {
                let mut w0 = row_e0;
                let mut w1 = row_e1;
                let mut w2 = row_e2;
                let row_off = y as usize * tw;
                for x in min_x..=max_x {
                    if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                        let b0 = w0 * norm;
                        let b1 = w1 * norm;
                        let b2 = 1.0 - b0 - b1;
                        let z = sz[0] * b0 + sz[1] * b1 + sz[2] * b2;
                        let idx = row_off + x as usize;
                        let pass_z = if depth_test {
                            let cur = target.depth.as_ref().unwrap()[idx];
                            if depth_lequal { z <= cur } else { z < cur }
                        } else {
                            true
                        };
                        if pass_z {
                            let iw = inv_w[0] * b0 + inv_w[1] * b1 + inv_w[2] * b2;
                            let w_eye = 1.0 / iw.max(1e-7);
                            let mut r = (col_w[0][0] * b0 + col_w[1][0] * b1 + col_w[2][0] * b2) * w_eye;
                            let mut g = (col_w[0][1] * b0 + col_w[1][1] * b1 + col_w[2][1] * b2) * w_eye;
                            let mut b = (col_w[0][2] * b0 + col_w[1][2] * b1 + col_w[2][2] * b2) * w_eye;
                            let mut a = (col_w[0][3] * b0 + col_w[1][3] * b1 + col_w[2][3] * b2) * w_eye;

                            if use_tex {
                                let tu = (uv_w[0][0] * b0 + uv_w[1][0] * b1 + uv_w[2][0] * b2) * w_eye;
                                let tv_c = (uv_w[0][1] * b0 + uv_w[1][1] * b1 + uv_w[2][1] * b2) * w_eye;
                                let tc = sample_tex(tex.unwrap(), tu, tv_c, sampler_flags);
                                r *= tc[0];
                                g *= tc[1];
                                b *= tc[2];
                                a *= tc[3];
                            }

                            if use_fog {
                                let f = ((w_eye - fog_start) * fog_inv).clamp(0.0, 1.0);
                                let inv_f = 1.0 - f;
                                r = r * inv_f + u.fog_color[0] * f;
                                g = g * inv_f + u.fog_color[1] * f;
                                b = b * inv_f + u.fog_color[2] * f;
                            }

                            if depth_write {
                                target.depth.as_mut().unwrap()[idx] = z;
                            }

                            if blend_alpha {
                                let a = a.clamp(0.0, 1.0);
                                if a > 0.002 {
                                    let dst = target.color[idx];
                                    let dr = ((dst >> 16) & 0xff) as f32 * (1.0 / 255.0);
                                    let dg = ((dst >> 8) & 0xff) as f32 * (1.0 / 255.0);
                                    let db = (dst & 0xff) as f32 * (1.0 / 255.0);
                                    let ia = 1.0 - a;
                                    let rr = ((r * a + dr * ia).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
                                    let gg = ((g * a + dg * ia).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
                                    let bb = ((b * a + db * ia).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
                                    target.color[idx] = 0xff00_0000 | (rr << 16) | (gg << 8) | bb;
                                }
                            } else if blend_add {
                                let a = a.clamp(0.0, 1.0);
                                let dst = target.color[idx];
                                let dr = ((dst >> 16) & 0xff) as f32 * (1.0 / 255.0);
                                let dg = ((dst >> 8) & 0xff) as f32 * (1.0 / 255.0);
                                let db = (dst & 0xff) as f32 * (1.0 / 255.0);
                                let rr = ((r * a + dr).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
                                let gg = ((g * a + dg).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
                                let bb = ((b * a + db).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
                                target.color[idx] = 0xff00_0000 | (rr << 16) | (gg << 8) | bb;
                            } else {
                                let rr = (r.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
                                let gg = (g.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
                                let bb = (b.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
                                target.color[idx] = 0xff00_0000 | (rr << 16) | (gg << 8) | bb;
                            }
                        }
                    }
                    w0 += e0_dx;
                    w1 += e1_dx;
                    w2 += e2_dx;
                }
                row_e0 += e0_dy;
                row_e1 += e1_dy;
                row_e2 += e2_dy;
            }
        }
    }
    Ok(())
}

// ---- Unified Public Gpu Client ----

enum Backend {
    #[cfg(target_os = "linux")]
    Hardware(hw::HwDevice),
    Software(SoftwareGpu),
}

pub struct Gpu {
    backend: Backend,
    caps: Caps,
}

impl Gpu {
    /// Open Adreno 610 hardware (`/dev/violet/gpu`) if present, otherwise fall back
    /// transparently to the software 3D backend (QEMU, Moto G Pure, macOS).
    pub fn open() -> Self {
        Self::open_hardware().unwrap_or_else(|_| Self::open_software())
    }

    /// Open hardware `/dev/violet/gpu` strictly (fails when hardware GPU is unavailable).
    pub fn open_hardware() -> io::Result<Self> {
        #[cfg(target_os = "linux")]
        {
            let dev = hw::HwDevice::open()?;
            let caps = dev.caps;
            return Ok(Self { backend: Backend::Hardware(dev), caps });
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(io::Error::new(io::ErrorKind::Unsupported, "/dev/violet/gpu is only available on VioletOS"))
        }
    }

    /// Explicitly open the CPU software 3D backend (useful for host tests and CPU-vs-GPU benchmarks).
    pub fn open_software() -> Self {
        let caps = Caps {
            abi_ver: ABI_VERSION,
            chip_id: 0,
            max_tex_dim: MAX_TEX_DIM,
            max_buf_bytes: MAX_BUF_BYTES,
            pool_total_bytes: 0,
            max_draws_per_pass: MAX_DRAWS_PER_PASS,
            features: FEAT_ALL,
            _pad: 0,
        };
        Self { backend: Backend::Software(SoftwareGpu::new()), caps }
    }

    pub fn is_hardware(&self) -> bool {
        match &self.backend {
            #[cfg(target_os = "linux")]
            Backend::Hardware(_) => true,
            Backend::Software(_) => false,
        }
    }

    pub fn caps(&self) -> Caps {
        self.caps
    }

    pub fn create_buffer(&mut self, size: u32, usage: u32) -> io::Result<Buffer> {
        let _ = usage;
        let h = match &mut self.backend {
            #[cfg(target_os = "linux")]
            Backend::Hardware(hw) => hw.create_buf(size, usage)?,
            Backend::Software(sw) => sw.create_buf(size)?,
        };
        Ok(Buffer(h))
    }

    pub fn upload_buffer(&mut self, buf: Buffer, dst_off: u32, data: &[u8]) -> io::Result<()> {
        match &mut self.backend {
            #[cfg(target_os = "linux")]
            Backend::Hardware(hw) => hw.upload_buf(buf.0, dst_off, data),
            Backend::Software(sw) => sw.upload_buf(buf.0, dst_off, data),
        }
    }

    /// Convenience helper: allocate a buffer and upload typed vertex/index slices once.
    pub fn create_buffer_with<T: Copy>(&mut self, data: &[T], usage: u32) -> io::Result<Buffer> {
        let bytes = as_bytes(data);
        let b = self.create_buffer(bytes.len() as u32, usage)?;
        self.upload_buffer(b, 0, bytes)?;
        Ok(b)
    }

    pub fn create_texture(&mut self, width: u32, height: u32, flags: u32) -> io::Result<(Texture, u32)> {
        let _ = flags;
        let (h, pitch) = match &mut self.backend {
            #[cfg(target_os = "linux")]
            Backend::Hardware(hw) => hw.create_tex(width, height, flags)?,
            Backend::Software(sw) => sw.create_tex(width, height)?,
        };
        Ok((Texture(h), pitch))
    }

    pub fn upload_texture(&mut self, tex: Texture, y: u32, rows: u32, src_stride: u32, rgba: &[u8]) -> io::Result<()> {
        match &mut self.backend {
            #[cfg(target_os = "linux")]
            Backend::Hardware(hw) => hw.upload_tex(tex.0, y, rows, src_stride, rgba),
            Backend::Software(sw) => sw.upload_tex(tex.0, y, rows, src_stride, rgba),
        }
    }

    /// Convenience helper: allocate an RGBA8888 texture and upload all rows once.
    pub fn create_texture_rgba(&mut self, width: u32, height: u32, rgba: &[u8]) -> io::Result<Texture> {
        let (t, _) = self.create_texture(width, height, 0)?;
        self.upload_texture(t, 0, height, width * 4, rgba)?;
        Ok(t)
    }

    pub fn create_target(&mut self, width: u32, height: u32, has_depth: bool) -> io::Result<Target> {
        let flags = if has_depth { TARGET_HAS_DEPTH } else { 0 };
        let h = match &mut self.backend {
            #[cfg(target_os = "linux")]
            Backend::Hardware(hw) => hw.create_target(width, height, flags)?,
            Backend::Software(sw) => sw.create_target(width, height, flags)?,
        };
        Ok(Target(h))
    }

    pub fn submit_pass(&mut self, target: Target, pass: &mut PassBuilder) -> io::Result<PassResult> {
        let stream = pass.finish()?;
        match &mut self.backend {
            #[cfg(target_os = "linux")]
            Backend::Hardware(hw) => hw.submit_pass(target.0, stream),
            Backend::Software(sw) => sw.submit_pass(target.0, stream),
        }
    }

    /// Present a hardware target directly via zero-copy A2D blit (`VIOLET_GPU_IOC_PRESENT`).
    /// On the software backend this is a no-op; call [`Self::present_with_screen`] or
    /// [`Self::copy_software_to_canvas`] to display software-rendered targets.
    pub fn present(&mut self, target: Target, y: u32, h: u32) -> io::Result<()> {
        let _ = (target, y, h);
        match &mut self.backend {
            #[cfg(target_os = "linux")]
            Backend::Hardware(hw) => hw.present(target.0, y, h),
            Backend::Software(_) => Ok(()),
        }
    }

    /// Present on either backend: uses zero-copy GPU A2D blit on hardware, or blits the
    /// software target into `canvas` and calls `screen.show(...)` on software fallback.
    pub fn present_with_screen(
        &mut self,
        target: Target,
        screen: Option<&mut Screen>,
        canvas: Option<&mut Canvas>,
        y: u32,
        h: u32,
    ) -> io::Result<()> {
        match &mut self.backend {
            #[cfg(target_os = "linux")]
            Backend::Hardware(hw) => hw.present(target.0, y, h),
            Backend::Software(sw) => {
                let tgt = sw.targets.get(&target.0).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "unknown target"))?;
                if let (Some(scr), Some(cv)) = (screen, canvas) {
                    blit_target_to_canvas(tgt, cv, y, h);
                    let rows = if h == 0 { (cv.h as u32).saturating_sub(y) } else { h.min((cv.h as u32).saturating_sub(y)) };
                    scr.show(cv, Rect::new(0, y as i32, cv.w as i32, (y + rows) as i32));
                }
                Ok(())
            }
        }
    }

    /// Copy software target pixels into a `Canvas` (returns false on hardware backend).
    pub fn copy_software_to_canvas(&self, target: Target, cv: &mut Canvas) -> bool {
        match &self.backend {
            #[cfg(target_os = "linux")]
            Backend::Hardware(_) => false,
            Backend::Software(sw) => {
                if let Some(tgt) = sw.targets.get(&target.0) {
                    blit_target_to_canvas(tgt, cv, 0, cv.h as u32);
                    true
                } else {
                    false
                }
            }
        }
    }

    /// Inspect rendered BGRA8888 pixels on the software backend (useful for unit tests).
    pub fn software_pixels(&self, target: Target) -> Option<(u32, u32, &[u32])> {
        match &self.backend {
            #[cfg(target_os = "linux")]
            Backend::Hardware(_) => None,
            Backend::Software(sw) => sw.targets.get(&target.0).map(|t| (t.w, t.h, t.color.as_slice())),
        }
    }

    pub fn destroy_buffer(&mut self, buf: Buffer) -> io::Result<()> {
        self.destroy_raw(buf.0)
    }
    pub fn destroy_texture(&mut self, tex: Texture) -> io::Result<()> {
        self.destroy_raw(tex.0)
    }
    pub fn destroy_target(&mut self, target: Target) -> io::Result<()> {
        self.destroy_raw(target.0)
    }

    fn destroy_raw(&mut self, handle: u32) -> io::Result<()> {
        match &mut self.backend {
            #[cfg(target_os = "linux")]
            Backend::Hardware(hw) => hw.destroy(handle),
            Backend::Software(sw) => sw.destroy(handle),
        }
    }

    pub fn stats(&self) -> io::Result<Stats> {
        match &self.backend {
            #[cfg(target_os = "linux")]
            Backend::Hardware(hw) => hw.stats(),
            Backend::Software(sw) => Ok(sw.stats),
        }
    }
}

fn blit_target_to_canvas(tgt: &SwTarget, cv: &mut Canvas, y_dst: u32, h_dst: u32) {
    let dst_h = if h_dst == 0 { (cv.h as u32).saturating_sub(y_dst) } else { h_dst.min((cv.h as u32).saturating_sub(y_dst)) };
    if dst_h == 0 || tgt.w == 0 || tgt.h == 0 {
        return;
    }
    if tgt.w as usize == cv.w && tgt.h == dst_h {
        for row in 0..dst_h as usize {
            let s0 = row * tgt.w as usize;
            let d0 = (y_dst as usize + row) * cv.w;
            copy_u32(&mut cv.px[d0..d0 + cv.w], &tgt.color[s0..s0 + cv.w]);
        }
        return;
    }
    // Nearest-neighbor scale when rendering at half-res / scaled target on software fallback.
    for row in 0..dst_h as usize {
        let sy = (row * tgt.h as usize) / dst_h as usize;
        let s0 = sy * tgt.w as usize;
        let d0 = (y_dst as usize + row) * cv.w;
        for x in 0..cv.w {
            let sx = (x * tgt.w as usize) / cv.w;
            cv.px[d0 + x] = tgt.color[s0 + sx];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rgb;

    #[test]
    fn perspective_maps_near_far_and_world_up_to_screen_top() {
        let proj = Mat4::perspective(std::f32::consts::FRAC_PI_2, 1.0, 1.0, 10.0);
        // Near plane z = -1 -> NDC z = -1 -> depth 0.0
        let n = proj.mul_vec4([0.0, 0.0, -1.0, 1.0]);
        assert!((n[2] / n[3] + 1.0).abs() < 1e-5, "near ndc z = {}", n[2] / n[3]);
        // Far plane z = -10 -> NDC z = +1 -> depth 1.0
        let f = proj.mul_vec4([0.0, 0.0, -10.0, 1.0]);
        assert!((f[2] / f[3] - 1.0).abs() < 1e-5, "far ndc z = {}", f[2] / f[3]);
        // World +Y at z = -2 -> NDC y < 0 (top half of screen with yscale = +h/2)
        let up = proj.mul_vec4([0.0, 1.0, -2.0, 1.0]);
        assert!(up[1] / up[3] < 0.0, "world +Y must map to NDC y < 0");
    }

    #[test]
    fn software_pipeline_renders_lit_textured_depth_tested_and_hud_pass() {
        let mut gpu = Gpu::open_software();
        assert!(!gpu.is_hardware());
        let tgt = gpu.create_target(128, 128, true).unwrap();

        // 2x2 RGBA8 texture: solid green (0, 255, 0, 255)
        let tex_pixels = [0u8, 255, 0, 255].repeat(4);
        let tex = gpu.create_texture_rgba(2, 2, &tex_pixels).unwrap();

        // Far red quad (z = -4) and closer green-textured quad (z = -2) overlapping center.
        let verts = [
            // Far red quad (CCW facing camera)
            LitVertex { pos: [-1.0, -1.0, -4.0], norm: [0.0, 0.0, 1.0], uv: [0.0, 0.0], color: [1.0, 0.0, 0.0, 1.0] },
            LitVertex { pos: [ 1.0, -1.0, -4.0], norm: [0.0, 0.0, 1.0], uv: [1.0, 0.0], color: [1.0, 0.0, 0.0, 1.0] },
            LitVertex { pos: [ 1.0,  1.0, -4.0], norm: [0.0, 0.0, 1.0], uv: [1.0, 1.0], color: [1.0, 0.0, 0.0, 1.0] },
            LitVertex { pos: [-1.0,  1.0, -4.0], norm: [0.0, 0.0, 1.0], uv: [0.0, 1.0], color: [1.0, 0.0, 0.0, 1.0] },
            // Near white quad (textured green, drawn FIRST to verify Z-buffer blocks far red!)
            LitVertex { pos: [-0.5, -0.5, -2.0], norm: [0.0, 0.0, 1.0], uv: [0.0, 0.0], color: [1.0, 1.0, 1.0, 1.0] },
            LitVertex { pos: [ 0.5, -0.5, -2.0], norm: [0.0, 0.0, 1.0], uv: [1.0, 0.0], color: [1.0, 1.0, 1.0, 1.0] },
            LitVertex { pos: [ 0.5,  0.5, -2.0], norm: [0.0, 0.0, 1.0], uv: [1.0, 1.0], color: [1.0, 1.0, 1.0, 1.0] },
            LitVertex { pos: [-0.5,  0.5, -2.0], norm: [0.0, 0.0, 1.0], uv: [0.0, 1.0], color: [1.0, 1.0, 1.0, 1.0] },
        ];
        let indices: [u16; 12] = [
            4, 5, 6, 4, 6, 7, // near quad first
            0, 1, 2, 0, 2, 3, // far quad second
        ];
        let vb = gpu.create_buffer_with(&verts, BUF_VERTEX).unwrap();
        let ib = gpu.create_buffer_with(&indices, BUF_INDEX).unwrap();

        // 2D HUD blue bar in top-left (0..32, 0..16)
        let hud_verts = [
            HudVertex { pos: [0.0, 0.0], uv: [0.0, 0.0], color: [0.0, 0.0, 1.0, 1.0] },
            HudVertex { pos: [0.0, 16.0], uv: [0.0, 1.0], color: [0.0, 0.0, 1.0, 1.0] },
            HudVertex { pos: [32.0, 16.0], uv: [1.0, 1.0], color: [0.0, 0.0, 1.0, 1.0] },
            HudVertex { pos: [0.0, 0.0], uv: [0.0, 0.0], color: [0.0, 0.0, 1.0, 1.0] },
            HudVertex { pos: [32.0, 16.0], uv: [1.0, 1.0], color: [0.0, 0.0, 1.0, 1.0] },
            HudVertex { pos: [32.0, 0.0], uv: [1.0, 0.0], color: [0.0, 0.0, 1.0, 1.0] },
        ];
        let hud_vb = gpu.create_buffer_with(&hud_verts, BUF_VERTEX).unwrap();

        let proj = Mat4::perspective(std::f32::consts::FRAC_PI_2, 1.0, 0.5, 20.0);
        let u3d = Uniforms {
            mvp: proj.0,
            model: Mat4::IDENTITY.0,
            light_dir: [0.0, 0.0, 1.0, 0.0],
            light_color: [1.0, 1.0, 1.0, 0.0],
            ambient_color: [0.0, 0.0, 0.0, 1.0],
            ..Uniforms::default()
        };
        let uhud = Uniforms {
            mvp: Mat4::ortho_2d(0.0, 128.0, 128.0, 0.0).0,
            ..Uniforms::default()
        };

        let mut pass = PassBuilder::new(Some(rgb(16, 18, 24)), Some(1.0));
        pass.viewport(0, 0, 128, 128)
            .scissor(0, 0, 128, 128)
            .pipeline(PIPE_LIT_MESH, STATE_DEPTH_TEST | STATE_DEPTH_WRITE | STATE_CULL_BACK)
            .uniforms(&u3d)
            .bind_vertex_buffer(vb, 0, size_of::<LitVertex>() as u32)
            .bind_index_buffer(ib, 0, INDEX_U16)
            .bind_texture(tex, SAMPLER_LINEAR)
            .draw_indexed(0, 6, 0)
            .bind_texture(Texture(0), 0)
            .draw_indexed(6, 6, 0)
            .pipeline(PIPE_HUD_2D, STATE_BLEND_ALPHA)
            .uniforms(&uhud)
            .bind_texture(Texture(0), 0)
            .bind_vertex_buffer(hud_vb, 0, size_of::<HudVertex>() as u32)
            .draw(0, 6);

        let res = gpu.submit_pass(tgt, &mut pass).unwrap();
        assert_eq!(res.fence, 1);

        let (w, _h, px) = gpu.software_pixels(tgt).unwrap();
        // Center (64,64) must be GREEN (near quad won depth test over far red quad!)
        let center = px[64 * w as usize + 64];
        assert_eq!(center, rgb(0, 255, 0), "center should be near green quad, got {center:#010x}");
        // Corner of HUD (8,8) must be BLUE
        let hud_px = px[8 * w as usize + 8];
        assert_eq!(hud_px, rgb(0, 0, 255), "hud should be blue, got {hud_px:#010x}");
        // Background (120,120) must be clear color
        let bg_px = px[120 * w as usize + 120];
        assert_eq!(bg_px, rgb(16, 18, 24), "bg should be clear color, got {bg_px:#010x}");

        let st = gpu.stats().unwrap();
        assert_eq!((st.passes, st.draws), (1, 3));
    }
}
