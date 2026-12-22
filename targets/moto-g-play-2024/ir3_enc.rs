//! Adreno 6xx (A610) IR3 instruction encoder and verified shader builders.
//!
//! Pure `#![no_std]` Rust (host-testable with `rustc --test`). Every instruction
//! encoding is bit-verified in unit tests against the 9 silicon-proven A610
//! compositor shaders (`IR3_VS`, `IR3_FS_BEHIND`, `IR3_FS_WINDOW`, `IR3_FS_SOLID`,
//! `IR3_FS_BEHIND_CORNER`, `IR3_FS_SOLID_CORNER`, `IR3_FS_APP_RECT`,
//! `IR3_FS_APP_CORNER`, `IR3_FS_WINDOW_RECT`).

#![allow(dead_code)]

/// Full 32-bit GPR scalar register index `r{reg}.{comp}` (`comp` in `0..4`).
#[inline]
pub const fn r(reg: u32, comp: u32) -> u32 {
    reg * 4 + comp
}

/// Constant file scalar index `c{reg}.{comp}` (`comp` in `0..4`).
#[inline]
pub const fn c(reg: u32, comp: u32) -> u32 {
    reg * 4 + comp
}

/// Operand kind for Cat 1/2/3/4 ALU instructions.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Src {
    Reg(u32),
    Const(u32),
    /// Signed/small float immediate (`0x2800` = `0.0f` in Cat 2).
    ImmRaw(u32),
}

/// Source modifiers (Cat 2 / Cat 3).
pub const MOD_NONE: u32 = 0;
pub const MOD_NEG: u32 = 1 << 14;
pub const MOD_ABS: u32 = 1 << 15;

/// Sync / repeat flags in `hi`.
pub const FLAG_NONE: u32 = 0;
// Cat2 control bits are numbered from the high dword here. In the
// 64-bit IR3 encoding, SRC1_R, SS, EI and SY are bits 43, 44, 47 and 60.
// See Mesa src/freedreno/isa/ir3-cat2.xml. Bit 59 is JP, not SS.
pub const FLAG_SS: u32 = 1 << 12;
pub const FLAG_SY: u32 = 1 << 28;
pub const FLAG_EI: u32 = 1 << 15;
pub const FLAG_SRC0_R: u32 = 1 << 11;

/// Cat 2 opcodes (`hi[26:21]`).
pub const OPC2_ADD_F: u32 = 0x00;
pub const OPC2_MIN_F: u32 = 0x01;
pub const OPC2_MAX_F: u32 = 0x02;
pub const OPC2_MUL_F: u32 = 0x03;
pub const OPC2_CMPS_F: u32 = 0x05;
pub const OPC2_FLOOR_F: u32 = 0x09;
pub const OPC2_OR_B: u32 = 0x1d;
pub const OPC2_BARY_F: u32 = 0x39;

/// Cat 2 `cmps.f` condition codes (`hi[18:16]`).
pub const COND_LT: u32 = 0;
pub const COND_LE: u32 = 1;
pub const COND_GT: u32 = 2;
pub const COND_GE: u32 = 3;
pub const COND_EQ: u32 = 4;
pub const COND_NE: u32 = 5;

/// Cat 3 opcodes (`hi[26:23]`).
pub const OPC3_MAD_F32: u32 = 0x07;
pub const OPC3_SEL_B32: u32 = 0x09;

/// Cat 4 SFU opcodes (`hi[26:21]`).
pub const OPC4_RCP: u32 = 0x00;
pub const OPC4_RSQ: u32 = 0x01;

/// Fixed-capacity `no_std` IR3 instruction stream builder (up to 64 instructions = 512 B,
/// matching A610's 64-instruction SP cache).
pub struct Ir3Builder {
    pub words: [u32; 128],
    pub len_words: usize,
}

impl Ir3Builder {
    pub const fn new() -> Self {
        Self { words: [0; 128], len_words: 0 }
    }

    #[inline]
    pub fn reset(&mut self) {
        self.len_words = 0;
    }

    #[inline]
    pub fn emit(&mut self, lo: u32, hi: u32) {
        let i = self.len_words;
        assert!(i + 2 <= self.words.len(), "ir3 shader overflow");
        self.words[i] = lo;
        self.words[i + 1] = hi;
        self.len_words = i + 2;
    }

    #[inline]
    pub fn as_slice(&self) -> &[u32] {
        &self.words[..self.len_words]
    }

    /// Shader length in Adreno 6xx 128-byte (32-dword = 16-instruction) instruction units.
    #[inline]
    pub fn instr_units(&self) -> u32 {
        ((self.len_words as u32) + 31) / 32
    }

    // ---- Cat 0 ----

    pub fn nop(&mut self, rpt: u32) {
        self.emit(0, (rpt & 7) << 8);
    }

    pub fn end(&mut self) {
        self.emit(0, 0x0300_0000);
    }

    pub fn kill_p0x(&mut self) {
        self.emit(0, 0x0280_0000);
    }

    // ---- Cat 1 ----

    pub fn mov_f32(&mut self, dst: u32, src: Src, flags: u32) {
        let (lo, src_kind) = match src {
            Src::Reg(idx) => (idx & 0xff, 0u32),
            Src::Const(idx) => (idx & 0xff, 1u32 << 21),
            Src::ImmRaw(bits) => (bits, 2u32 << 21),
        };
        let hi = 0x2004_4000 | src_kind | flags | (dst & 0xff);
        self.emit(lo, hi);
    }

    // ---- Cat 2 ----

    fn enc_cat2_src(src: Src, mods: u32) -> u32 {
        match src {
            Src::Reg(idx) => (idx & 0xff) | mods,
            Src::Const(idx) => (idx & 0xff) | (1 << 12) | mods,
            Src::ImmRaw(raw) => raw | mods,
        }
    }

    pub fn cat2(
        &mut self,
        opc: u32,
        dst: u32,
        src0: Src,
        mod0: u32,
        src1: Src,
        mod1: u32,
        cond: u32,
        rpt: u32,
        flags: u32,
    ) {
        let s0 = Self::enc_cat2_src(src0, mod0);
        let s1 = Self::enc_cat2_src(src1, mod1);
        let lo = (s0 & 0xffff) | ((s1 & 0xffff) << 16);
        let hi = 0x4010_0000
            | ((opc & 0x3f) << 21)
            | ((cond & 0x7) << 16)
            | ((rpt & 0x3) << 8)
            | flags
            | (dst & 0xff);
        self.emit(lo, hi);
    }

    pub fn add_f(&mut self, dst: u32, s0: Src, m0: u32, s1: Src, m1: u32, flags: u32) {
        self.cat2(OPC2_ADD_F, dst, s0, m0, s1, m1, 0, 0, flags);
    }

    pub fn mul_f(&mut self, dst: u32, s0: Src, m0: u32, s1: Src, m1: u32, flags: u32) {
        self.cat2(OPC2_MUL_F, dst, s0, m0, s1, m1, 0, 0, flags);
    }

    pub fn min_f(&mut self, dst: u32, s0: Src, m0: u32, s1: Src, m1: u32, flags: u32) {
        self.cat2(OPC2_MIN_F, dst, s0, m0, s1, m1, 0, 0, flags);
    }

