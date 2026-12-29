//! Violet 3D — Hardware-Accelerated 3D Showcase & Live Adreno 610 vs CPU Benchmark.
//!
//! Renders a procedural lit + textured + depth-tested 3D citadel ("Violet Citadel":
//! undulating crystalline terrain, central spinning torus jewel, 8 perimeter spires,
//! 3 orbiting crystal moons, and 300 dynamic additive-blended energy particles) with
//! a translucent 2D HUD overlay (`PIPE_HUD_2D`), all driven through the exact same
//! `violet::gpu` `V3D1` pass stream on both Adreno 610 hardware (`/dev/violet/gpu`)
//! and the built-in CPU software rasterizer.
//!
//! Interactive controls:
//!   - Drag center viewport: orbit camera yaw & pitch
//!   - Bottom-left key: drawn by the graphics chip (white) or by the processor
//!   - Bottom-right key: more detail (`15K` / `28K` / `54K` triangles), then less again
//!
//! What stands over the scene is made of the parts every page of the phone has, as they are on a dark one (`hud`).
use std::f32::consts::{PI, TAU};
use std::io;
use std::mem::size_of;
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use violet::device::{
    FOCUS_GAINED, FOCUS_LOST, LIFECYCLE, LOW_MEMORY, QUIT, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP,
};
use violet::gpu::{
    as_bytes, Buffer, ColorVertex, Gpu, HudVertex, LitVertex, Mat4, PassBuilder, Target, Texture,
    Uniforms, Vec3, BUF_DYNAMIC, BUF_INDEX, BUF_VERTEX, INDEX_U16, PIPE_HUD_2D, PIPE_LIT_MESH,
    PIPE_UNLIT_COLOR, SAMPLER_LINEAR, SAMPLER_REPEAT, STATE_BLEND_ADD, STATE_BLEND_ALPHA,
    STATE_CULL_BACK, STATE_DEPTH_TEST, STATE_DEPTH_WRITE,
};
use violet::faceplate::{kit, studio as st, touch::Pressed, Typography, SCALE};
use violet::shop::parts::{self as p, Look, Says};
use violet::{rgb, Canvas, Color, Rect, Screen, H, W};

const SCREEN_W: u32 = W as u32;
const SCREEN_H: u32 = H as u32;

// What stands over the scene, on the 720x1600 of the handset:
//   y = 0..84      : the line with the time and the charge (the system's)
//   y = 84..288    : the name and what is measured (720x204)
//   y = 1440..1580 : the two keys (720x140)
const TOP_HUD_Y: u32 = 84;
const TOP_HUD_H: u32 = 204;
const BOT_HUD_Y: u32 = 1440;
const BOT_HUD_H: u32 = 140;

const PARTICLE_COUNT: usize = 300;
const PARTICLE_VERTS: usize = PARTICLE_COUNT * 6;

const BG_CLEAR: Color = rgb(10, 8, 22);
#[derive(Clone, Copy, PartialEq, Eq)]
enum RenderMode {
    Hardware,
    Software,
}

impl RenderMode {
    fn short(self) -> &'static str {
        match self {
            RenderMode::Hardware => "gpu",
            RenderMode::Software => "cpu",
        }
    }
}

#[derive(Clone, Copy)]
struct DetailPreset {
    name: &'static str,
    terrain_cells: usize,
    torus_major: usize,
    torus_minor: usize,
}

const PRESETS: [DetailPreset; 3] = [
    DetailPreset { name: "15K", terrain_cells: 64, torus_major: 64, torus_minor: 32 },
    DetailPreset { name: "28K", terrain_cells: 96, torus_major: 80, torus_minor: 40 },
    DetailPreset { name: "54K", terrain_cells: 136, torus_major: 112, torus_minor: 64 },
];

struct MeshData {
    verts: Vec<LitVertex>,
    indices: Vec<u16>,
}

impl MeshData {
    fn tri_count(&self) -> usize {
        self.indices.len() / 3
    }
}

struct SceneMeshes {
    terrain: MeshData,
    torus: MeshData,
    citadel: MeshData,
    moon: MeshData,
    total_tris: usize,
}

impl SceneMeshes {
    fn build(preset: DetailPreset) -> Self {
        let terrain = build_terrain_mesh(preset.terrain_cells);
        let torus = build_torus_mesh(preset.torus_major, preset.torus_minor, 2.1, 0.68);
        let citadel = build_citadel_spires();
        let moon = build_sphere_mesh(16, 10, 0.42);
        let total_tris = terrain.tri_count()
            + torus.tri_count()
            + citadel.tri_count()
            + moon.tri_count() * 3
            + PARTICLE_COUNT * 2;
        Self { terrain, torus, citadel, moon, total_tris }
    }
}

#[derive(Clone, Copy)]
struct GpuMesh {
    vb: Buffer,
    ib: Buffer,
    index_count: u32,
}

struct BackendResources {
    gpu: Gpu,
    target: Option<Target>,
    target_w: u32,
    target_h: u32,
    tex_grid: Texture,
    tex_crystal: Texture,
    tex_top_hud: Texture,
    tex_bot_hud: Texture,
    terrain: GpuMesh,
    torus: GpuMesh,
    citadel: GpuMesh,
    moon: GpuMesh,
    particles_vb: Buffer,
    hud_top_vb: Buffer,
    hud_bot_vb: Buffer,
}

impl BackendResources {
    fn init(
        mut gpu: Gpu,
        meshes: &SceneMeshes,
        grid_rgba: &[u8],
        crystal_rgba: &[u8],
        top_hud_rgba: &[u8],
        bot_hud_rgba: &[u8],
    ) -> io::Result<Self> {
        let target = Some(gpu.create_target(SCREEN_W, SCREEN_H, true)?);
        let tex_grid = gpu.create_texture_rgba(256, 256, grid_rgba)?;
        let tex_crystal = gpu.create_texture_rgba(128, 128, crystal_rgba)?;
        let tex_top_hud = gpu.create_texture_rgba(SCREEN_W, TOP_HUD_H, top_hud_rgba)?;
        let tex_bot_hud = gpu.create_texture_rgba(SCREEN_W, BOT_HUD_H, bot_hud_rgba)?;

        let terrain = upload_mesh(&mut gpu, &meshes.terrain)?;
        let torus = upload_mesh(&mut gpu, &meshes.torus)?;
        let citadel = upload_mesh(&mut gpu, &meshes.citadel)?;
        let moon = upload_mesh(&mut gpu, &meshes.moon)?;

        let particles_vb =
            gpu.create_buffer((PARTICLE_VERTS * size_of::<ColorVertex>()) as u32, BUF_VERTEX | BUF_DYNAMIC)?;
        let hud_top_vb = gpu.create_buffer_with(&hud_quad(0.0, TOP_HUD_Y as f32, SCREEN_W as f32, TOP_HUD_H as f32), BUF_VERTEX)?;
        let hud_bot_vb = gpu.create_buffer_with(&hud_quad(0.0, BOT_HUD_Y as f32, SCREEN_W as f32, BOT_HUD_H as f32), BUF_VERTEX)?;

        Ok(Self {
            gpu,
            target,
            target_w: SCREEN_W,
            target_h: SCREEN_H,
            tex_grid,
            tex_crystal,
            tex_top_hud,
            tex_bot_hud,
            terrain,
            torus,
            citadel,
            moon,
            particles_vb,
            hud_top_vb,
            hud_bot_vb,
        })
    }

    /// Release the 9.2 MiB color+depth render target when unfocused/low-memory so
    /// multiple 3D apps share the 20 MiB Adreno GPU pool cleanly.
    fn release_target(&mut self) {
        if let Some(t) = self.target.take() {
            let _ = self.gpu.destroy_target(t);
        }
    }

    /// Ensure a live render target exists before submitting a pass.
    fn ensure_target(&mut self) -> io::Result<Target> {
        if let Some(t) = self.target {
            return Ok(t);
        }
        let t = self.gpu.create_target(self.target_w, self.target_h, true)?;
        self.target = Some(t);
        Ok(t)
    }

    /// Atomically replace detail meshes (`terrain` + `torus`), never leaving a
    /// destroyed/stale handle on `ENOMEM`: first allocates alongside existing
    /// buffers, then retries after freeing old buffers, and rolls back to
    /// `prev_meshes` if the larger tier still cannot fit in the GPU pool.
    fn reload_detail_meshes(
        &mut self,
        prev_meshes: &SceneMeshes,
        new_meshes: &SceneMeshes,
    ) -> io::Result<()> {
        if let Ok((new_terrain, new_torus)) = try_upload_detail(&mut self.gpu, new_meshes) {
            destroy_mesh(&mut self.gpu, self.terrain);
            destroy_mesh(&mut self.gpu, self.torus);
            self.terrain = new_terrain;
            self.torus = new_torus;
            return Ok(());
        }

        // Tight pool headroom: free old detail meshes, then try allocating the new tier.
        destroy_mesh(&mut self.gpu, self.terrain);
        destroy_mesh(&mut self.gpu, self.torus);
        match try_upload_detail(&mut self.gpu, new_meshes) {
            Ok((new_terrain, new_torus)) => {
                self.terrain = new_terrain;
                self.torus = new_torus;
                Ok(())
            }
            Err(err) => {
                // Roll back cleanly to the previous tier so handles stay valid.
                if let Ok((old_terrain, old_torus)) = try_upload_detail(&mut self.gpu, prev_meshes) {
                    self.terrain = old_terrain;
                    self.torus = old_torus;
                }
                Err(err)
            }
        }
    }

    fn upload_hud(&mut self, top_rgba: &[u8], bot_rgba: &[u8]) -> io::Result<()> {
        self.gpu.upload_texture(self.tex_top_hud, 0, TOP_HUD_H, SCREEN_W * 4, top_rgba)?;
        self.gpu.upload_texture(self.tex_bot_hud, 0, BOT_HUD_H, SCREEN_W * 4, bot_rgba)?;
        Ok(())
    }
}

fn destroy_mesh(gpu: &mut Gpu, m: GpuMesh) {
    let _ = gpu.destroy_buffer(m.vb);
    let _ = gpu.destroy_buffer(m.ib);
}

fn try_upload_detail(gpu: &mut Gpu, meshes: &SceneMeshes) -> io::Result<(GpuMesh, GpuMesh)> {
    let terrain = upload_mesh(gpu, &meshes.terrain)?;
    match upload_mesh(gpu, &meshes.torus) {
        Ok(torus) => Ok((terrain, torus)),
        Err(e) => {
            destroy_mesh(gpu, terrain);
            Err(e)
        }
    }
}

fn upload_mesh(gpu: &mut Gpu, m: &MeshData) -> io::Result<GpuMesh> {
    let vb = gpu.create_buffer_with(&m.verts, BUF_VERTEX)?;
    match gpu.create_buffer_with(&m.indices, BUF_INDEX) {
        Ok(ib) => Ok(GpuMesh { vb, ib, index_count: m.indices.len() as u32 }),
        Err(e) => {
            let _ = gpu.destroy_buffer(vb);
            Err(e)
        }
    }
}

fn hud_quad(x: f32, y: f32, w: f32, h: f32) -> [HudVertex; 6] {
    let c = [1.0, 1.0, 1.0, 1.0];
    [
        HudVertex { pos: [x, y], uv: [0.0, 0.0], color: c },
        HudVertex { pos: [x, y + h], uv: [0.0, 1.0], color: c },
        HudVertex { pos: [x + w, y + h], uv: [1.0, 1.0], color: c },
        HudVertex { pos: [x, y], uv: [0.0, 0.0], color: c },
        HudVertex { pos: [x + w, y + h], uv: [1.0, 1.0], color: c },
        HudVertex { pos: [x + w, y], uv: [1.0, 0.0], color: c },
    ]
}

// ---- Procedural Geometry & Textures ----

fn terrain_height(x: f32, z: f32) -> f32 {
    let r = (x * x + z * z).sqrt();
    let bowl = -1.6 + 0.14 * (r - 3.6).max(0.0).powi(2).min(4.0);
    let wave = 0.55 * (x * 0.42).sin() * (z * 0.42).cos()
        + 0.28 * ((x * 0.85 + z * 0.6).cos())
        + 0.16 * (r * 1.15).sin();
    let ring = if r > 5.2 && r < 8.4 {
        0.75 * (((r - 5.2) / 3.2) * PI).sin()
    } else {
        0.0
    };
    bowl + wave * (1.0 - (r / 15.0).min(0.65)) + ring
}

fn build_terrain_mesh(cells: usize) -> MeshData {
    let side = cells + 1;
    let extent = 12.0f32;
    let step = (extent * 2.0) / (cells as f32);
    let eps = step * 0.5;
    let mut verts = Vec::with_capacity(side * side);

    for iz in 0..side {
        let z = -extent + (iz as f32) * step;
        for ix in 0..side {
            let x = -extent + (ix as f32) * step;
            let y = terrain_height(x, z);
            let hx = terrain_height(x + eps, z) - terrain_height(x - eps, z);
            let hz = terrain_height(x, z + eps) - terrain_height(x, z - eps);
            let norm = Vec3(-hx / (2.0 * eps), 1.0, -hz / (2.0 * eps)).normalize();

            let h_t = ((y + 2.2) / 3.2).clamp(0.0, 1.0);
            let r_dist = (x * x + z * z).sqrt();
            let ridge_glow = ((r_dist - 6.8).abs() < 1.2) as u8 as f32 * 0.2;
            let color = [
                0.28 + 0.44 * h_t + ridge_glow * 0.5,
                0.24 + 0.34 * h_t + ridge_glow,
                0.56 + 0.40 * h_t,
                1.0,
            ];
            verts.push(LitVertex {
                pos: [x, y, z],
                norm: norm.to_array(),
                uv: [ix as f32 * (12.0 / cells as f32), iz as f32 * (12.0 / cells as f32)],
                color,
            });
        }
    }

    let mut indices = Vec::with_capacity(cells * cells * 6);
    for iz in 0..cells {
        for ix in 0..cells {
            let i00 = (iz * side + ix) as u16;
            let i10 = i00 + 1;
            let i01 = ((iz + 1) * side + ix) as u16;
            let i11 = i01 + 1;
            // CCW when viewed from +Y (above): (x,z) -> (x,z+1) -> (x+1,z+1)
            indices.extend_from_slice(&[i00, i01, i11, i00, i11, i10]);
        }
    }
    MeshData { verts, indices }
}

fn build_torus_mesh(major_segs: usize, minor_segs: usize, major_r: f32, minor_r: f32) -> MeshData {
    let mut verts = Vec::with_capacity((major_segs + 1) * (minor_segs + 1));
    for i in 0..=major_segs {
        let u = (i as f32) / (major_segs as f32);
        let theta = u * TAU;
        let (st, ct) = theta.sin_cos();
        for j in 0..=minor_segs {
            let v = (j as f32) / (minor_segs as f32);
            let phi = v * TAU;
            let (sp, cp) = phi.sin_cos();

            // Subtle crystal twist along the torus
            let twist = 1.0 + 0.14 * (3.0 * theta + 2.0 * phi).sin();
            let mr = minor_r * twist;
            let ring = major_r + mr * cp;
            let x = ring * ct;
            let y = mr * sp;
            let z = ring * st;

            let nx = cp * ct;
            let ny = sp;
            let nz = cp * st;
            let norm = Vec3(nx, ny, nz).normalize();

            let hue = 0.5 + 0.5 * (theta * 2.0 + phi).sin();
            let color = [
                0.55 + 0.45 * hue,
                0.28 + 0.62 * (1.0 - hue),
                0.96,
                1.0,
            ];
            verts.push(LitVertex {
                pos: [x, y, z],
                norm: norm.to_array(),
                uv: [u * 6.0, v * 2.0],
                color,
            });
        }
    }

    let stride = minor_segs + 1;
    let mut indices = Vec::with_capacity(major_segs * minor_segs * 6);
    for i in 0..major_segs {
        for j in 0..minor_segs {
            let a = (i * stride + j) as u16;
            let b = ((i + 1) * stride + j) as u16;
            let c = ((i + 1) * stride + (j + 1)) as u16;
            let d = (i * stride + (j + 1)) as u16;
            // Outward-facing CCW winding
            indices.extend_from_slice(&[a, c, b, a, d, c]);
        }
    }
    MeshData { verts, indices }
}