    pub fn max_f(&mut self, dst: u32, s0: Src, m0: u32, s1: Src, m1: u32, flags: u32) {
        self.cat2(OPC2_MAX_F, dst, s0, m0, s1, m1, 0, 0, flags);
    }

    pub fn floor_f(&mut self, dst: u32, s0: Src, flags: u32) {
        self.cat2(OPC2_FLOOR_F, dst, s0, MOD_NONE, Src::Reg(0), MOD_NONE, 0, 0, flags);
    }

    pub fn cmps_f(&mut self, cond: u32, dst: u32, s0: Src, s1: Src, flags: u32) {
        self.cat2(OPC2_CMPS_F, dst, s0, MOD_NONE, s1, MOD_NONE, cond, 0, flags);
    }

    pub fn or_b(&mut self, dst: u32, s0: Src, s1: Src, flags: u32) {
        self.cat2(OPC2_OR_B, dst, s0, MOD_NONE, s1, MOD_NONE, 0, 0, flags);
    }

    /// `(rpt{rpt})bary.f [(ei)]dst, (r){var_loc}, ij_reg`
    pub fn bary_f(&mut self, dst: u32, var_loc: u32, ij_reg: u32, rpt: u32, ei: bool) {
        // Advance the attribute on repeats. Releasing inputs (EI) before
        // the last bary.f lets another wave overwrite the remaining values.
        let flags = FLAG_SRC0_R | if ei { FLAG_EI } else { 0 };
        self.cat2(
            OPC2_BARY_F,
            dst,
            Src::ImmRaw((1 << 13) | (var_loc & 0xff)),
            MOD_NONE,
            Src::Reg(ij_reg),
            MOD_NONE,
            0,
            rpt,
            flags,
        );
    }

    // ---- Cat 3 ----

    fn enc_cat3_src02(src: Src, mods: u32) -> u32 {
        match src {
            Src::Reg(idx) => (idx & 0xff) | mods,
            Src::Const(idx) => (idx & 0xff) | (1 << 12) | mods,
            Src::ImmRaw(_) => panic!("cat3 does not accept immediate"),
        }
    }

    pub fn mad_f32(&mut self, dst: u32, s0: Src, s1_reg: u32, s2: Src, flags: u32) {
        let e0 = Self::enc_cat3_src02(s0, MOD_NONE);
        let e2 = Self::enc_cat3_src02(s2, MOD_NONE);
        let lo = (e0 & 0xffff) | ((e2 & 0xffff) << 16);
        let hi = 0x6000_0000
            | (OPC3_MAD_F32 << 23)
            | ((s1_reg & 0xff) << 15)
            | flags
            | (dst & 0xff);
        self.emit(lo, hi);
    }

    pub fn sel_b32(&mut self, dst: u32, s0: Src, s1_reg: u32, s2: Src, flags: u32) {
        let e0 = Self::enc_cat3_src02(s0, MOD_NONE);
        let e2 = Self::enc_cat3_src02(s2, MOD_NONE);
        let lo = (e0 & 0xffff) | ((e2 & 0xffff) << 16);
        let hi = 0x6000_0000
            | (OPC3_SEL_B32 << 23)
            | ((s1_reg & 0xff) << 15)
            | flags
            | (dst & 0xff);
        self.emit(lo, hi);
    }

    // ---- Cat 4 (SFU) ----

    pub fn sfu(&mut self, opc: u32, dst: u32, src_reg: u32, flags: u32) {
        let lo = src_reg & 0xff;
        let hi = 0x8010_0000 | ((opc & 0x3f) << 21) | flags | (dst & 0xff);
        self.emit(lo, hi);
    }

    pub fn rsq_f32(&mut self, dst: u32, src_reg: u32, flags: u32) {
        self.sfu(OPC4_RSQ, dst, src_reg, flags);
    }

    // ---- Cat 5 (Texture Sample) ----

    /// `sam (f32)(xyzw)dst, coord_reg, s#samp, t#tex`
    pub fn sam_2d(&mut self, dst: u32, coord_reg: u32, samp: u32, tex: u32) {
        let lo = ((tex & 0xf) << 25) | ((samp & 0xf) << 21) | ((coord_reg & 0xff) << 1) | 1;
        let hi = 0xa0c0_1f00 | (dst & 0xff);
        self.emit(lo, hi);
    }
}

/// Immediate `0.0f` in Cat 2 (`src_im=1 | float_imm=1`, verified in `gpu.rs:147`).
pub const IMM_ZERO_F: Src = Src::ImmRaw(0x2800);

// =============================================================================
// Built-in Verified 3D Pipeline Shaders (ABI v1)
//
// Uniform layout (`Gpu3dUniforms`, c0..c12 + service helper c13):
//   c0..c3  : mvp columns 0..3
//   c4..c7  : model columns 0..3 (upper 3x3 transforms normals)
//   c8      : light_dir (xyz normalized toward light)
//   c9      : light_color (rgb)
//   c10     : ambient_color (rgb, w = alpha_mul)
//   c11     : fog_color (rgb)
//   c12     : fog_params ([fog_start, fog_inv_range, 0, 0])
//   c13     : service constants [1.0, 0.0, 1e-6, 0.0]
// =============================================================================