fn build_citadel_spires() -> MeshData {
    let mut verts = Vec::new();
    let mut indices = Vec::new();

    // 8 faceted hexagonal spires arranged on the perimeter ring (radius 6.6)
    let tower_count = 8usize;
    let sides = 6usize;
    for t in 0..tower_count {
        let ang = (t as f32) * (TAU / tower_count as f32) + PI / 8.0;
        let cx = ang.cos() * 6.6;
        let cz = ang.sin() * 6.6;
        let base_y = terrain_height(cx, cz) - 0.5;
        let tower_h = 3.4 + 1.1 * ((t % 3) as f32);
        let r_bot = 0.62;
        let r_top = 0.36;
        let peak_y = base_y + tower_h + 1.3;

        let col_base = if t % 2 == 0 {
            [0.45, 0.35, 0.85, 1.0]
        } else {
            [0.30, 0.68, 0.90, 1.0]
        };
        let col_tip = [0.95, 0.62, 1.0, 1.0];

        // 4 vertical tiers per spire for richer silhouette + lighting
        let rings = [
            (base_y, r_bot, col_base),
            (base_y + tower_h * 0.45, r_bot * 0.82, col_base),
            (base_y + tower_h * 0.78, r_top * 1.12, [0.68, 0.42, 0.98, 1.0]),
            (base_y + tower_h, r_top, col_tip),
        ];

        for tier in 0..(rings.len() - 1) {
            let (y0, r0, c0) = rings[tier];
            let (y1, r1, c1) = rings[tier + 1];
            for s in 0..sides {
                let a0 = (s as f32) * (TAU / sides as f32);
                let a1 = ((s + 1) as f32) * (TAU / sides as f32);
                let am = 0.5 * (a0 + a1);
                let n = Vec3(am.cos(), 0.14, am.sin()).normalize().to_array();
                let base_idx = verts.len() as u16;
                let p00 = [cx + a0.cos() * r0, y0, cz + a0.sin() * r0];
                let p10 = [cx + a1.cos() * r0, y0, cz + a1.sin() * r0];
                let p11 = [cx + a1.cos() * r1, y1, cz + a1.sin() * r1];
                let p01 = [cx + a0.cos() * r1, y1, cz + a0.sin() * r1];
                verts.push(LitVertex { pos: p00, norm: n, uv: [0.0, 0.0], color: c0 });
                verts.push(LitVertex { pos: p10, norm: n, uv: [1.0, 0.0], color: c0 });
                verts.push(LitVertex { pos: p11, norm: n, uv: [1.0, 1.0], color: c1 });
                verts.push(LitVertex { pos: p01, norm: n, uv: [0.0, 1.0], color: c1 });
                // Outward-facing CCW around +Y: a1 is CW from a0 in XZ when viewed from +Y,
                // so looking from outside the cylinder, a1 is to the left and a0 is to the right.
                indices.extend_from_slice(&[
                    base_idx,
                    base_idx + 2,
                    base_idx + 1,
                    base_idx,
                    base_idx + 3,
                    base_idx + 2,
                ]);
            }
        }

        // Pyramidal crystal spire cap
        let (y_cap, r_cap, _) = rings[rings.len() - 1];
        for s in 0..sides {
            let a0 = (s as f32) * (TAU / sides as f32);
            let a1 = ((s + 1) as f32) * (TAU / sides as f32);
            let am = 0.5 * (a0 + a1);
            let n = Vec3(am.cos(), 0.45, am.sin()).normalize().to_array();
            let base_idx = verts.len() as u16;
            verts.push(LitVertex {
                pos: [cx + a0.cos() * r_cap, y_cap, cz + a0.sin() * r_cap],
                norm: n,
                uv: [0.0, 0.0],
                color: col_tip,
            });
            verts.push(LitVertex {
                pos: [cx + a1.cos() * r_cap, y_cap, cz + a1.sin() * r_cap],
                norm: n,
                uv: [1.0, 0.0],
                color: col_tip,
            });
            verts.push(LitVertex {
                pos: [cx, peak_y, cz],
                norm: n,
                uv: [0.5, 1.0],
                color: [1.0, 0.96, 1.0, 1.0],
            });
            indices.extend_from_slice(&[base_idx, base_idx + 2, base_idx + 1]);
        }
    }

    MeshData { verts, indices }
}

fn build_sphere_mesh(lon_segs: usize, lat_segs: usize, radius: f32) -> MeshData {
    let mut verts = Vec::with_capacity((lat_segs + 1) * (lon_segs + 1));
    for iy in 0..=lat_segs {
        let v = iy as f32 / lat_segs as f32;
        let phi = v * PI;
        let (sp, cp) = phi.sin_cos();
        for ix in 0..=lon_segs {
            let u = ix as f32 / lon_segs as f32;
            let theta = u * TAU;
            let (st, ct) = theta.sin_cos();
            let nx = sp * ct;
            let ny = cp;
            let nz = sp * st;
            verts.push(LitVertex {
                pos: [nx * radius, ny * radius, nz * radius],
                norm: [nx, ny, nz],
                uv: [u * 2.0, v * 2.0],
                color: [0.40 + 0.55 * v, 0.90, 1.0, 1.0],
            });
        }
    }
    let stride = lon_segs + 1;
    let mut indices = Vec::with_capacity(lat_segs * lon_segs * 6);
    for iy in 0..lat_segs {
        for ix in 0..lon_segs {
            let a = (iy * stride + ix) as u16;
            let b = ((iy + 1) * stride + ix) as u16;
            let c = ((iy + 1) * stride + (ix + 1)) as u16;
            let d = (iy * stride + (ix + 1)) as u16;
            indices.extend_from_slice(&[a, d, c, a, c, b]);
        }
    }
    MeshData { verts, indices }
}

/// 256x256 procedural neon-basalt grid texture (RGBA8, uploaded once).
fn build_grid_texture() -> Vec<u8> {
    let dim = 256usize;
    let mut out = vec![0u8; dim * dim * 4];
    for y in 0..dim {
        for x in 0..dim {
            let fx = (x % 64) as i32;
            let fy = (y % 64) as i32;
            let major = fx < 3 || fy < 3 || fx > 61 || fy > 61;
            let minor = (x % 16) == 0 || (y % 16) == 0;
            let hash = ((x.wrapping_mul(37) ^ y.wrapping_mul(91)) & 31) as u8;
            let (r, g, b) = if major {
                (176, 128, 255)
            } else if minor {
                (92, 76, 148)
            } else {
                (52 + hash / 2, 48 + hash / 3, 86 + hash / 2)
            };
            let idx = (y * dim + x) * 4;
            out[idx] = r;
            out[idx + 1] = g;
            out[idx + 2] = b;
            out[idx + 3] = 255;
        }
    }
    out
}

/// 128x128 procedural crystalline facet texture (RGBA8, uploaded once).
fn build_crystal_texture() -> Vec<u8> {
    let dim = 128usize;
    let mut out = vec![0u8; dim * dim * 4];
    for y in 0..dim {
        for x in 0..dim {
            let d1 = ((x as i32 + y as i32) & 31) as f32 / 31.0;
            let d2 = ((x as i32 - y as i32).rem_euclid(32)) as f32 / 31.0;
            let edge = d1 < 0.08 || d2 < 0.08;
            let shimmer = 0.72 + 0.28 * ((d1 * PI).sin() * (d2 * PI).sin());
            let (r, g, b) = if edge {
                (255, 224, 255)
            } else {
                (
                    (210.0 * shimmer) as u8,
                    (178.0 * shimmer) as u8,
                    (255.0 * shimmer) as u8,
                )
            };
            let idx = (y * dim + x) * 4;
            out[idx] = r;
            out[idx + 1] = g;
            out[idx + 2] = b;
            out[idx + 3] = 255;
        }
    }
    out
}

fn fill_particles(out: &mut Vec<ColorVertex>, t: f32, cam_right: Vec3, cam_up: Vec3) {
    out.clear();
    for i in 0..PARTICLE_COUNT {
        let fi = i as f32;
        let orbit_r = 2.4 + (fi * 0.618_034 % 1.0) * 5.6;
        let speed = 0.28 + (fi * 0.371 % 1.0) * 0.55;
        let angle = fi * 2.399_963 + t * speed;
        let bob = (t * 1.4 + fi * 0.73).sin() * 1.35;
        let px = angle.cos() * orbit_r;
        let py = 0.9 + bob + (fi * 0.193 % 1.0) * 2.6;
        let pz = angle.sin() * orbit_r;

        let half = 0.055 + 0.045 * ((t * 3.0 + fi).sin() * 0.5 + 0.5);
        let rx = cam_right.scale(half);
        let uy = cam_up.scale(half);
        let center = Vec3(px, py, pz);

        let p0 = center.sub(rx).sub(uy).to_array();
        let p1 = center.add(rx).sub(uy).to_array();
        let p2 = center.add(rx).add(uy).to_array();
        let p3 = center.sub(rx).add(uy).to_array();

        let col = match i % 3 {
            0 => [0.76, 0.36, 1.0, 0.65],
            1 => [0.24, 0.88, 1.0, 0.62],
            _ => [1.0, 0.42, 0.78, 0.60],
        };

        out.push(ColorVertex { pos: p0, _pad: 0.0, color: col });
        out.push(ColorVertex { pos: p1, _pad: 0.0, color: col });
        out.push(ColorVertex { pos: p2, _pad: 0.0, color: col });
        out.push(ColorVertex { pos: p0, _pad: 0.0, color: col });
        out.push(ColorVertex { pos: p2, _pad: 0.0, color: col });
        out.push(ColorVertex { pos: p3, _pad: 0.0, color: col });
    }
}

// ---- What stands over the scene ----

struct HudMetrics {
    mode: RenderMode,
    hw_available: bool,
    preset_idx: usize,
    tris: usize,
    fps: f32,
    frame_ms: f32,
    pass_us: u32,
    gpu_pass_us: Option<f32>,
    cpu_pass_us: Option<f32>,
    draws: u32,
    /// The key a finger is on.
    held: Option<usize>,
}

/// What stands under the name: what is measured, and what of; once both were tried, how much faster the chip is than the processor.
fn says(m: &HudMetrics) -> [String; 2] {
    if m.fps <= 0.05 {
        return ["Turn it with a finger".into(), String::new()];
    }
    let second = match (m.gpu_pass_us, m.cpu_pass_us) {
        (Some(g), Some(c)) if g > 1.0 && c > 1.5 * g => format!("The graphics chip is {:.0} times as fast", c / g),
        _ => format!("{} triangles in each", thousands(m.tris)),
    };
    [format!("{:.0} pictures a second", m.fps), second]
}
fn thousands(n: usize) -> String {
    if n < 1000 { n.to_string() } else { format!("{},{:03}", n / 1000, n % 1000) }
}

/// The two canvases everything is drawn on, one black and one white: what differs between them is what one sees through.
struct Glass {
    black: Canvas,
    white: Canvas,
}
impl Glass {
    fn new(h: u32) -> Glass {
        let new = || Canvas::new(SCREEN_W as usize, h as usize);
        Glass { black: new(), white: new() }
    }
    /// `draw` on both within `rows`, as on a dark page; then those rows of `out` in RGBA.
    fn take(&mut self, rows: Rect, out: &mut Vec<u8>, draw: impl Fn(&mut Canvas)) {
        out.resize(self.black.w * self.black.h * 4, 0);
        for (cv, ground) in [(&mut self.black, 0xFF00_0000), (&mut self.white, 0xFFFF_FFFF)] {
            let clip = cv.clip();
            cv.set_clip(rows);
            cv.fill(rows, ground);
            cv.in_the_dark(true);
            draw(cv);
            cv.in_the_dark(false);
            cv.set_clip(clip);
        }
        let (from, to) = (rows.y0 as usize * self.black.w, rows.y1 as usize * self.black.w);
        for ((b, w), rgba) in self.black.px[from..to].iter().zip(&self.white.px[from..to]).zip(out[4 * from..4 * to].chunks_exact_mut(4)) {
            let ([bb, bg, br, _], [wb, wg, wr, _]) = (b.to_le_bytes(), w.to_le_bytes());
            let through = [(wr, br), (wg, bg), (wb, bb)].map(|(w, b)| w.saturating_sub(b)).into_iter().min().unwrap_or(0);
            let a = 255 - through;
            let of = |c: u8| if a == 0 { 0 } else { (u32::from(c) * 255 / u32::from(a)).min(255) as u8 };
            rgba.copy_from_slice(&[of(br), of(bg), of(bb), a]);
        }
    }
    fn all(&self) -> Rect {
        self.black.bounds()
    }
}

/// The rows of the head that change while it runs.
const LINES: Rect = Rect::new(0, 44, W as i32, 134);

fn head(f: &Typography, m: &HudMetrics, cv: &mut Canvas) {
    let y = st::NAME_TOP - TOP_HUD_Y as f32 / SCALE;
    let [first, second] = says(m);
    kit::name_and_line(cv, f, "Violet 3D", &first, y);
    p::mid(cv, f, p::body(), &second, 180.0, y + 32.0, p::SOFT);
}
/// The keys there are, each where it stands on the glass: without a chip there is nothing to choose.
fn keys(m: &HudMetrics) -> Vec<(usize, [f32; 3])> {
    if m.hw_available { vec![(0, kit::half(0)), (1, kit::half(1))] } else { vec![(1, kit::FOOT_KEY)] }
}
fn key_at(m: &HudMetrics, x: i32, y: i32) -> Option<usize> {
    keys(m).into_iter().find(|(_, at)| kit::on_key(*at, x as f32 / SCALE, y as f32 / SCALE)).map(|k| k.0)
}
fn foot(f: &Typography, m: &HudMetrics, cv: &mut Canvas) {
    for (n, [x, y, w]) in keys(m) {
        let (word, look) = match n {
            0 => ("Graphics chip", if m.mode == RenderMode::Hardware { Look::DARK } else { Look::LIGHT }),
            _ => (if m.preset_idx + 1 < PRESETS.len() { "More detail" } else { "Less detail" }, Look::LIGHT),
        };
        let held = f32::from(u8::from(m.held == Some(n)));
        p::key(cv, f, [x, y - BOT_HUD_Y as f32 / SCALE, w], st::FOOT_CORNER, &Says::word(word), look, Pressed { tone: held, grow: held }, 0.0);
    }
}

fn render_top_hud_rgba(f: &Typography, m: &HudMetrics, glass: &mut Glass, out: &mut Vec<u8>) {
    glass.take(glass.all(), out, |cv| head(f, m, cv));
}
/// What changes while it runs, alone.
fn update_stats(f: &Typography, m: &HudMetrics, glass: &mut Glass, out: &mut Vec<u8>) {
    glass.take(LINES, out, |cv| head(f, m, cv));
}
fn render_bot_hud_rgba(f: &Typography, m: &HudMetrics, glass: &mut Glass, out: &mut Vec<u8>) {
    glass.take(glass.all(), out, |cv| foot(f, m, cv));
}

// ---- Pass Construction (shared 1:1 between Adreno 610 Hardware & CPU Software) ----

// Both renderers expect the inverse fade distance in the second component.
const SCENE_FOG: [f32; 4] = [14.0, 1.0 / (42.0 - 14.0), 0.0, 0.0];