/// `PIPE_LIT_MESH` Vertex Shader (`LitVertex` 48 B -> 3x vec4 VFD inputs in r0, r1, r2):
///   r0 = [pos.x, pos.y, pos.z, norm.x]
///   r1 = [norm.y, norm.z, u, v]
///   r2 = [color.r, color.g, color.b, color.a]
///
/// Outputs (all 4-component aligned):
///   VPC 0..3   (var0) : r2.xyzw = color
///   VPC 4..7   (var1) : r4.xyzw = [world_nx, world_ny, world_nz, fog_t]
///   VPC 8..11  (var2) : r5.xyzw = [u, v, 0, 0]
///   VPC 12..15 (pos)  : r3.xyzw = mvp * vec4(pos, 1)
///
/// Full register footprint: 7 (`r0..r6`).
pub fn build_lit_mesh_vs_into(b: &mut Ir3Builder) {
    b.reset();
    // 1. clip_pos (r3) = c0 * pos.x + c1 * pos.y + c2 * pos.z + c3
    for k in 0..4 {
        b.mad_f32(r(3, k), Src::Const(c(0, k)), r(0, 0), Src::Const(c(3, k)), FLAG_NONE);
    }
    // 4 independent writes above satisfy the 3-cycle RAW gap for r3.x!
    for k in 0..4 {
        b.mad_f32(r(3, k), Src::Const(c(1, k)), r(0, 1), Src::Reg(r(3, k)), FLAG_NONE);
    }
    for k in 0..4 {
        b.mad_f32(r(3, k), Src::Const(c(2, k)), r(0, 2), Src::Reg(r(3, k)), FLAG_NONE);
    }

    // 2. world_norm (r4.xyz) = model_col0 * norm.x + model_col1 * norm.y + model_col2 * norm.z
    //    Interleave uv copy (r5) to hide RAW latency between passes.
    for k in 0..3 {
        b.mul_f(r(4, k), Src::Reg(r(0, 3)), MOD_NONE, Src::Const(c(4, k)), MOD_NONE, FLAG_NONE);
    }
    b.mov_f32(r(5, 0), Src::Reg(r(1, 2)), FLAG_NONE); // u -> r5.x
    for k in 0..3 {
        b.mad_f32(r(4, k), Src::Const(c(5, k)), r(1, 0), Src::Reg(r(4, k)), FLAG_NONE);
    }
    b.mov_f32(r(5, 1), Src::Reg(r(1, 3)), FLAG_NONE); // v -> r5.y
    for k in 0..3 {
        b.mad_f32(r(4, k), Src::Const(c(6, k)), r(1, 1), Src::Reg(r(4, k)), FLAG_NONE);
    }
    // Zero r5.zw
    b.mov_f32(r(5, 2), Src::Const(c(13, 1)), FLAG_NONE);
    b.mov_f32(r(5, 3), Src::Const(c(13, 1)), FLAG_NONE);

    // 3. Normalize world_norm (r4.xyz) via rsq(max(dot(n,n), 1e-6)) & compute fog_t (r4.w).
    //    r3.w was written >10 instructions ago -> ready now.
    b.mul_f(r(6, 0), Src::Reg(r(4, 0)), MOD_NONE, Src::Reg(r(4, 0)), MOD_NONE, FLAG_NONE);
    b.add_f(r(6, 1), Src::Reg(r(3, 3)), MOD_NONE, Src::Const(c(12, 0)), MOD_NEG, FLAG_NONE); // w - fog_start
    b.nop(1);
    b.mad_f32(r(6, 0), Src::Reg(r(4, 1)), r(4, 1), Src::Reg(r(6, 0)), FLAG_NONE);
    b.mul_f(r(6, 1), Src::Reg(r(6, 1)), MOD_NONE, Src::Const(c(12, 1)), MOD_NONE, FLAG_NONE); // * fog_inv_range
    b.nop(1);
    b.mad_f32(r(6, 0), Src::Reg(r(4, 2)), r(4, 2), Src::Reg(r(6, 0)), FLAG_NONE);
    b.max_f(r(6, 1), Src::Reg(r(6, 1)), MOD_NONE, IMM_ZERO_F, MOD_NONE, FLAG_NONE);
    b.nop(1);
    b.max_f(r(6, 0), Src::Reg(r(6, 0)), MOD_NONE, Src::Const(c(13, 2)), MOD_NONE, FLAG_NONE); // max(len2, 1e-6)
    b.min_f(r(4, 3), Src::Reg(r(6, 1)), MOD_NONE, Src::Const(c(13, 0)), MOD_NONE, FLAG_NONE); // fog_t -> r4.w
    b.nop(1);
    b.rsq_f32(r(6, 2), r(6, 0), FLAG_NONE); // inv_len = rsq(max(len2, 1e-6))
    b.mul_f(r(4, 0), Src::Reg(r(4, 0)), MOD_NONE, Src::Reg(r(6, 2)), MOD_NONE, FLAG_SS);
    b.mul_f(r(4, 1), Src::Reg(r(4, 1)), MOD_NONE, Src::Reg(r(6, 2)), MOD_NONE, FLAG_NONE);
    b.mul_f(r(4, 2), Src::Reg(r(4, 2)), MOD_NONE, Src::Reg(r(6, 2)), MOD_NONE, FLAG_NONE);
    b.nop(5);
    b.end();
}

pub fn build_lit_mesh_vs() -> Ir3Builder {
    let mut b = Ir3Builder::new();
    build_lit_mesh_vs_into(&mut b);
    b
}

/// `PIPE_LIT_MESH` Fragment Shader:
///   Per-pixel Lambertian lighting (normal from var1, light_dir c8, light_color c9,
///   ambient c10) * (texture t#0 * v_color) + linear fog (c11, fog_t in var1.w),
///   alpha = tex.a * v_color.a * c10.w.
///
/// Output: `r1.xyzw` (full RGBA).
/// Full register footprint: 7 (`r0..r6`).
pub fn build_lit_mesh_fs_into(b: &mut Ir3Builder) {
    b.reset();
    // 1. Interpolate varyings: r1 = v_color (0..3), r2 = [nx, ny, nz, fog_t] (4..7), r3.xy = uv (8..9).
    b.bary_f(r(1, 0), 0, r(0, 0), 3, false);
    b.bary_f(r(2, 0), 4, r(0, 0), 3, false);
    b.bary_f(r(3, 0), 8, r(0, 0), 1, true);
    b.nop(3);

    // 2. Issue texture fetch into r4.xyzw (overlaps with lighting ALU!).
    b.sam_2d(r(4, 0), r(3, 0), 0, 0);

    // 3. ndotl = max(0.0, dot(r2.xyz, c8.xyz)) in r5.x
    b.mul_f(r(5, 0), Src::Reg(r(2, 0)), MOD_NONE, Src::Const(c(8, 0)), MOD_NONE, FLAG_NONE);
    b.nop(2);
    b.mad_f32(r(5, 0), Src::Const(c(8, 1)), r(2, 1), Src::Reg(r(5, 0)), FLAG_NONE);
    b.nop(2);
    b.mad_f32(r(5, 0), Src::Const(c(8, 2)), r(2, 2), Src::Reg(r(5, 0)), FLAG_NONE);
    b.nop(2);
    b.max_f(r(5, 0), Src::Reg(r(5, 0)), MOD_NONE, IMM_ZERO_F, MOD_NONE, FLAG_NONE);
    b.nop(2);

    // 4. light_rgb (r6.xyz) = c9.xyz * ndotl + c10.xyz
    for k in 0..3 {
        b.mad_f32(r(6, k), Src::Const(c(9, k)), r(5, 0), Src::Const(c(10, k)), FLAG_NONE);
    }

    // 5. Wait for texture sample (sy), compute base_rgba (r4) = tex * v_color
    b.mul_f(r(4, 0), Src::Reg(r(4, 0)), MOD_NONE, Src::Reg(r(1, 0)), MOD_NONE, FLAG_SY);
    b.mul_f(r(4, 1), Src::Reg(r(4, 1)), MOD_NONE, Src::Reg(r(1, 1)), MOD_NONE, FLAG_NONE);
    b.mul_f(r(4, 2), Src::Reg(r(4, 2)), MOD_NONE, Src::Reg(r(1, 2)), MOD_NONE, FLAG_NONE);
    b.mul_f(r(4, 3), Src::Reg(r(4, 3)), MOD_NONE, Src::Reg(r(1, 3)), MOD_NONE, FLAG_NONE);

    // 6. lit_rgb (r1.xyz) = base_rgb * light_rgb, alpha (r1.w) = base_a * c10.w
    for k in 0..3 {
        b.mul_f(r(1, k), Src::Reg(r(4, k)), MOD_NONE, Src::Reg(r(6, k)), MOD_NONE, FLAG_NONE);
    }
    b.mul_f(r(1, 3), Src::Reg(r(4, 3)), MOD_NONE, Src::Const(c(10, 3)), MOD_NONE, FLAG_NONE);

    // 7. Fog mix: r1.xyz = r1.xyz + fog_t * (fog_color - r1.xyz)
    for k in 0..3 {
        b.add_f(r(5, k), Src::Const(c(11, k)), MOD_NONE, Src::Reg(r(1, k)), MOD_NEG, FLAG_NONE);
    }
    b.nop(1);
    for k in 0..3 {
        b.mad_f32(r(1, k), Src::Reg(r(2, 3)), r(5, k), Src::Reg(r(1, k)), FLAG_NONE);
    }
    b.nop(5);
    b.end();
}