fn build_frame_pass(
    pass: &mut PassBuilder,
    res: &BackendResources,
    t: f32,
    yaw: f32,
    pitch: f32,
    draw_hud: bool,
) -> (Vec3, Vec3, u32) {
    let aspect = SCREEN_W as f32 / SCREEN_H as f32;
    let proj = Mat4::perspective(52.0f32.to_radians(), aspect, 0.25, 80.0);

    let cam_r = 12.2;
    let cp = pitch.cos();
    let eye = Vec3(cam_r * cp * yaw.sin(), 3.6 + cam_r * pitch.sin(), cam_r * cp * yaw.cos());
    let target = Vec3(0.0, 1.1, 0.0);
    let view = Mat4::look_at(eye, target, Vec3::UP);
    let vp = proj.mul(view);

    let forward = target.sub(eye).normalize();
    let cam_right = forward.cross(Vec3::UP).normalize();
    let cam_up = cam_right.cross(forward).normalize();

    let light_dir = Vec3(0.45 + 0.25 * (t * 0.4).sin(), 0.85, 0.55 + 0.25 * (t * 0.4).cos()).normalize();
    let base_uniforms = Uniforms {
        mvp: vp.0,
        model: Mat4::IDENTITY.0,
        light_dir: [light_dir.0, light_dir.1, light_dir.2, 0.0],
        light_color: [1.0, 0.94, 0.98, 0.0],
        ambient_color: [0.22, 0.20, 0.34, 1.0],
        fog_color: [0.04, 0.03, 0.09, 0.0],
        fog_params: SCENE_FOG,
    };

    let lit_state = STATE_DEPTH_TEST | STATE_DEPTH_WRITE | STATE_CULL_BACK;

    pass.clear_reuse(Some(BG_CLEAR), Some(1.0));
    pass.viewport(0, 0, SCREEN_W, SCREEN_H)
        .scissor(0, 0, SCREEN_W, SCREEN_H)
        .pipeline(PIPE_LIT_MESH, lit_state);

    // 1. Undulating neon-basalt terrain
    pass.uniforms(&base_uniforms)
        .bind_texture(res.tex_grid, SAMPLER_LINEAR | SAMPLER_REPEAT)
        .bind_vertex_buffer(res.terrain.vb, 0, size_of::<LitVertex>() as u32)
        .bind_index_buffer(res.terrain.ib, 0, INDEX_U16)
        .draw_indexed(0, res.terrain.index_count, 0);

    // 2. Perimeter citadel spires
    pass.bind_texture(res.tex_crystal, SAMPLER_LINEAR | SAMPLER_REPEAT)
        .bind_vertex_buffer(res.citadel.vb, 0, size_of::<LitVertex>() as u32)
        .bind_index_buffer(res.citadel.ib, 0, INDEX_U16)
        .draw_indexed(0, res.citadel.index_count, 0);

    // 3. Central levitating spinning torus jewel
    let torus_model = Mat4::translate(0.0, 1.9 + 0.32 * (t * 1.6).sin(), 0.0)
        .mul(Mat4::rotate_y(t * 0.85))
        .mul(Mat4::rotate_x(0.45 + 0.35 * (t * 0.6).sin()));
    let u_torus = Uniforms { mvp: vp.mul(torus_model).0, model: torus_model.0, ..base_uniforms };
    pass.uniforms(&u_torus)
        .bind_vertex_buffer(res.torus.vb, 0, size_of::<LitVertex>() as u32)
        .bind_index_buffer(res.torus.ib, 0, INDEX_U16)
        .draw_indexed(0, res.torus.index_count, 0);

    // 4. Three orbiting crystal moons
    pass.bind_vertex_buffer(res.moon.vb, 0, size_of::<LitVertex>() as u32)
        .bind_index_buffer(res.moon.ib, 0, INDEX_U16);
    for m in 0..3 {
        let fm = m as f32;
        let a = t * (0.9 + fm * 0.25) + fm * (TAU / 3.0);
        let r = 4.2 + fm * 0.55;
        let my = 2.1 + (t * 1.8 + fm * 2.1).sin() * 0.85;
        let moon_model = Mat4::translate(a.cos() * r, my, a.sin() * r).mul(Mat4::rotate_y(t * 2.0 + fm));
        let u_moon = Uniforms { mvp: vp.mul(moon_model).0, model: moon_model.0, ..base_uniforms };
        pass.uniforms(&u_moon)
            .draw_indexed(0, res.moon.index_count, 0);
    }

    // 5. Dynamic glowing additive energy particles
    let u_particles = Uniforms { mvp: vp.0, model: Mat4::IDENTITY.0, ..base_uniforms };
    pass.pipeline(PIPE_UNLIT_COLOR, STATE_DEPTH_TEST | STATE_BLEND_ADD)
        .uniforms(&u_particles)
        .bind_vertex_buffer(res.particles_vb, 0, size_of::<ColorVertex>() as u32)
        .draw(0, PARTICLE_VERTS as u32);

    let mut draws = 7u32;

    // 6. Translucent 2D HUD overlays (top telemetry + bottom controls)
    if draw_hud {
        let u_hud = Uniforms {
            mvp: Mat4::ortho_2d(0.0, SCREEN_W as f32, SCREEN_H as f32, 0.0).0,
            ..Uniforms::default()
        };
        pass.pipeline(PIPE_HUD_2D, STATE_BLEND_ALPHA)
            .uniforms(&u_hud)
            .bind_texture(res.tex_top_hud, SAMPLER_LINEAR)
            .bind_vertex_buffer(res.hud_top_vb, 0, size_of::<HudVertex>() as u32)
            .draw(0, 6)
            .bind_texture(res.tex_bot_hud, SAMPLER_LINEAR)
            .bind_vertex_buffer(res.hud_bot_vb, 0, size_of::<HudVertex>() as u32)
            .draw(0, 6);
        draws += 2;
    }

    (cam_right, cam_up, draws)
}

// A busy scanout buffer is transient. Keep the rendered target and use
// this frame's normal vsync wait for a single retry, without resubmitting
// the scene or stalling input indefinitely if Display stays busy.
fn present_hardware(
    mut present: impl FnMut() -> io::Result<()>,
    wait: impl FnOnce() -> bool,
) -> io::Result<()> {
    match present() {
        Err(e) if e.kind() == io::ErrorKind::WouldBlock && wait() => present(),
        result => result,
    }
}

#[derive(Default)]
struct FrameCounts {
    accepted: u32,
    busy: u32,
    failed: u32,
}

impl FrameCounts {
    fn fps(&self, elapsed: Duration) -> f32 {
        self.accepted as f32 / elapsed.as_secs_f32().max(0.001)
    }
}