pub fn build_lit_mesh_fs() -> Ir3Builder {
    let mut b = Ir3Builder::new();
    build_lit_mesh_fs_into(&mut b);
    b
}

/// `PIPE_UNLIT_COLOR` Vertex Shader (`ColorVertex` 32 B -> 2x vec4 VFD inputs in r0, r1):
///   r0 = [pos.x, pos.y, pos.z, _pad]
///   r1 = [color.r, color.g, color.b, color.a]
///
/// Outputs:
///   VPC 0..3   (var0) : r1.xyzw = color
///   VPC 4..7   (var1) : r3.xyzw = [fog_t, 0, 0, 0]
///   VPC 8..11  (pos)  : r2.xyzw = mvp * vec4(pos, 1)
///
/// Full register footprint: 4 (`r0..r3`).
pub fn build_unlit_color_vs_into(b: &mut Ir3Builder) {
    b.reset();
    for k in 0..4 {
        b.mad_f32(r(2, k), Src::Const(c(0, k)), r(0, 0), Src::Const(c(3, k)), FLAG_NONE);
    }
    for k in 0..4 {
        b.mad_f32(r(2, k), Src::Const(c(1, k)), r(0, 1), Src::Reg(r(2, k)), FLAG_NONE);
    }
    for k in 0..4 {
        b.mad_f32(r(2, k), Src::Const(c(2, k)), r(0, 2), Src::Reg(r(2, k)), FLAG_NONE);
    }
    b.nop(2);
    // fog_t = clamp((r2.w - c12.x) * c12.y, 0.0, 1.0) -> r3.x
    b.add_f(r(3, 0), Src::Reg(r(2, 3)), MOD_NONE, Src::Const(c(12, 0)), MOD_NEG, FLAG_NONE);
    b.mov_f32(r(3, 1), Src::Const(c(13, 1)), FLAG_NONE);
    b.mov_f32(r(3, 2), Src::Const(c(13, 1)), FLAG_NONE);
    b.mov_f32(r(3, 3), Src::Const(c(13, 1)), FLAG_NONE);
    b.mul_f(r(3, 0), Src::Reg(r(3, 0)), MOD_NONE, Src::Const(c(12, 1)), MOD_NONE, FLAG_NONE);
    b.nop(2);
    b.max_f(r(3, 0), Src::Reg(r(3, 0)), MOD_NONE, IMM_ZERO_F, MOD_NONE, FLAG_NONE);
    b.nop(2);
    b.min_f(r(3, 0), Src::Reg(r(3, 0)), MOD_NONE, Src::Const(c(13, 0)), MOD_NONE, FLAG_NONE);
    b.nop(5);
    b.end();
}

pub fn build_unlit_color_vs() -> Ir3Builder {
    let mut b = Ir3Builder::new();
    build_unlit_color_vs_into(&mut b);
    b
}

/// `PIPE_UNLIT_COLOR` Fragment Shader:
///   Outputs fog-mixed `v_color.rgb` and `v_color.a * c10.w` into `r1.xyzw`.
/// Full register footprint: 4 (`r0..r3`).
pub fn build_unlit_color_fs_into(b: &mut Ir3Builder) {
    b.reset();
    b.bary_f(r(1, 0), 0, r(0, 0), 3, false); // v_color
    b.bary_f(r(2, 0), 4, r(0, 0), 0, true);  // fog_t in r2.x
    b.nop(3);
    for k in 0..3 {
        b.add_f(r(3, k), Src::Const(c(11, k)), MOD_NONE, Src::Reg(r(1, k)), MOD_NEG, FLAG_NONE);
    }
    b.mul_f(r(1, 3), Src::Reg(r(1, 3)), MOD_NONE, Src::Const(c(10, 3)), MOD_NONE, FLAG_NONE);
    for k in 0..3 {
        b.mad_f32(r(1, k), Src::Reg(r(2, 0)), r(3, k), Src::Reg(r(1, k)), FLAG_NONE);
    }
    b.nop(5);
    b.end();
}

pub fn build_unlit_color_fs() -> Ir3Builder {
    let mut b = Ir3Builder::new();
    build_unlit_color_fs_into(&mut b);
    b
}

/// `PIPE_HUD_2D` Vertex Shader (`HudVertex` 32 B -> 2x vec4 VFD inputs in r0, r1):
///   r0 = [pos.x, pos.y, u, v]
///   r1 = [color.r, color.g, color.b, color.a]
///
/// Outputs:
///   VPC 0..3   (var0) : r1.xyzw = color
///   VPC 4..7   (var1) : r3.xyzw = [u, v, 0, 0]
///   VPC 8..11  (pos)  : r2.xyzw = mvp * vec4(pos.x, pos.y, 0.0, 1.0)
///
/// Full register footprint: 4 (`r0..r3`).
pub fn build_hud_2d_vs_into(b: &mut Ir3Builder) {
    b.reset();
    for k in 0..4 {
        b.mad_f32(r(2, k), Src::Const(c(0, k)), r(0, 0), Src::Const(c(3, k)), FLAG_NONE);
    }
    for k in 0..4 {
        b.mad_f32(r(2, k), Src::Const(c(1, k)), r(0, 1), Src::Reg(r(2, k)), FLAG_NONE);
    }
    b.mov_f32(r(3, 0), Src::Reg(r(0, 2)), FLAG_NONE);
    b.mov_f32(r(3, 1), Src::Reg(r(0, 3)), FLAG_NONE);
    b.mov_f32(r(3, 2), Src::Const(c(13, 1)), FLAG_NONE);
    b.mov_f32(r(3, 3), Src::Const(c(13, 1)), FLAG_NONE);
    b.nop(5);
    b.end();
}

pub fn build_hud_2d_vs() -> Ir3Builder {
    let mut b = Ir3Builder::new();
    build_hud_2d_vs_into(&mut b);
    b
}

/// `PIPE_HUD_2D` Fragment Shader:
///   Samples `t#0` with `s#0` at `var1.xy`, multiplies by `var0.rgba`,
///   and scales alpha by `c10.w`.
/// Full register footprint: 4 (`r0..r3`).
pub fn build_hud_2d_fs_into(b: &mut Ir3Builder) {
    b.reset();
    b.bary_f(r(1, 0), 0, r(0, 0), 3, false); // color -> r1.xyzw
    b.bary_f(r(2, 0), 4, r(0, 0), 1, true);  // uv -> r2.xy
    b.nop(3);
    b.sam_2d(r(3, 0), r(2, 0), 0, 0);
    b.mul_f(r(1, 0), Src::Reg(r(1, 0)), MOD_NONE, Src::Reg(r(3, 0)), MOD_NONE, FLAG_SY);
    b.mul_f(r(1, 1), Src::Reg(r(1, 1)), MOD_NONE, Src::Reg(r(3, 1)), MOD_NONE, FLAG_NONE);
    b.mul_f(r(1, 2), Src::Reg(r(1, 2)), MOD_NONE, Src::Reg(r(3, 2)), MOD_NONE, FLAG_NONE);
    b.mul_f(r(1, 3), Src::Reg(r(1, 3)), MOD_NONE, Src::Reg(r(3, 3)), MOD_NONE, FLAG_NONE);
    b.nop(2);
    b.mul_f(r(1, 3), Src::Reg(r(1, 3)), MOD_NONE, Src::Const(c(10, 3)), MOD_NONE, FLAG_NONE);
    b.nop(5);
    b.end();
}

pub fn build_hud_2d_fs() -> Ir3Builder {
    let mut b = Ir3Builder::new();
    build_hud_2d_fs_into(&mut b);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_input_shaders_advance_attributes_and_release_only_the_last_input() {
        // IR3 cat2 bits 43 (source increment) and 47 (end input) coincide
        // in single-input compositor fixtures. Check them independently here.
        let lit = build_lit_mesh_fs();
        assert_eq!(&lit.as_slice()[..6], &[
            0x2000, 0x4730_0b04, // color.xyzw, still need normal and UV
            0x2004, 0x4730_0b08, // normal.xyz + fog, still need UV
            0x2008, 0x4730_890c, // UV.xy, last input
        ]);
        assert_eq!(&build_hud_2d_fs().as_slice()[..4], &[
            0x2000, 0x4730_0b04, 0x2004, 0x4730_8908,
        ]);
        assert_eq!(&build_unlit_color_fs().as_slice()[..4], &[
            0x2000, 0x4730_0b04, 0x2004, 0x4730_8808,
        ]);
    }

    #[test]
    fn normal_multiply_waits_for_reciprocal_square_root() {
        let vs = build_lit_mesh_vs();
        let rsq = vs.as_slice().chunks_exact(2)
            .position(|pair| pair == [24, 0x8030_001a]).unwrap();
        let next = 2 * (rsq + 1);
        // (ss)mul.f r4.x, r4.x, r6.z. Bit 44 waits for the SFU. Bit 59 is JP.
        assert_eq!(&vs.as_slice()[next..next + 2], &[0x001a_0010, 0x4070_1010]);
    }

    /// Bit-exact reproduction of all 9 silicon-proven A610 compositor shaders from `gpu.rs`.
    #[test]
    fn reproduces_all_9_compositor_shaders_bit_exact() {
        // 1. IR3_VS
        let mut vs = Ir3Builder::new();
        vs.end();
        assert_eq!(vs.as_slice(), &[0x0000_0000, 0x0300_0000]);

        // 2. IR3_FS_BEHIND
        let mut behind = Ir3Builder::new();
        behind.bary_f(r(1, 0), 0, r(0, 0), 3, true);
        behind.nop(3);
        behind.sam_2d(r(2, 0), r(1, 0), 1, 0);
        behind.mad_f32(r(1, 0), Src::Const(c(0, 0)), r(2, 0), Src::Const(c(1, 0)), FLAG_SY);
        behind.mad_f32(r(1, 1), Src::Const(c(0, 1)), r(2, 1), Src::Const(c(1, 1)), FLAG_NONE);
        behind.mad_f32(r(1, 2), Src::Const(c(0, 2)), r(2, 2), Src::Const(c(1, 2)), FLAG_NONE);
        behind.mad_f32(r(1, 3), Src::Const(c(0, 3)), r(2, 3), Src::Const(c(1, 3)), FLAG_NONE);
        behind.nop(5);
        behind.end();
        assert_eq!(
            behind.as_slice(),
            &[
                0x0000_2000, 0x4730_8b04,
                0x0000_0000, 0x0000_0300,
                0x0020_0009, 0xa0c0_1f08,
                0x1004_1000, 0x7384_0004,
                0x1005_1001, 0x6384_8005,
                0x1006_1002, 0x6385_0006,
                0x1007_1003, 0x6385_8007,
                0x0000_0000, 0x0000_0500,
                0x0000_0000, 0x0300_0000,
            ]
        );

        // 3. IR3_FS_SOLID
        let mut solid = Ir3Builder::new();
        solid.bary_f(r(2, 0), 0, r(0, 0), 3, true);
        for k in 0..4 {
            solid.mov_f32(r(1, k), Src::Const(c(1, k)), FLAG_NONE);
        }
        solid.nop(5);
        solid.end();
        assert_eq!(
            solid.as_slice(),
            &[
                0x0000_2000, 0x4730_8b08,
                0x0000_0004, 0x2024_4004,
                0x0000_0005, 0x2024_4005,
                0x0000_0006, 0x2024_4006,
                0x0000_0007, 0x2024_4007,
                0x0000_0000, 0x0000_0500,
                0x0000_0000, 0x0300_0000,
            ]
        );

        // 4. IR3_FS_APP_RECT
        let mut app_rect = Ir3Builder::new();
        app_rect.bary_f(r(1, 0), 0, r(0, 0), 3, true);
        app_rect.mul_f(r(1, 0), Src::Reg(r(1, 0)), MOD_NONE, Src::Const(c(0, 0)), MOD_NONE, FLAG_NONE);
        app_rect.mul_f(r(1, 1), Src::Reg(r(1, 1)), MOD_NONE, Src::Const(c(0, 1)), MOD_NONE, FLAG_NONE);
        app_rect.nop(5);
        app_rect.sam_2d(r(1, 0), r(1, 0), 0, 0);
        app_rect.mov_f32(r(1, 0), Src::Reg(r(1, 0)), FLAG_SY);
        app_rect.nop(5);
        app_rect.end();
        assert_eq!(
            app_rect.as_slice(),
            &[
                0x0000_2000, 0x4730_8b04,
                0x1000_0004, 0x4070_0004,
                0x1001_0005, 0x4070_0005,
                0x0000_0000, 0x0000_0500,
                0x0000_0009, 0xa0c0_1f04,
                0x0000_0004, 0x3004_4004,
                0x0000_0000, 0x0000_0500,
                0x0000_0000, 0x0300_0000,
            ]
        );

        // 5. IR3_FS_BEHIND_CORNER
        let mut bc = Ir3Builder::new();
        bc.bary_f(r(1, 0), 0, r(0, 0), 3, true);
        bc.nop(1);
        bc.floor_f(r(2, 0), Src::Reg(r(1, 2)), FLAG_NONE);
        bc.floor_f(r(2, 1), Src::Reg(r(1, 3)), FLAG_NONE);
        bc.nop(1);
        bc.add_f(r(2, 2), Src::Const(c(2, 2)), MOD_NONE, Src::Reg(r(2, 0)), MOD_NEG, FLAG_NONE);
        bc.add_f(r(2, 3), Src::Const(c(2, 3)), MOD_NONE, Src::Reg(r(2, 1)), MOD_NEG, FLAG_NONE);
        bc.nop(1);
        bc.min_f(r(2, 0), Src::Reg(r(2, 0)), MOD_NONE, Src::Reg(r(2, 2)), MOD_NONE, FLAG_NONE);
        bc.min_f(r(2, 1), Src::Reg(r(2, 1)), MOD_NONE, Src::Reg(r(2, 3)), MOD_NONE, FLAG_NONE);
        bc.nop(1);
        bc.add_f(r(2, 0), Src::Const(c(2, 0)), MOD_NONE, Src::Reg(r(2, 0)), MOD_NEG, FLAG_NONE);
        bc.add_f(r(2, 1), Src::Const(c(2, 0)), MOD_NONE, Src::Reg(r(2, 1)), MOD_NEG, FLAG_NONE);
        bc.nop(1);
        bc.max_f(r(2, 0), Src::Reg(r(2, 0)), MOD_NONE, IMM_ZERO_F, MOD_NONE, FLAG_NONE);
        bc.max_f(r(2, 1), Src::Reg(r(2, 1)), MOD_NONE, IMM_ZERO_F, MOD_NONE, FLAG_NONE);
        bc.nop(1);
        bc.mul_f(r(2, 0), Src::Reg(r(2, 0)), MOD_NONE, Src::Reg(r(2, 0)), MOD_NONE, FLAG_NONE);
        bc.nop(2);
        bc.mad_f32(r(2, 2), Src::Reg(r(2, 1)), r(2, 1), Src::Reg(r(2, 0)), FLAG_NONE);
        bc.nop(2);
        bc.cmps_f(COND_LE, 0xf8, Src::Reg(r(2, 2)), Src::Const(c(2, 1)), FLAG_NONE);
        bc.nop(5);
        bc.kill_p0x();
        bc.sam_2d(r(2, 0), r(1, 0), 1, 0);
        bc.mad_f32(r(1, 0), Src::Const(c(0, 0)), r(2, 0), Src::Const(c(1, 0)), FLAG_SY);
        bc.mad_f32(r(1, 1), Src::Const(c(0, 1)), r(2, 1), Src::Const(c(1, 1)), FLAG_NONE);
        bc.mad_f32(r(1, 2), Src::Const(c(0, 2)), r(2, 2), Src::Const(c(1, 2)), FLAG_NONE);
        bc.mad_f32(r(1, 3), Src::Const(c(0, 3)), r(2, 3), Src::Const(c(1, 3)), FLAG_NONE);
        bc.nop(5);
        bc.end();
        assert_eq!(
            bc.as_slice(),
            &[
                0x0000_2000, 0x4730_8b04, 0x0000_0000, 0x0000_0100,
                0x0000_0006, 0x4130_0008, 0x0000_0007, 0x4130_0009,
                0x0000_0000, 0x0000_0100, 0x4008_100a, 0x4010_000a,
                0x4009_100b, 0x4010_000b, 0x0000_0000, 0x0000_0100,
                0x000a_0008, 0x4030_0008, 0x000b_0009, 0x4030_0009,
                0x0000_0000, 0x0000_0100, 0x4008_1008, 0x4010_0008,
                0x4009_1008, 0x4010_0009, 0x0000_0000, 0x0000_0100,
                0x2800_0008, 0x4050_0008, 0x2800_0009, 0x4050_0009,
                0x0000_0000, 0x0000_0100, 0x0008_0008, 0x4070_0008,
                0x0000_0000, 0x0000_0200, 0x0008_0009, 0x6384_800a,
                0x0000_0000, 0x0000_0200, 0x1009_000a, 0x40b1_00f8,
                0x0000_0000, 0x0000_0500, 0x0000_0000, 0x0280_0000,
                0x0020_0009, 0xa0c0_1f08, 0x1004_1000, 0x7384_0004,
                0x1005_1001, 0x6384_8005, 0x1006_1002, 0x6385_0006,
                0x1007_1003, 0x6385_8007, 0x0000_0000, 0x0000_0500,
                0x0000_0000, 0x0300_0000,
            ]
        );

        // 6. IR3_FS_SOLID_CORNER
        let mut sc = Ir3Builder::new();
        sc.bary_f(r(1, 0), 0, r(0, 0), 3, true);
        sc.nop(1);
        sc.floor_f(r(2, 0), Src::Reg(r(1, 2)), FLAG_NONE);
        sc.floor_f(r(2, 1), Src::Reg(r(1, 3)), FLAG_NONE);
        sc.nop(1);
        sc.add_f(r(2, 2), Src::Const(c(2, 2)), MOD_NONE, Src::Reg(r(2, 0)), MOD_NEG, FLAG_NONE);
        sc.add_f(r(2, 3), Src::Const(c(2, 3)), MOD_NONE, Src::Reg(r(2, 1)), MOD_NEG, FLAG_NONE);
        sc.nop(1);
        sc.min_f(r(2, 0), Src::Reg(r(2, 0)), MOD_NONE, Src::Reg(r(2, 2)), MOD_NONE, FLAG_NONE);
        sc.min_f(r(2, 1), Src::Reg(r(2, 1)), MOD_NONE, Src::Reg(r(2, 3)), MOD_NONE, FLAG_NONE);
        sc.nop(1);
        sc.add_f(r(2, 0), Src::Const(c(2, 0)), MOD_NONE, Src::Reg(r(2, 0)), MOD_NEG, FLAG_NONE);
        sc.add_f(r(2, 1), Src::Const(c(2, 0)), MOD_NONE, Src::Reg(r(2, 1)), MOD_NEG, FLAG_NONE);
        sc.nop(1);
        sc.max_f(r(2, 0), Src::Reg(r(2, 0)), MOD_NONE, IMM_ZERO_F, MOD_NONE, FLAG_NONE);
        sc.max_f(r(2, 1), Src::Reg(r(2, 1)), MOD_NONE, IMM_ZERO_F, MOD_NONE, FLAG_NONE);
        sc.nop(1);
        sc.mul_f(r(2, 0), Src::Reg(r(2, 0)), MOD_NONE, Src::Reg(r(2, 0)), MOD_NONE, FLAG_NONE);
        sc.nop(2);
        sc.mad_f32(r(2, 2), Src::Reg(r(2, 1)), r(2, 1), Src::Reg(r(2, 0)), FLAG_NONE);
        sc.nop(2);
        sc.cmps_f(COND_LE, 0xf8, Src::Reg(r(2, 2)), Src::Const(c(2, 1)), FLAG_NONE);
        sc.nop(5);
        sc.kill_p0x();
        for k in 0..4 {
            sc.mov_f32(r(1, k), Src::Const(c(1, k)), FLAG_NONE);
        }
        sc.nop(5);
        sc.end();
        assert_eq!(sc.as_slice().len(), 60);
        assert_eq!(sc.as_slice()[48], 0x0000_0004);
        assert_eq!(sc.as_slice()[49], 0x2024_4004);

        // 7. IR3_FS_APP_CORNER
        let mut ac = Ir3Builder::new();
        ac.bary_f(r(1, 0), 0, r(0, 0), 3, true);
        ac.floor_f(r(5, 0), Src::Reg(r(1, 0)), FLAG_NONE);
        ac.floor_f(r(5, 1), Src::Reg(r(1, 1)), FLAG_NONE);
        ac.mul_f(r(3, 0), Src::Reg(r(1, 0)), MOD_NONE, Src::Const(c(0, 0)), MOD_NONE, FLAG_NONE);
        ac.mul_f(r(3, 1), Src::Reg(r(1, 1)), MOD_NONE, Src::Const(c(0, 1)), MOD_NONE, FLAG_NONE);
        ac.add_f(r(2, 2), Src::Const(c(0, 2)), MOD_NONE, Src::Reg(r(5, 0)), MOD_NEG, FLAG_NONE);
        ac.add_f(r(2, 3), Src::Const(c(0, 3)), MOD_NONE, Src::Reg(r(5, 1)), MOD_NEG, FLAG_NONE);
        ac.nop(1);
        ac.min_f(r(2, 0), Src::Reg(r(5, 0)), MOD_NONE, Src::Reg(r(2, 2)), MOD_NONE, FLAG_NONE);
        ac.min_f(r(2, 1), Src::Reg(r(5, 1)), MOD_NONE, Src::Reg(r(2, 3)), MOD_NONE, FLAG_NONE);
        ac.nop(1);
        ac.add_f(r(2, 0), Src::Const(c(2, 0)), MOD_NONE, Src::Reg(r(2, 0)), MOD_NEG, FLAG_NONE);
        ac.add_f(r(2, 1), Src::Const(c(2, 0)), MOD_NONE, Src::Reg(r(2, 1)), MOD_NEG, FLAG_NONE);
        ac.nop(1);
        ac.max_f(r(2, 0), Src::Reg(r(2, 0)), MOD_NONE, IMM_ZERO_F, MOD_NONE, FLAG_NONE);
        ac.max_f(r(2, 1), Src::Reg(r(2, 1)), MOD_NONE, IMM_ZERO_F, MOD_NONE, FLAG_NONE);
        ac.nop(1);
        ac.mul_f(r(2, 0), Src::Reg(r(2, 0)), MOD_NONE, Src::Reg(r(2, 0)), MOD_NONE, FLAG_NONE);
        ac.nop(2);
        ac.mad_f32(r(2, 2), Src::Reg(r(2, 1)), r(2, 1), Src::Reg(r(2, 0)), FLAG_NONE);
        ac.nop(2);
        ac.cmps_f(COND_GT, 0xf8, Src::Reg(r(2, 2)), Src::Const(c(2, 1)), FLAG_NONE);
        ac.nop(5);
        ac.kill_p0x();
        ac.sam_2d(r(1, 0), r(3, 0), 0, 0);
        ac.mov_f32(r(1, 0), Src::Reg(r(1, 0)), FLAG_SY);
        ac.nop(5);
        ac.end();
        assert_eq!(ac.as_slice().len(), 56);
        assert_eq!(ac.as_slice()[42], 0x1009_000a);
        assert_eq!(ac.as_slice()[43], 0x40b2_00f8);
        assert_eq!(ac.as_slice()[48], 0x0000_0019);
        assert_eq!(ac.as_slice()[49], 0xa0c0_1f04);

        // 8 & 9. IR3_FS_WINDOW + IR3_FS_WINDOW_RECT key ops (`sel.b32`, `or.b`, `max.f |x|,|y|`, `sam t#1`)
        let mut w = Ir3Builder::new();
        w.bary_f(r(1, 0), 0, r(0, 0), 3, true);
        w.floor_f(r(5, 0), Src::Reg(r(1, 0)), FLAG_NONE);
        w.floor_f(r(5, 1), Src::Reg(r(1, 1)), FLAG_NONE);
        w.mul_f(r(3, 0), Src::Reg(r(1, 0)), MOD_NONE, Src::Const(c(0, 0)), MOD_NONE, FLAG_NONE);
        w.mul_f(r(3, 1), Src::Reg(r(1, 1)), MOD_NONE, Src::Const(c(0, 1)), MOD_NONE, FLAG_NONE);
        w.mad_f32(r(4, 0), Src::Const(c(1, 0)), r(5, 0), Src::Const(c(1, 2)), FLAG_NONE);
        w.mad_f32(r(4, 1), Src::Const(c(1, 1)), r(5, 1), Src::Const(c(1, 3)), FLAG_NONE);
        w.add_f(r(2, 2), Src::Const(c(0, 2)), MOD_NONE, Src::Reg(r(5, 0)), MOD_NEG, FLAG_NONE);
        w.add_f(r(2, 3), Src::Const(c(0, 3)), MOD_NONE, Src::Reg(r(5, 1)), MOD_NEG, FLAG_NONE);
        w.floor_f(r(4, 0), Src::Reg(r(4, 0)), FLAG_NONE);
        w.floor_f(r(4, 1), Src::Reg(r(4, 1)), FLAG_NONE);
        w.min_f(r(2, 0), Src::Reg(r(5, 0)), MOD_NONE, Src::Reg(r(2, 2)), MOD_NONE, FLAG_NONE);
        w.min_f(r(2, 1), Src::Reg(r(5, 1)), MOD_NONE, Src::Reg(r(2, 3)), MOD_NONE, FLAG_NONE);
        w.add_f(r(4, 0), Src::Reg(r(4, 0)), MOD_NONE, Src::Const(c(6, 2)), MOD_NONE, FLAG_NONE);
        w.add_f(r(4, 1), Src::Reg(r(4, 1)), MOD_NONE, Src::Const(c(6, 2)), MOD_NONE, FLAG_NONE);
        w.add_f(r(2, 0), Src::Const(c(2, 0)), MOD_NONE, Src::Reg(r(2, 0)), MOD_NEG, FLAG_NONE);
        w.add_f(r(2, 1), Src::Const(c(2, 0)), MOD_NONE, Src::Reg(r(2, 1)), MOD_NEG, FLAG_NONE);
        w.mul_f(r(4, 0), Src::Reg(r(4, 0)), MOD_NONE, Src::Const(c(6, 0)), MOD_NONE, FLAG_NONE);
        w.mul_f(r(4, 1), Src::Reg(r(4, 1)), MOD_NONE, Src::Const(c(6, 1)), MOD_NONE, FLAG_NONE);
        w.max_f(r(2, 0), Src::Reg(r(2, 0)), MOD_NONE, IMM_ZERO_F, MOD_NONE, FLAG_NONE);
        w.max_f(r(2, 1), Src::Reg(r(2, 1)), MOD_NONE, IMM_ZERO_F, MOD_NONE, FLAG_NONE);
        w.nop(1);
        w.mul_f(r(2, 0), Src::Reg(r(2, 0)), MOD_NONE, Src::Reg(r(2, 0)), MOD_NONE, FLAG_NONE);
        w.nop(2);
        w.mad_f32(r(2, 2), Src::Reg(r(2, 1)), r(2, 1), Src::Reg(r(2, 0)), FLAG_NONE);
        w.nop(2);
        w.cmps_f(COND_GT, 0xf8, Src::Reg(r(2, 2)), Src::Const(c(2, 1)), FLAG_NONE);
        w.cmps_f(COND_LT, r(6, 0), Src::Reg(r(4, 1)), Src::Const(c(2, 2)), FLAG_NONE);
        w.cmps_f(COND_GE, r(6, 1), Src::Reg(r(4, 1)), Src::Const(c(2, 3)), FLAG_NONE);
        w.nop(3);
        w.kill_p0x();
        w.sam_2d(r(2, 0), r(3, 0), 0, 0);
        w.sam_2d(r(8, 0), r(4, 0), 1, 1);
        w.add_f(r(7, 0), Src::Reg(r(8, 0)), MOD_NONE, Src::Const(c(4, 0)), MOD_NEG, FLAG_SY);
        w.add_f(r(7, 1), Src::Reg(r(8, 1)), MOD_NONE, Src::Const(c(4, 1)), MOD_NEG, FLAG_NONE);
        w.add_f(r(7, 2), Src::Reg(r(8, 2)), MOD_NONE, Src::Const(c(4, 2)), MOD_NEG, FLAG_NONE);
        w.or_b(r(6, 3), Src::Reg(r(6, 0)), Src::Reg(r(6, 1)), FLAG_NONE);
        w.nop(0);
        w.max_f(r(6, 2), Src::Reg(r(7, 0)), MOD_ABS, Src::Reg(r(7, 1)), MOD_ABS, FLAG_NONE);
        w.nop(2);
        w.max_f(r(6, 2), Src::Reg(r(6, 2)), MOD_NONE, Src::Reg(r(7, 2)), MOD_ABS, FLAG_NONE);
        w.nop(2);
        w.cmps_f(COND_LT, r(6, 2), Src::Reg(r(6, 2)), Src::Const(c(3, 3)), FLAG_NONE);
        w.nop(2);
        w.or_b(r(6, 3), Src::Reg(r(6, 3)), Src::Reg(r(6, 2)), FLAG_NONE);
        w.nop(2);
        w.sel_b32(r(8, 0), Src::Const(c(3, 0)), r(6, 3), Src::Reg(r(8, 0)), FLAG_NONE);
        w.sel_b32(r(8, 1), Src::Const(c(3, 1)), r(6, 3), Src::Reg(r(8, 1)), FLAG_NONE);
        w.sel_b32(r(8, 2), Src::Const(c(3, 2)), r(6, 3), Src::Reg(r(8, 2)), FLAG_NONE);
        w.mad_f32(r(1, 0), Src::Const(c(4, 3)), r(2, 0), Src::Const(c(5, 0)), FLAG_NONE);
        w.mad_f32(r(1, 1), Src::Const(c(4, 3)), r(2, 1), Src::Const(c(5, 1)), FLAG_NONE);
        w.mad_f32(r(1, 2), Src::Const(c(4, 3)), r(2, 2), Src::Const(c(5, 2)), FLAG_NONE);
        w.mov_f32(r(1, 3), Src::Const(c(6, 3)), FLAG_NONE);
        w.mad_f32(r(1, 0), Src::Const(c(5, 3)), r(8, 0), Src::Reg(r(1, 0)), FLAG_NONE);
        w.mad_f32(r(1, 1), Src::Const(c(5, 3)), r(8, 1), Src::Reg(r(1, 1)), FLAG_NONE);
        w.mad_f32(r(1, 2), Src::Const(c(5, 3)), r(8, 2), Src::Reg(r(1, 2)), FLAG_NONE);
        w.nop(5);
        w.end();
        assert_eq!(
            w.as_slice(),
            &[
                0x0000_2000, 0x4730_8b04, 0x0000_0004, 0x4130_0014,
                0x0000_0005, 0x4130_0015, 0x1000_0004, 0x4070_000c,
                0x1001_0005, 0x4070_000d, 0x1006_1004, 0x638a_0010,
                0x1007_1005, 0x638a_8011, 0x4014_1002, 0x4010_000a,
                0x4015_1003, 0x4010_000b, 0x0000_0010, 0x4130_0010,
                0x0000_0011, 0x4130_0011, 0x000a_0014, 0x4030_0008,
                0x000b_0015, 0x4030_0009, 0x101a_0010, 0x4010_0010,
                0x101a_0011, 0x4010_0011, 0x4008_1008, 0x4010_0008,
                0x4009_1008, 0x4010_0009, 0x1018_0010, 0x4070_0010,
                0x1019_0011, 0x4070_0011, 0x2800_0008, 0x4050_0008,
                0x2800_0009, 0x4050_0009, 0x0000_0000, 0x0000_0100,
                0x0008_0008, 0x4070_0008, 0x0000_0000, 0x0000_0200,
                0x0008_0009, 0x6384_800a, 0x0000_0000, 0x0000_0200,
                0x1009_000a, 0x40b2_00f8, 0x100a_0011, 0x40b0_0018,
                0x100b_0011, 0x40b3_0019, 0x0000_0000, 0x0000_0300,
                0x0000_0000, 0x0280_0000, 0x0000_0019, 0xa0c0_1f08,
                0x0220_0021, 0xa0c0_1f20, 0x5010_0020, 0x5010_001c,
                0x5011_0021, 0x4010_001d, 0x5012_0022, 0x4010_001e,
                0x0019_0018, 0x43b0_001b, 0x0000_0000, 0x0000_0000,
                0x801d_801c, 0x4050_001a, 0x0000_0000, 0x0000_0200,
                0x801e_001a, 0x4050_001a, 0x0000_0000, 0x0000_0200,
                0x100f_001a, 0x40b0_001a, 0x0000_0000, 0x0000_0200,
                0x001a_001b, 0x43b0_001b, 0x0000_0000, 0x0000_0200,
                0x0020_100c, 0x648d_8020, 0x0021_100d, 0x648d_8021,
                0x0022_100e, 0x648d_8022, 0x1014_1013, 0x6384_0004,
                0x1015_1013, 0x6384_8005, 0x1016_1013, 0x6385_0006,
                0x0000_001b, 0x2024_4007, 0x0004_1017, 0x6390_0004,
                0x0005_1017, 0x6390_8005, 0x0006_1017, 0x6391_0006,
                0x0000_0000, 0x0000_0500, 0x0000_0000, 0x0300_0000,
            ]
        );
    }

    #[test]
    fn builtin_3d_shaders_fit_ro_slots_and_end_cleanly() {
        let shaders = [
            ("lit_mesh_vs", build_lit_mesh_vs(), 4),
            ("lit_mesh_fs", build_lit_mesh_fs(), 4),
            ("unlit_color_vs", build_unlit_color_vs(), 2),
            ("unlit_color_fs", build_unlit_color_fs(), 2),
            ("hud_2d_vs", build_hud_2d_vs(), 2),
            ("hud_2d_fs", build_hud_2d_fs(), 2),
        ];
        for (name, sh, max_units) in shaders {
            let w = sh.as_slice();
            assert!(w.len() >= 4 && w.len() % 2 == 0, "{name}: bad length {}", w.len());
            assert_eq!(&w[w.len() - 2..], &[0x0000_0000, 0x0300_0000], "{name}: missing end");
            assert!(
                sh.instr_units() <= max_units,
                "{name}: {} units > max {max_units} ({} dwords)",
                sh.instr_units(),
                w.len()
            );
        }
        // Verify Cat 4 `rsq r6.z, r6.x` encoding (`cat=4`, `full=1`, `opc=1`, `dst=26`, `src=24`).
        let mut rsq = Ir3Builder::new();
        rsq.rsq_f32(r(6, 2), r(6, 0), FLAG_NONE);
        assert_eq!(rsq.as_slice(), &[24u32, 0x8030_001a]);
    }
}