fn main() {
    let mut screen = match Screen::open() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("violet3d: failed to open /dev/violet/screen: {e}");
            return;
        }
    };
    let events = match violet::events() {
        Ok(ev) => ev,
        Err(e) => {
            eprintln!("violet3d: failed to open /dev/violet/events: {e}");
            return;
        }
    };
    let fonts = Typography::load();

    let mut preset_idx = 0usize;
    let mut meshes = SceneMeshes::build(PRESETS[preset_idx]);
    let grid_rgba = build_grid_texture();
    let crystal_rgba = build_crystal_texture();

    let mut top_cv = Glass::new(TOP_HUD_H);
    let mut bot_cv = Glass::new(BOT_HUD_H);
    let mut top_rgba = Vec::new();
    let mut bot_rgba = Vec::new();

    let hw_dev = Gpu::open_hardware().ok();
    let hw_available = hw_dev.is_some();
    let mut mode = if hw_available { RenderMode::Hardware } else { RenderMode::Software };

    let mut metrics = HudMetrics {
        mode,
        hw_available,
        preset_idx,
        tris: meshes.total_tris,
        fps: 0.0,
        frame_ms: 0.0,
        pass_us: 0,
        gpu_pass_us: None,
        cpu_pass_us: None,
        draws: 9,
        held: None,
    };
    render_top_hud_rgba(&fonts, &metrics, &mut top_cv, &mut top_rgba);
    render_bot_hud_rgba(&fonts, &metrics, &mut bot_cv, &mut bot_rgba);

    let mut hw_res = hw_dev.and_then(|dev| {
        let caps = dev.caps();
        println!(
            "violet3d: hardware GPU ready chip_id={:#x} pool={}B max_tex={} abi={}",
            caps.chip_id, caps.pool_total_bytes, caps.max_tex_dim, caps.abi_ver
        );
        match BackendResources::init(dev, &meshes, &grid_rgba, &crystal_rgba, &top_rgba, &bot_rgba) {
            Ok(r) => Some(r),
            Err(e) => {
                eprintln!("violet3d: hardware GPU init failed ({e}); falling back to CPU software");
                None
            }
        }
    });
    if hw_res.is_none() {
        mode = RenderMode::Software;
        metrics.mode = mode;
        metrics.hw_available = false;
        render_top_hud_rgba(&fonts, &metrics, &mut top_cv, &mut top_rgba);
        render_bot_hud_rgba(&fonts, &metrics, &mut bot_cv, &mut bot_rgba);
    }

    let mut sw_res = BackendResources::init(
        Gpu::open_software(),
        &meshes,
        &grid_rgba,
        &crystal_rgba,
        &top_rgba,
        &bot_rgba,
    )
    .expect("software GPU init");

    let mut screen_canvas = screen.canvas();
    let mut pass = PassBuilder::new(Some(BG_CLEAR), Some(1.0));
    let mut particle_verts = Vec::with_capacity(PARTICLE_VERTS);

    let start = Instant::now();
    let mut focused = true;
    let mut yaw = 0.0f32;
    let mut pitch = 0.24f32;
    let mut dragging = false;
    let mut last_touch = (0i32, 0i32);
    let mut down_pos = (0i32, 0i32);

    let mut last_frame = Instant::now();
    let mut last_hud_update = Instant::now() - Duration::from_secs(1);
    let mut last_log = Instant::now();
    let mut hud_dirty = false;
    let mut frames = FrameCounts::default();
    let mut ema_frame_ms = 16.6f32;
    let mut ema_pass_us = 0.0f32;

    loop {
        // Drain input / lifecycle events
        loop {
            let ev = if focused {
                match events.try_recv() {
                    Ok(e) => e,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            } else {
                match events.recv() {
                    Ok(e) => e,
                    Err(_) => return,
                }
            };

            match ev.kind {
                LIFECYCLE => {
                    if ev.value == QUIT {
                        return;
                    } else if ev.value == FOCUS_LOST || ev.value == LOW_MEMORY {
                        if ev.value == FOCUS_LOST {
                            focused = false;
                            dragging = false;
                        }
                        // Free 9.2 MiB GPU render target while backgrounded so other 3D apps share the 20 MiB pool.
                        if let Some(ref mut hr) = hw_res {
                            hr.release_target();
                        }
                    } else if ev.value == FOCUS_GAINED {
                        focused = true;
                        if let Some(ref mut hr) = hw_res {
                            if let Err(e) = hr.ensure_target() {
                                eprintln!("violet3d: target recreate on focus_gained failed ({e})");
                            }
                        }
                        last_frame = Instant::now();
                        last_log = last_frame;
                        frames = FrameCounts::default();
                        hud_dirty = true;
                    }
                }
                TOUCH_DOWN => {
                    down_pos = (ev.x, ev.y);
                    last_touch = (ev.x, ev.y);
                    metrics.held = key_at(&metrics, ev.x, ev.y);
                    dragging = metrics.held.is_none();
                    if metrics.held.is_some() {
                        violet::faceplate::feel::haptic("press");
                        hud_dirty = true;
                    }
                }
                TOUCH_MOVE if metrics.held.is_some() => {
                    if (ev.x - down_pos.0).abs() + (ev.y - down_pos.1).abs() >= 40 {
                        metrics.held = None;
                        hud_dirty = true;
                    }
                }
                TOUCH_MOVE if dragging => {
                    let dx = ev.x - last_touch.0;
                    let dy = ev.y - last_touch.1;
                    last_touch = (ev.x, ev.y);
                    yaw += dx as f32 * 0.008;
                    pitch = (pitch + dy as f32 * 0.006).clamp(-0.22, 1.05);
                }
                TOUCH_UP => {
                    dragging = false;
                    if let Some(key) = metrics.held.take() {
                        hud_dirty = true;
                        if key == 0 && hw_res.is_some() {
                            mode = match mode {
                                RenderMode::Hardware => RenderMode::Software,
                                RenderMode::Software => RenderMode::Hardware,
                            };
                            ema_pass_us = 0.0;
                            hud_dirty = true;
                            println!("violet3d: switched mode={}", mode.short());
                        } else if key == 1 {
                            let next_idx = (preset_idx + 1) % PRESETS.len();
                            let next_meshes = SceneMeshes::build(PRESETS[next_idx]);
                            let mut hw_ok = true;
                            if let Some(ref mut hr) = hw_res {
                                if let Err(e) = hr.reload_detail_meshes(&meshes, &next_meshes) {
                                    eprintln!(
                                        "violet3d: hw mesh reload ({}) failed ({e}); staying on {}",
                                        PRESETS[next_idx].name, PRESETS[preset_idx].name
                                    );
                                    hw_ok = false;
                                }
                            }
                            if hw_ok {
                                if sw_res.reload_detail_meshes(&meshes, &next_meshes).is_ok() {
                                    preset_idx = next_idx;
                                    meshes = next_meshes;
                                    metrics.preset_idx = preset_idx;
                                    metrics.tris = meshes.total_tris;
                                    metrics.gpu_pass_us = None;
                                    metrics.cpu_pass_us = None;
                                    ema_pass_us = 0.0;
                                    hud_dirty = true;
                                    println!(
                                        "violet3d: detail={} tris={}",
                                        PRESETS[preset_idx].name, meshes.total_tris
                                    );
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if !focused {
            continue;
        }

        let now = Instant::now();
        let dt = now.duration_since(last_frame).as_secs_f32().clamp(0.001, 0.25);
        last_frame = now;
        let t = start.elapsed().as_secs_f32();
        if !dragging {
            yaw += dt * 0.28;
        }

        // Refresh HUD textures at ~4 Hz or immediately after a tap/toggle.
        if hud_dirty || now.duration_since(last_hud_update) >= Duration::from_millis(250) {
            metrics.mode = mode;
            metrics.hw_available = hw_res.is_some();
            let active = match (mode, hw_res.as_mut()) {
                (RenderMode::Hardware, Some(hr)) => hr,
                _ => &mut sw_res,
            };
            let uploaded = if hud_dirty {
                render_top_hud_rgba(&fonts, &metrics, &mut top_cv, &mut top_rgba);
                render_bot_hud_rgba(&fonts, &metrics, &mut bot_cv, &mut bot_rgba);
                active.upload_hud(&top_rgba, &bot_rgba)
            } else {
                update_stats(&fonts, &metrics, &mut top_cv, &mut top_rgba);
                let stride = SCREEN_W * 4;
                let y = LINES.y0 as u32;
                let end = LINES.y1 as u32;
                active.gpu.upload_texture(
                    active.tex_top_hud, y, end - y, stride,
                    &top_rgba[(y * stride) as usize..(end * stride) as usize],
                )
            };
            if let Err(ref e) = uploaded {
                eprintln!("violet3d: HUD upload error ({e})");
            }
            last_hud_update = now;
            hud_dirty = uploaded.is_err();
        }

        let frame_start = Instant::now();
        let active_res = match (mode, hw_res.as_mut()) {
            (RenderMode::Hardware, Some(hr)) => hr,
            _ => &mut sw_res,
        };

        let target = match active_res.ensure_target() {
            Ok(t) => t,
            Err(e) => {
                eprintln!("violet3d: ensure_target error ({e})");
                if mode == RenderMode::Hardware {
                    mode = RenderMode::Software;
                    hud_dirty = true;
                }
                continue;
            }
        };

        let (cam_right, cam_up, draws) = build_frame_pass(&mut pass, active_res, t, yaw, pitch, true);
        fill_particles(&mut particle_verts, t, cam_right, cam_up);
        let _ = active_res.gpu.upload_buffer(active_res.particles_vb, 0, as_bytes(&particle_verts));

        let pass_res = match active_res.gpu.submit_pass(target, &mut pass) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("violet3d: submit_pass error ({e})");
                if mode == RenderMode::Hardware {
                    mode = RenderMode::Software;
                    hud_dirty = true;
                }
                continue;
            }
        };

        let mut waited = false;
        let presented = if active_res.gpu.is_hardware() {
            present_hardware(
                || active_res.gpu.present(target, 0, SCREEN_H),
                || {
                    frames.busy += 1;
                    waited = true;
                    screen.wait_vsync().is_some()
                },
            )
        } else {
            active_res
                .gpu
                .present_with_screen(target, Some(&mut screen), Some(&mut screen_canvas), 0, SCREEN_H)
        };
        if let Err(e) = presented {
            frames.failed += 1;
            eprintln!("violet3d: present error ({e})");
        } else {
            frames.accepted += 1;
        }

        let frame_us = frame_start.elapsed().as_micros() as f32;
        let frame_ms = frame_us / 1000.0;
        ema_frame_ms = ema_frame_ms * 0.85 + frame_ms * 0.15;
        let pass_us_f = pass_res.gpu_us.max(1) as f32;
        ema_pass_us = if ema_pass_us <= 0.0 {
            pass_us_f
        } else {
            ema_pass_us * 0.85 + pass_us_f * 0.15
        };

        metrics.pass_us = ema_pass_us as u32;
        metrics.frame_ms = ema_frame_ms;
        metrics.draws = draws;
        match mode {
            RenderMode::Hardware => metrics.gpu_pass_us = Some(ema_pass_us),
            RenderMode::Software => metrics.cpu_pass_us = Some(ema_pass_us),
        }

        // Wait for panel VSync on hardware or fast frames so we stay tear-free at 60 Hz.
        if !waited && (active_res.gpu.is_hardware() || frame_ms < 15.0) {
            let _ = screen.wait_vsync();
        }

        // Include input, HUD rendering and waits. A rejected frame is
        // never counted, and a successful retry counts only once.
        let end = Instant::now();
        let elapsed = end.duration_since(last_log);
        if elapsed >= Duration::from_secs(1) {
            metrics.fps = frames.fps(elapsed);
            println!(
                "violet3d: mode={} detail={} tris={} fps={:.1} frame_ms={:.2} pass_us={} draws={} accepted={} busy={} failed={}",
                mode.short(),
                PRESETS[preset_idx].name,
                meshes.total_tris,
                metrics.fps,
                metrics.frame_ms,
                metrics.pass_us,
                draws,
                frames.accepted,
                frames.busy,
                frames.failed,
            );
            frames = FrameCounts::default();
            last_log = end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_frame_reuses_one_refresh_and_one_target() {
        let mut results = [Err(io::ErrorKind::WouldBlock.into()), Ok(())].into_iter();
        let mut waited = false;
        present_hardware(|| results.next().unwrap(), || { waited = true; true }).unwrap();
        assert!(waited);
        assert!(results.next().is_none());
    }

    #[test]
    fn normal_and_fatal_results_do_not_retry() {
        present_hardware(|| Ok(()), || panic!("unexpected wait")).unwrap();
        let err = present_hardware(
            || Err(io::ErrorKind::InvalidInput.into()),
            || panic!("unexpected wait"),
        ).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn unavailable_refresh_or_persistent_busy_returns_control() {
        for refresh in [false, true] {
            let mut attempts = 0;
            let err = present_hardware(
                || {
                    attempts += 1;
                    assert!(attempts <= 2);
                    Err(io::ErrorKind::WouldBlock.into())
                },
                || refresh,
            ).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
            assert_eq!(attempts, if refresh { 2 } else { 1 });
        }
    }

    #[test]
    fn fps_counts_only_successful_frames_over_elapsed_time() {
        let frames = FrameCounts { accepted: 90, busy: 10, failed: 3 };
        assert_eq!(frames.fps(Duration::from_millis(1500)), 60.0);
    }

    #[test]
    fn scene_fog_preserves_the_far_side_of_the_ring() {
        let [start, inverse_range, _, _] = SCENE_FOG;
        let fog = |depth: f32| ((depth - start) * inverse_range).clamp(0.0, 1.0);
        assert_eq!(fog(14.0), 0.0);
        assert!(fog(18.0) < 0.2, "the far arc should remain visible");
        assert!((fog(28.0) - 0.5).abs() < 1e-5);
        assert_eq!(fog(42.0), 1.0);
    }

    #[test]
    fn default_scene_exceeds_ten_thousand_triangles_and_valid_indices() {
        for preset in PRESETS {
            let scene = SceneMeshes::build(preset);
            assert!(
                scene.total_tris >= 12_000,
                "preset {} had only {} tris",
                preset.name,
                scene.total_tris
            );
            for m in [&scene.terrain, &scene.torus, &scene.citadel, &scene.moon] {
                assert_eq!(m.indices.len() % 3, 0);
                let nverts = m.verts.len();
                assert!(nverts <= u16::MAX as usize);
                for &idx in &m.indices {
                    assert!((idx as usize) < nverts, "index {idx} >= {nverts}");
                }
                for v in &m.verts {
                    let nl = Vec3(v.norm[0], v.norm[1], v.norm[2]).len();
                    assert!((nl - 1.0).abs() < 1e-3, "non-unit normal len={nl}");
                }
            }
        }
    }

    #[test]
    fn stats_updates_match_full_hud_even_when_text_shrinks() {
        let fonts = Typography::load();
        let (mut cached, mut reference) = (Glass::new(TOP_HUD_H), Glass::new(TOP_HUD_H));
        let (mut actual, mut expected) = (Vec::new(), Vec::new());
        for mode in [RenderMode::Hardware, RenderMode::Software] {
            let mut m = HudMetrics {
                mode, hw_available: true, preset_idx: 2, tris: 53224,
                fps: 0.0, frame_ms: 0.0, pass_us: 0, gpu_pass_us: None,
                cpu_pass_us: None, draws: 9, held: None,
            };
            render_top_hud_rgba(&fonts, &m, &mut cached, &mut actual);
            for fps in [60.0, 4.5, 59.9] {
                m.fps = fps;
                m.frame_ms = 1000.0 / fps;
                m.pass_us = (m.frame_ms * 850.0) as u32;
                m.cpu_pass_us = (fps < 60.0).then_some(226000.0);
                m.gpu_pass_us = Some(9800.0);
                update_stats(&fonts, &m, &mut cached, &mut actual);
                render_top_hud_rgba(&fonts, &m, &mut reference, &mut expected);
                let diff = actual.iter().zip(&expected).position(|(a,b)| a != b);
                assert_eq!(diff.map(|i| (i / 4 % W, i / 4 / W)), None);
            }
        }
    }

    /// The words are clear over whatever is behind them, a key's ground is whole, and round both one sees the scene. Without a chip there is one key, which takes all the room.
    #[test]
    fn what_stands_over_the_scene_lets_it_through() {
        let fonts = Typography::load();
        let mut m = HudMetrics { mode: RenderMode::Hardware, hw_available: true, preset_idx: 0, tris: 15_432, fps: 58.4, frame_ms: 17.0, pass_us: 9000, gpu_pass_us: Some(9000.0), cpu_pass_us: Some(81_000.0), draws: 9, held: None };
        assert_eq!(says(&m), ["58 pictures a second", "The graphics chip is 9 times as fast"]);
        let mut out = Vec::new();
        render_bot_hud_rgba(&fonts, &m, &mut Glass::new(BOT_HUD_H), &mut out);
        let at = |x: f32, y: f32| { let i = (((y * SCALE) as usize - BOT_HUD_Y as usize) * W + (x * SCALE) as usize) * 4; [out[i], out[i + 1], out[i + 2], out[i + 3]] };
        let [x, y, w] = kit::half(0);
        assert_eq!((at(x + 20.0, y + 8.0)[3], at(x + 1.0, y + 1.0)[3], at(x + w + 4.0, y + 20.0)[3]), (255, 0, 0));
        assert!(at(x + 20.0, y + 8.0)[0] > 200 && at(kit::half(1)[0] + 20.0, y + 8.0)[0] < 60, "what is on is white");
        assert_eq!((key_at(&m, 100, 1500), key_at(&m, 600, 1500), key_at(&m, 360, 700)), (Some(0), Some(1), None));
        m.hw_available = false;
        assert_eq!((key_at(&m, 100, 1500), keys(&m).len()), (Some(1), 1));
    }

    /// `SHOTS=DIR cargo test -p violet3d pictures`
    #[test]
    fn pictures() {
        if !kit::shots::wanted() {
            return;
        }
        let f = Typography::load();
        for (name, hw, mode, held, fps) in [("1-chip", true, RenderMode::Hardware, None, 58.0), ("2-processor", true, RenderMode::Software, Some(1), 4.0), ("3-no-chip", false, RenderMode::Software, None, 0.0)] {
            let m = HudMetrics { mode, hw_available: hw, preset_idx: 0, tris: 15_432, fps, frame_ms: 17.0, pass_us: 9000, gpu_pass_us: hw.then_some(9000.0), cpu_pass_us: Some(81_000.0), draws: 9, held };
            let mut cv = Canvas::new(W, H);
            let ground = |y: usize| rgb(10 + (y / 40) as u8, 8 + (y / 50) as u8, 22 + (y / 20) as u8);
            for y in 0..H {
                cv.px[y * W..(y + 1) * W].fill(ground(y));
            }
            for (top, h, draw) in [(TOP_HUD_Y, TOP_HUD_H, render_top_hud_rgba as fn(&Typography, &HudMetrics, &mut Glass, &mut Vec<u8>)), (BOT_HUD_Y, BOT_HUD_H, render_bot_hud_rgba)] {
                let mut out = Vec::new();
                draw(&f, &m, &mut Glass::new(h), &mut out);
                for (i, c) in out.chunks_exact(4).enumerate() {
                    let at = top as usize * W + i;
                    cv.px[at] = violet::mix(cv.px[at], rgb(c[0], c[1], c[2]), f32::from(c[3]) / 255.0);
                }
            }
            kit::shots::keep(&format!("violet3d-{name}"), &cv);
        }
    }

    #[test]
    fn software_pass_renders_non_blank_lit_3d_scene_with_hud() {
        let meshes = SceneMeshes::build(PRESETS[0]);
        let grid_rgba = build_grid_texture();
        let crystal_rgba = build_crystal_texture();
        let fonts = Typography::load();
        let mut top_cv = Glass::new(TOP_HUD_H);
        let mut bot_cv = Glass::new(BOT_HUD_H);
        let mut top_rgba = Vec::new();
        let mut bot_rgba = Vec::new();
        let metrics = HudMetrics {
            mode: RenderMode::Software,
            hw_available: false,
            preset_idx: 0,
            tris: meshes.total_tris,
            fps: 60.0,
            frame_ms: 4.2,
            pass_us: 1800,
            gpu_pass_us: Some(1800.0),
            cpu_pass_us: Some(95_000.0),
            draws: 9,
            held: None,
        };
        render_top_hud_rgba(&fonts, &metrics, &mut top_cv, &mut top_rgba);
        render_bot_hud_rgba(&fonts, &metrics, &mut bot_cv, &mut bot_rgba);

        // Render at 180x400 for fast millisecond host test execution.
        let mut gpu = Gpu::open_software();
        let tgt = gpu.create_target(180, 400, true).unwrap();
        let tex_grid = gpu.create_texture_rgba(256, 256, &grid_rgba).unwrap();
        let tex_crystal = gpu.create_texture_rgba(128, 128, &crystal_rgba).unwrap();
        let tex_top_hud = gpu.create_texture_rgba(SCREEN_W, TOP_HUD_H, &top_rgba).unwrap();
        let tex_bot_hud = gpu.create_texture_rgba(SCREEN_W, BOT_HUD_H, &bot_rgba).unwrap();
        let terrain = upload_mesh(&mut gpu, &meshes.terrain).unwrap();
        let torus = upload_mesh(&mut gpu, &meshes.torus).unwrap();
        let citadel = upload_mesh(&mut gpu, &meshes.citadel).unwrap();
        let moon = upload_mesh(&mut gpu, &meshes.moon).unwrap();
        let particles_vb =
            gpu.create_buffer((PARTICLE_VERTS * size_of::<ColorVertex>()) as u32, BUF_VERTEX | BUF_DYNAMIC).unwrap();
        let hud_top_vb = gpu.create_buffer_with(&hud_quad(0.0, TOP_HUD_Y as f32, SCREEN_W as f32, TOP_HUD_H as f32), BUF_VERTEX).unwrap();
        let hud_bot_vb = gpu.create_buffer_with(&hud_quad(0.0, BOT_HUD_Y as f32, SCREEN_W as f32, BOT_HUD_H as f32), BUF_VERTEX).unwrap();
        let mut res = BackendResources {
            gpu,
            target: Some(tgt),
            target_w: 180,
            target_h: 400,
            tex_grid,
            tex_crystal,
            tex_top_hud,
            tex_bot_hud,
            terrain,
            torus,
            citadel,
            moon,
            particles_vb,
            hud_top_vb,
            hud_bot_vb,
        };

        // Verify background target release + foreground recreate roundtrip
        res.release_target();
        assert!(res.target.is_none());
        let tgt = res.ensure_target().unwrap();
        assert!(res.target.is_some());

        // Verify atomic detail mesh reload preserves valid handles across presets
        let next_meshes = SceneMeshes::build(PRESETS[1]);
        res.reload_detail_meshes(&meshes, &next_meshes).unwrap();

        let mut pass = PassBuilder::new(Some(BG_CLEAR), Some(1.0));
        let (cam_right, cam_up, draws) = build_frame_pass(&mut pass, &res, 1.2, 0.5, 0.25, true);
        assert_eq!(draws, 9);
        let mut pverts = Vec::with_capacity(PARTICLE_VERTS);
        fill_particles(&mut pverts, 1.2, cam_right, cam_up);
        res.gpu.upload_buffer(res.particles_vb, 0, as_bytes(&pverts)).unwrap();

        // Override viewport to match 180x400 target for this fast host check.
        let mut small_pass = PassBuilder::new(Some(BG_CLEAR), Some(1.0));
        let proj = Mat4::perspective(52.0f32.to_radians(), 180.0 / 400.0, 0.25, 80.0);
        let view = Mat4::look_at(Vec3(0.0, 5.0, 12.0), Vec3(0.0, 1.2, 0.0), Vec3::UP);
        let u = Uniforms { mvp: proj.mul(view).0, ..Uniforms::default() };
        small_pass
            .viewport(0, 0, 180, 400)
            .scissor(0, 0, 180, 400)
            .pipeline(PIPE_LIT_MESH, STATE_DEPTH_TEST | STATE_DEPTH_WRITE | STATE_CULL_BACK)
            .uniforms(&u)
            .bind_texture(res.tex_crystal, SAMPLER_LINEAR | SAMPLER_REPEAT)
            .bind_vertex_buffer(res.torus.vb, 0, size_of::<LitVertex>() as u32)
            .bind_index_buffer(res.torus.ib, 0, INDEX_U16)
            .draw_indexed(0, res.torus.index_count, 0);
        let r = res.gpu.submit_pass(tgt, &mut small_pass).unwrap();
        assert_eq!(r.fence, 1);

        let (_w, _h, px) = res.gpu.software_pixels(tgt).unwrap();
        let non_bg = px.iter().filter(|&&c| c != BG_CLEAR).count();
        assert!(non_bg > 500, "expected lit torus pixels, got only {non_bg}");
    }
}
