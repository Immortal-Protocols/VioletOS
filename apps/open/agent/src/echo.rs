//! SpeexDSP 160 ms linear cancellation, delay alignment and residual suppression.
//! Each 40 ms mic chunk is paired with the board's post-gain speaker samples.
use std::{
    f32::consts::PI,
    time::{Duration, Instant},
};

const N: usize = 640; // 40 ms @ 16 kHz (= 4 * 160 = 5 * 128 exact)
const TAIL_SAMPLES: i32 = 2560; // 160 ms (16 ms causal margin + 144 ms room tail)
const DELAY_HIST_LEN: usize = 4800; // 300 ms @ 16 kHz
const DELAY_DECIM: usize = 4; // 4 kHz
const DELAY_HIST_D: usize = DELAY_HIST_LEN / DELAY_DECIM; // 1200
const DELAY_BLK_D: usize = N / DELAY_DECIM; // 160
const DELAY_MAX_LAG_D: usize = 240 * 4; // 240 ms @ 4 kHz
const DELAY_NEG_LAG_D: usize = 40 * 4; // -40 ms non-causal search @ 4 kHz (0 ms audio latency)
const DELAY_TARGET_PRE: usize = 384; // 24 ms causal margin @ 16 kHz (absorbs 1-block -21.3 ms ADSP drop)

const FFT_N: usize = 256;
const FFT_HALF: usize = 128;
const FFT_BINS: usize = 129;
const PF_BANDS: usize = 6;
const PF_BAND_EDGES: [usize; PF_BANDS + 1] = [2, 8, 19, 38, 64, 96, 126];
const ENV_LAGS: [isize; 5] = [-3, 0, 2, 5, 8]; // -24, 0, +16, +40, +64 ms @ 8 ms hop

type State = *mut std::ffi::c_void;
#[link(name = "speexdsp", kind = "static")]
extern "C" {
    fn speex_echo_state_init(frame: i32, tail: i32) -> State;
    fn speex_echo_state_reset(s: State);
    fn speex_echo_state_destroy(s: State);
    fn speex_echo_ctl(s: State, cmd: i32, arg: *mut i32) -> i32;
    fn speex_echo_cancellation(s: State, mic: *const i16, reference: *const i16, out: *mut i16);
}

#[derive(Clone, Copy, Default)]
struct Cpx {
    re: f32,
    im: f32,
}

struct Fft256 {
    cos_tab: [f32; FFT_HALF],
    sin_tab: [f32; FFT_HALF],
    bitrev: [u8; FFT_N],
    sqrt_hann: [f32; FFT_N],
}

impl Fft256 {
    fn new() -> Self {
        let mut cos_tab = [0.0f32; FFT_HALF];
        let mut sin_tab = [0.0f32; FFT_HALF];
        for i in 0..FFT_HALF {
            let ang = -2.0 * PI * (i as f32) / (FFT_N as f32);
            cos_tab[i] = ang.cos();
            sin_tab[i] = ang.sin();
        }
        let mut bitrev = [0u8; FFT_N];
        let mut sqrt_hann = [0.0f32; FFT_N];
        for i in 0..FFT_N {
            let (mut r, mut v) = (0u8, i);
            for _ in 0..8 {
                r = (r << 1) | ((v & 1) as u8);
                v >>= 1;
            }
            bitrev[i] = r;
            let h = 0.5 - 0.5 * (2.0 * PI * (i as f32 + 0.5) / (FFT_N as f32)).cos();
            sqrt_hann[i] = h.sqrt();
        }
        Self { cos_tab, sin_tab, bitrev, sqrt_hann }
    }

    fn fft_cpx(&self, a: &mut [Cpx; FFT_N], inverse: bool) {
        for i in 0..FFT_N {
            let j = self.bitrev[i] as usize;
            if i < j {
                a.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= FFT_N {
            let half = len >> 1;
            let step = FFT_N / len;
            let mut i = 0;
            while i < FFT_N {
                let mut idx = 0;
                for j in 0..half {
                    let wr = self.cos_tab[idx];
                    let wi = if inverse { -self.sin_tab[idx] } else { self.sin_tab[idx] };
                    idx += step;
                    let u = a[i + j];
                    let v = a[i + j + half];
                    let tr = v.re * wr - v.im * wi;
                    let ti = v.re * wi + v.im * wr;
                    a[i + j] = Cpx { re: u.re + tr, im: u.im + ti };
                    a[i + j + half] = Cpx { re: u.re - tr, im: u.im - ti };
                }
                i += len;
            }
            len <<= 1;
        }
        if inverse {
            let inv = 1.0 / (FFT_N as f32);
            for x in a.iter_mut() {
                x.re *= inv;
                x.im *= inv;
            }
        }
    }

    fn rfft(&self, input: &[f32; FFT_N], out: &mut [Cpx; FFT_BINS]) {
        let mut tmp = [Cpx::default(); FFT_N];
        for i in 0..FFT_N {
            tmp[i].re = input[i];
        }
        self.fft_cpx(&mut tmp, false);
        out.copy_from_slice(&tmp[..FFT_BINS]);
    }

    fn irfft(&self, input: &[Cpx; FFT_BINS], out: &mut [f32; FFT_N]) {
        let mut tmp = [Cpx::default(); FFT_N];
        tmp[0] = Cpx { re: input[0].re, im: 0.0 };
        tmp[FFT_HALF] = Cpx { re: input[FFT_HALF].re, im: 0.0 };
        for k in 1..FFT_HALF {
            tmp[k] = input[k];
            tmp[FFT_N - k] = Cpx { re: input[k].re, im: -input[k].im };
        }
        self.fft_cpx(&mut tmp, true);
        for i in 0..FFT_N {
            out[i] = tmp[i].re;
        }
    }
}

struct CustomRes {
    fft: Fft256,
    in_e: [f32; FFT_HALF],
    in_y: [f32; FFT_HALF],
    in_x: [f32; FFT_HALF],
    ola: [f32; FFT_HALF],
    se: [f32; FFT_BINS],
    sy: [f32; FFT_BINS],
    pe_dt: [f32; FFT_BINS],
    sey: [Cpx; FFT_BINS],
    py_env: [f32; FFT_BINS],
    px_env: [f32; FFT_BINS],
    leak: [f32; FFT_BINS],
    noise_psd: [f32; FFT_BINS],
    g_prev: [f32; FFT_BINS],
    erle_smooth: f32,
    dt_prob: f32,
    dt_hangover: i32,
    far_hangover: i32,
    frames_far_active: i32,
    far_silent_frames: i32,
    dt_high_frames: i32,
    nl_spill: f32,
    lx_ring: [f32; 12],
    le_ring: [f32; 6],
    lx_pos: usize,
    le_pos: usize,
    ex_mean_l: [f32; 5],
    ee_mean_l: [f32; 5],
    ex_cov_l: [f32; 5],
    ex_var_x_l: [f32; 5],
    ex_var_e_l: [f32; 5],
    x_leak: [f32; PF_BANDS],
    latch_damp: f32,
    echo_floor_lin: f32,
    active_floor_lin: f32,
}

impl CustomRes {
    fn new(echo_db: f32, active_db: f32) -> Self {
        Self {
            fft: Fft256::new(),
            in_e: [0.0; FFT_HALF],
            in_y: [0.0; FFT_HALF],
            in_x: [0.0; FFT_HALF],
            ola: [0.0; FFT_HALF],
            se: [0.0; FFT_BINS],
            sy: [0.0; FFT_BINS],
            pe_dt: [0.0; FFT_BINS],
            sey: [Cpx::default(); FFT_BINS],
            py_env: [0.0; FFT_BINS],
            px_env: [0.0; FFT_BINS],
            leak: [0.25; FFT_BINS],
            noise_psd: [1e4; FFT_BINS],
            g_prev: [1.0; FFT_BINS],
            erle_smooth: 1.0,
            dt_prob: 0.0,
            dt_hangover: 0,
            far_hangover: 0,
            frames_far_active: 0,
            far_silent_frames: 0,
            dt_high_frames: 0,
            nl_spill: 0.00003,
            lx_ring: [11.5; 12],
            le_ring: [11.5; 6],
            lx_pos: 0,
            le_pos: 0,
            ex_mean_l: [11.5; 5],
            ee_mean_l: [11.5; 5],
            ex_cov_l: [0.0; 5],
            ex_var_x_l: [1e-3; 5],
            ex_var_e_l: [1e-3; 5],
            x_leak: [0.02; PF_BANDS],
            latch_damp: 0.0,
            echo_floor_lin: 10.0f32.powf(echo_db / 20.0),
            active_floor_lin: 10.0f32.powf(active_db / 20.0),
        }
    }

    fn reset(&mut self) {
        self.frames_far_active = 0;
        self.erle_smooth = 1.0;
        self.leak.fill(0.30);
        self.far_silent_frames = 0;
        self.dt_high_frames = 0;
        self.nl_spill = 0.00003;
        self.x_leak.fill(0.02);
        self.latch_damp = 0.0;
    }

    fn process128(&mut self, e128: &[f32; FFT_HALF], y128: &[f32; FFT_HALF], x128: &[f32; FFT_HALF], out128: &mut [f32; FFT_HALF], noncausal_hint: bool) {
        let (mut fe, mut fy, mut fx) = ([0.0f32; FFT_N], [0.0f32; FFT_N], [0.0f32; FFT_N]);
        for i in 0..FFT_HALF {
            let w0 = self.fft.sqrt_hann[i];
            let w1 = self.fft.sqrt_hann[FFT_HALF + i];
            fe[i] = self.in_e[i] * w0;
            fe[FFT_HALF + i] = e128[i] * w1;
            fy[i] = self.in_y[i] * w0;
            fy[FFT_HALF + i] = y128[i] * w1;
            fx[i] = self.in_x[i] * w0;
            fx[FFT_HALF + i] = x128[i] * w1;
            self.in_e[i] = e128[i];
            self.in_y[i] = y128[i];
            self.in_x[i] = x128[i];
        }
        let (mut e_sp, mut y_sp, mut x_sp) = ([Cpx::default(); FFT_BINS], [Cpx::default(); FFT_BINS], [Cpx::default(); FFT_BINS]);
        self.fft.rfft(&fe, &mut e_sp);
        self.fft.rfft(&fy, &mut y_sp);
        self.fft.rfft(&fx, &mut x_sp);

        let (mut pe, mut py, mut px) = ([0.0f32; FFT_BINS], [0.0f32; FFT_BINS], [0.0f32; FFT_BINS]);
        let (mut sum_e, mut sum_y, mut sum_x, mut sum_d) = (1.0f32, 1.0f32, 1.0f32, 1.0f32);
        for k in 0..FFT_BINS {
            pe[k] = e_sp[k].re * e_sp[k].re + e_sp[k].im * e_sp[k].im;
            py[k] = y_sp[k].re * y_sp[k].re + y_sp[k].im * y_sp[k].im;
            px[k] = x_sp[k].re * x_sp[k].re + x_sp[k].im * x_sp[k].im;
            let dr = e_sp[k].re + y_sp[k].re;
            let di = e_sp[k].im + y_sp[k].im;
            if (2..126).contains(&k) {
                sum_e += pe[k];
                sum_y += py[k];
                sum_x += px[k];
                sum_d += dr * dr + di * di;
            }
            self.py_env[k] = py[k].max(0.72 * self.py_env[k]);
            self.px_env[k] = px[k].max(0.88 * self.px_env[k]);
            self.pe_dt[k] = 0.45 * self.pe_dt[k] + 0.55 * pe[k];
            self.se[k] = 0.65 * self.se[k] + 0.35 * pe[k];
            self.sy[k] = 0.65 * self.sy[k] + 0.35 * py[k];
            let cr = e_sp[k].re * y_sp[k].re + e_sp[k].im * y_sp[k].im;
            let ci = e_sp[k].im * y_sp[k].re - e_sp[k].re * y_sp[k].im;
            self.sey[k].re = 0.65 * self.sey[k].re + 0.35 * cr;
            self.sey[k].im = 0.65 * self.sey[k].im + 0.35 * ci;
        }
        let far_env_sum: f32 = (2..126).map(|k| self.px_env[k] + self.py_env[k]).sum();
        let far_now = sum_x > 2e7 || sum_y > 1e7;
        if far_now {
            self.far_hangover = 25;
            self.far_silent_frames = 0;
            if self.frames_far_active < 10_000 {
                self.frames_far_active += 1;
            }
        } else if self.far_hangover > 0 {
            self.far_hangover -= 1;
        }
        if self.far_hangover == 0 && far_env_sum < 1e7 {
            for k in 0..FFT_BINS {
                if pe[k] < self.noise_psd[k] * 3.0 {
                    self.noise_psd[k] = (0.96 * self.noise_psd[k] + 0.04 * pe[k]).max(1e3);
                }
                self.g_prev[k] = 1.0;
            }
            self.far_silent_frames = self.far_silent_frames.saturating_add(1);
            if self.far_silent_frames > 50 {
                // Softly relax stale cross-turn confidence after >400 ms of genuine far-end silence.
                self.erle_smooth = (0.992 * self.erle_smooth + 0.008 * 3.0).max(1.0);
                for k in 2..126 {
                    self.leak[k] = 0.995 * self.leak[k] + 0.005 * 0.12;
                }
                for b in 0..PF_BANDS {
                    self.x_leak[b] = 0.995 * self.x_leak[b] + 0.005 * 0.02;
                }
                if self.frames_far_active > 30 {
                    self.frames_far_active = (self.frames_far_active - 4).max(30);
                }
            }
            self.dt_high_frames = 0;
            self.latch_damp = 0.0;
            let mut out_f = [0.0f32; FFT_N];
            self.fft.irfft(&e_sp, &mut out_f);
            for i in 0..FFT_HALF {
                out128[i] = self.ola[i] + out_f[i] * self.fft.sqrt_hann[i];
                self.ola[i] = out_f[FFT_HALF + i] * self.fft.sqrt_hann[FFT_HALF + i];
            }
            self.dt_prob = 0.0;
            self.dt_hangover = 0;
            return;
        }

        // Bidirectional lag-tolerant log-envelope correlation (-24..+64 ms) between
        // far-end and residual: detects far-end-modulated echo even under misalignment,
        // non-causality, clipping, or MBDRC gain pumping while releasing instantly on DT.
        let lx = (sum_x + 1e5).ln();
        let le = (sum_e + 1e5).ln();
        self.lx_ring[self.lx_pos] = lx;
        self.le_ring[self.le_pos] = le;
        let mut best_corr = -1.0f32;
        for (idx, &lag) in ENV_LAGS.iter().enumerate() {
            let (lxl, lel) = if lag >= 0 {
                (self.lx_ring[(self.lx_pos + 12 - lag as usize) % 12], le)
            } else {
                (lx, self.le_ring[(self.le_pos + 6 - (-lag) as usize) % 6])
            };
            self.ex_mean_l[idx] = 0.94 * self.ex_mean_l[idx] + 0.06 * lxl;
            self.ee_mean_l[idx] = 0.94 * self.ee_mean_l[idx] + 0.06 * lel;
            let dx = lxl - self.ex_mean_l[idx];
            let de = lel - self.ee_mean_l[idx];
            self.ex_cov_l[idx] = 0.94 * self.ex_cov_l[idx] + 0.06 * (dx * de);
            self.ex_var_x_l[idx] = (0.94 * self.ex_var_x_l[idx] + 0.06 * (dx * dx)).max(1e-3);
            self.ex_var_e_l[idx] = (0.94 * self.ex_var_e_l[idx] + 0.06 * (de * de)).max(1e-3);
            let c = (self.ex_cov_l[idx] / (self.ex_var_x_l[idx] * self.ex_var_e_l[idx]).sqrt()).clamp(-1.0, 1.0);
            if c > best_corr {
                best_corr = c;
            }
        }
        self.lx_pos = (self.lx_pos + 1) % 12;
        self.le_pos = (self.le_pos + 1) % 6;
        let env_corr = best_corr;

        let inst_erle = (sum_d / (sum_e + 1.0)).min(50.0);
        let latch_recovery = (self.dt_high_frames > 18 && env_corr > 0.48)
            || (self.dt_high_frames > 30 && env_corr > 0.34)
            || (noncausal_hint && far_now && env_corr > 0.25);
        if latch_recovery {
            self.latch_damp = (self.latch_damp + 0.18).min(1.0);
        } else if env_corr < 0.22 {
            self.latch_damp = 0.0;
        } else {
            self.latch_damp = (self.latch_damp - 0.12).max(0.0);
        }
        if noncausal_hint && far_now {
            self.erle_smooth = (0.80 * self.erle_smooth + 0.20 * inst_erle).min(1.6);
        } else if far_now {
            if self.dt_prob < 0.25 {
                self.erle_smooth = 0.90 * self.erle_smooth + 0.10 * inst_erle;
            } else if latch_recovery {
                self.erle_smooth = 0.85 * self.erle_smooth + 0.15 * inst_erle;
            }
        }
        let is_cold = (self.frames_far_active < 60 && self.erle_smooth < 2.8) || self.erle_smooth < 1.8;
        let cold_nl = if is_cold {
            0.65
        } else if self.erle_smooth < 4.5 {
            0.08
        } else if self.erle_smooth > 8.0 {
            0.012
        } else {
            0.015
        };

        let px_low_sum: f32 = (2..48).map(|k| self.px_env[k]).sum();
        let spill_coeff = if is_cold { 0.004 } else { self.nl_spill.max(cold_nl * 0.0022) };
        let wb_x_spill: f32 = px_low_sum * spill_coeff;
        let (mut r_est, mut coh) = ([0.0f32; FFT_BINS], [0.0f32; FFT_BINS]);
        for k in 0..FFT_BINS {
            let c2 = ((self.sey[k].re * self.sey[k].re + self.sey[k].im * self.sey[k].im)
                / (self.se[k] * self.sy[k] + 1e4))
                .min(1.0);
            coh[k] = c2;
            let mut band = 0usize;
            while band + 1 < PF_BANDS && k >= PF_BAND_EDGES[band + 1] {
                band += 1;
            }
            let x_coeff = cold_nl.max(self.x_leak[band]);
            r_est[k] = self.leak[k].max(0.014) * self.py_env[k] + x_coeff * self.px_env[k] + wb_x_spill;
        }

        let (mut max_band_dt, mut strong_bands, mut quiet_bands) = (0.0f32, 0i32, 0i32);
        for b in 0..PF_BANDS {
            let (mut pe_b, mut r_b, mut n_b, mut coh_sum) = (1.0f32, 1.0f32, 1.0f32, 0.0f32);
            for k in PF_BAND_EDGES[b]..PF_BAND_EDGES[b + 1] {
                pe_b += self.pe_dt[k];
                r_b += r_est[k];
                n_b += self.noise_psd[k];
                coh_sum += coh[k] * self.pe_dt[k];
            }
            let coh_b = coh_sum / pe_b;
            let ex = pe_b / (r_b + n_b + 1e4);
            if pe_b > 5.0 * n_b && ex > 1.95 && coh_b < 0.36 {
                let dt_b = ((ex - 1.80) / 2.6).min(1.0);
                max_band_dt = max_band_dt.max(dt_b);
                quiet_bands += 1;
                if ex > 2.8 {
                    strong_bands += 1;
                }
            }
        }
        let (mut pe_wb, mut r_wb, mut n_wb, mut coh_wb_num) = (1.0f32, 1.0f32, 1.0f32, 0.0f32);
        for k in 2..126 {
            pe_wb += self.pe_dt[k];
            r_wb += r_est[k];
            n_wb += self.noise_psd[k];
            coh_wb_num += coh[k] * self.pe_dt[k];
        }
        let coh_wb = coh_wb_num / pe_wb;
        let wb_ex = pe_wb / (r_wb + n_wb + 1e5);
        let mut inst_dt = max_band_dt;
        if wb_ex > 1.85 && pe_wb > 6.0 * n_wb && coh_wb < 0.35 {
            inst_dt = inst_dt.max(((wb_ex - 1.65) / 2.2).min(1.0));
        }
        if quiet_bands >= 2 {
            inst_dt = inst_dt.max(0.72);
        }
        if strong_bands >= 2 {
            inst_dt = inst_dt.max(0.92);
        }
        if self.latch_damp > 0.0 && !(wb_ex > 4.5 && env_corr < 0.45) {
            inst_dt *= 1.0 - 0.80 * self.latch_damp;
        }

        if inst_dt > self.dt_prob {
            self.dt_prob = inst_dt;
            if inst_dt > 0.35 {
                self.dt_hangover = 9;
            }
        } else if self.dt_hangover > 0 {
            self.dt_hangover -= 1;
            self.dt_prob = 0.90 * self.dt_prob + 0.10 * inst_dt;
        } else {
            self.dt_prob = 0.68 * self.dt_prob + 0.32 * inst_dt;
        }

        if (self.dt_prob > 0.35 || max_band_dt > 0.35) && far_now {
            self.dt_high_frames = self.dt_high_frames.saturating_add(1);
        } else {
            self.dt_high_frames = (self.dt_high_frames - 2).max(0);
        }
        if latch_recovery {
            self.dt_prob *= 1.0 - 0.55 * self.latch_damp;
            self.dt_hangover = 0;
        }

        if far_now && self.frames_far_active > 10 {
            if self.dt_prob < 0.15 {
                for k in 2..126 {
                    if self.py_env[k] > 10.0 * self.noise_psd[k] {
                        let obs = (pe[k] / (self.py_env[k] + 1.0)).clamp(0.008, 1.0);
                        self.leak[k] = 0.95 * self.leak[k] + 0.05 * obs;
                    }
                }
                for b in 0..PF_BANDS {
                    let (mut pe_b, mut px_b) = (0.0f32, 0.0f32);
                    for k in PF_BAND_EDGES[b]..PF_BAND_EDGES[b + 1] {
                        pe_b += pe[k];
                        px_b += self.px_env[k];
                    }
                    if px_b > 1e7 {
                        let obs = (pe_b / (px_b + 1.0)).clamp(0.01, 0.95);
                        self.x_leak[b] = 0.96 * self.x_leak[b] + 0.04 * obs;
                    }
                }
                if px_low_sum > 1e8 {
                    let hi_pe: f32 = (48..126).map(|k| pe[k]).sum::<f32>() / 78.0;
                    let obs_spill = (hi_pe / (px_low_sum + 1.0)).clamp(0.000025, 0.0008);
                    self.nl_spill = 0.985 * self.nl_spill + 0.015 * obs_spill;
                }
            } else if latch_recovery {
                for k in 2..126 {
                    if self.py_env[k] > 10.0 * self.noise_psd[k] {
                        let obs = (pe[k] / (self.py_env[k] + 1.0)).clamp(0.008, 0.85);
                        if obs > self.leak[k] {
                            self.leak[k] = 0.90 * self.leak[k] + 0.10 * obs;
                        }
                    }
                }
                for b in 0..PF_BANDS {
                    let (mut pe_b, mut px_b) = (0.0f32, 0.0f32);
                    for k in PF_BAND_EDGES[b]..PF_BAND_EDGES[b + 1] {
                        pe_b += pe[k];
                        px_b += self.px_env[k];
                    }
                    if px_b > 1e7 {
                        let obs = (pe_b / (px_b + 1.0)).clamp(0.015, 0.95);
                        if obs > self.x_leak[b] {
                            self.x_leak[b] = 0.88 * self.x_leak[b] + 0.12 * obs;
                        }
                    }
                }
                if px_low_sum > 1e8 {
                    let hi_pe: f32 = (48..126).map(|k| pe[k]).sum::<f32>() / 78.0;
                    let obs_spill = (hi_pe / (px_low_sum + 1.0)).clamp(0.00003, 0.0018);
                    if obs_spill > self.nl_spill {
                        self.nl_spill = 0.93 * self.nl_spill + 0.07 * obs_spill;
                    }
                }
            }
        }

        let over_sub = 2.15 * (1.0 - self.dt_prob) + 0.38 * self.dt_prob;
        let base_floor = self.echo_floor_lin * (1.0 - self.dt_prob) + self.active_floor_lin * self.dt_prob;
        for k in 0..FFT_BINS {
            let bin_ex = pe[k] / (r_est[k] + self.noise_psd[k] + 1e3);
            let snr = ((pe[k] - over_sub * r_est[k]) / (pe[k] + 1e3)).max(0.0);
            let mut g = snr.sqrt();
            if self.dt_prob > 0.28 && bin_ex > 1.75 && coh[k] < 0.38 {
                g = g.max((0.78 + 0.10 * bin_ex).min(1.0));
            }
            let echo_share = r_est[k] / (r_est[k] + self.noise_psd[k] + 1e3);
            let bin_floor = (1.0 - echo_share) + echo_share * base_floor;
            g = g.clamp(bin_floor, 1.0);
            g = if g > self.g_prev[k] {
                0.18 * self.g_prev[k] + 0.82 * g
            } else {
                0.55 * self.g_prev[k] + 0.45 * g
            };
            self.g_prev[k] = g;
            e_sp[k].re *= g;
            e_sp[k].im *= g;
        }

        let mut out_f = [0.0f32; FFT_N];
        self.fft.irfft(&e_sp, &mut out_f);
        for i in 0..FFT_HALF {
            out128[i] = self.ola[i] + out_f[i] * self.fft.sqrt_hann[i];
            self.ola[i] = out_f[FFT_HALF + i] * self.fft.sqrt_hann[FFT_HALF + i];
        }
    }
}

struct DelayAligner {
    x_d: Vec<f32>,
    y_d_hist: Vec<f32>,
    ref_ring: Vec<i16>,
    ring_pos: usize,
    delay_samples: usize,
    locked: bool,
    cand_lags: [isize; 3],
    cand_cnt: usize,
    frames_poor_erle: u32,
    erle_smooth: f32,
    noncausal: bool,
    noncausal_streak: u32,
}

impl Default for DelayAligner {
    fn default() -> Self {
        Self {
            x_d: vec![0.0; DELAY_HIST_D],
            y_d_hist: vec![0.0; DELAY_BLK_D + DELAY_NEG_LAG_D],
            ref_ring: vec![0; DELAY_HIST_LEN],
            ring_pos: 0,
            delay_samples: 0,
            locked: false,
            cand_lags: [0; 3],
            cand_cnt: 0,
            frames_poor_erle: 0,
            erle_smooth: 1.0,
            noncausal: false,
            noncausal_streak: 0,
        }
    }
}

impl DelayAligner {
    fn step(&mut self, mic: &[i16; N], reference: &[i16], aligned: &mut [i16; N], last_erle: f32) -> bool {
        self.x_d.copy_within(DELAY_BLK_D..DELAY_HIST_D, 0);
        self.y_d_hist.copy_within(DELAY_BLK_D..DELAY_BLK_D + DELAY_NEG_LAG_D, 0);
        let y_base = DELAY_NEG_LAG_D;
        let (mut x_e, mut y_e) = (0.0f32, 0.0f32);
        for i in 0..DELAY_BLK_D {
            let xs = 0.25 * (reference[4 * i] as f32 + reference[4 * i + 1] as f32
                + reference[4 * i + 2] as f32 + reference[4 * i + 3] as f32);
            let ys = 0.25 * (mic[4 * i] as f32 + mic[4 * i + 1] as f32
                + mic[4 * i + 2] as f32 + mic[4 * i + 3] as f32);
            self.x_d[DELAY_HIST_D - DELAY_BLK_D + i] = xs;
            self.y_d_hist[y_base + i] = ys;
            x_e += xs * xs;
            y_e += ys * ys;
        }
        for &r in &reference[..N] {
            self.ref_ring[self.ring_pos] = r;
            self.ring_pos = (self.ring_pos + 1) % DELAY_HIST_LEN;
        }
        if x_e > 1e6 {
            let alpha = if last_erle < 1.5 { 0.25 } else { 0.15 };
            self.erle_smooth = (1.0 - alpha) * self.erle_smooth + alpha * last_erle;
            if self.locked && self.erle_smooth < 2.4 {
                self.frames_poor_erle += 1;
            } else {
                self.frames_poor_erle = 0;
            }
            if self.erle_smooth > 2.8 {
                self.noncausal = false;
                self.noncausal_streak = 0;
            }
        }
        let mut reset_aec = false;
        if (!self.locked || self.frames_poor_erle >= 4) && x_e > 1e6 && y_e > 2e5 {
            let base = DELAY_HIST_D - DELAY_BLK_D;
            let y_cur = &self.y_d_hist[y_base..y_base + DELAY_BLK_D];
            let (mut best_lag, mut best_r) = (0isize, 0.0f32);
            for lag in (0..=DELAY_MAX_LAG_D).step_by(2) {
                let xp = &self.x_d[base - lag..base - lag + DELAY_BLK_D];
                let (mut xx, mut xy) = (1e5f32, 0.0f32);
                for j in (0..DELAY_BLK_D).step_by(2) {
                    xx += xp[j] * xp[j];
                    xy += xp[j] * y_cur[j];
                }
                let r = (xy * xy) / (xx * (y_e * 0.5 + 1e5));
                if r > best_r { best_r = r; best_lag = lag as isize; }
            }
            let x_cur = &self.x_d[base..base + DELAY_BLK_D];
            for nlag in (2..=DELAY_NEG_LAG_D).step_by(2) {
                let yp = &self.y_d_hist[y_base - nlag..y_base - nlag + DELAY_BLK_D];
                let (mut yy, mut xy) = (1e5f32, 0.0f32);
                for j in (0..DELAY_BLK_D).step_by(2) {
                    yy += yp[j] * yp[j];
                    xy += x_cur[j] * yp[j];
                }
                let r = (xy * xy) / ((x_e * 0.5 + 1e5) * yy);
                if r > best_r { best_r = r; best_lag = -(nlag as isize); }
            }
            let lo = (best_lag - 4).max(-(DELAY_NEG_LAG_D as isize));
            let hi = (best_lag + 4).min(DELAY_MAX_LAG_D as isize);
            best_r = 0.0;
            for lag in lo..=hi {
                let r = if lag >= 0 {
                    let ulag = lag as usize;
                    let xp = &self.x_d[base - ulag..base - ulag + DELAY_BLK_D];
                    let (mut xx, mut xy) = (1e5f32, 0.0f32);
                    for j in 0..DELAY_BLK_D {
                        xx += xp[j] * xp[j];
                        xy += xp[j] * y_cur[j];
                    }
                    (xy * xy) / (xx * (y_e + 1e5))
                } else {
                    let nlag = (-lag) as usize;
                    let yp = &self.y_d_hist[y_base - nlag..y_base - nlag + DELAY_BLK_D];
                    let (mut yy, mut xy) = (1e5f32, 0.0f32);
                    for j in 0..DELAY_BLK_D {
                        yy += yp[j] * yp[j];
                        xy += x_cur[j] * yp[j];
                    }
                    (xy * xy) / ((x_e + 1e5) * yy)
                };
                if r > best_r { best_r = r; best_lag = lag; }
            }
            let r_thresh = if self.locked { 0.22 } else { 0.18 };
            if best_r > r_thresh {
                let raw_lag_samples = best_lag * (DELAY_DECIM as isize);
                if raw_lag_samples < 0 {
                    self.noncausal_streak += 1;
                    if self.noncausal_streak >= 2 {
                        self.noncausal = true;
                        if self.delay_samples > 0 {
                            self.delay_samples = 0;
                            self.erle_smooth = 1.0;
                            reset_aec = true;
                        }
                        self.cand_cnt = 0;
                        self.frames_poor_erle = 0;
                    }
                } else {
                    self.noncausal_streak = 0;
                    self.noncausal = false;
                    let target = (raw_lag_samples as usize).saturating_sub(DELAY_TARGET_PRE).min(DELAY_HIST_LEN - N);
                    if !self.locked && self.cand_cnt == 0 && best_r > 0.25 {
                        self.delay_samples = target;
                        reset_aec = true;
                    }
                    self.cand_lags[self.cand_cnt] = raw_lag_samples;
                    self.cand_cnt += 1;
                    if self.cand_cnt == 3 {
                        let mut tmp = self.cand_lags;
                        tmp.sort_unstable();
                        let med_raw = tmp[1];
                        let spread = tmp[2] - tmp[0];
                        let med_target = (med_raw.max(0) as usize).saturating_sub(DELAY_TARGET_PRE).min(DELAY_HIST_LEN - N);
                        let cur_margin = med_raw - self.delay_samples as isize;
                        let do_shift = if self.locked {
                            let diff = med_target as isize - self.delay_samples as isize;
                            spread <= 192 && ((cur_margin < 96 && med_target != self.delay_samples) || diff < -96 || diff > 320)
                        } else {
                            med_target.abs_diff(self.delay_samples) > 96
                        };
                        if do_shift {
                            self.delay_samples = med_target;
                            self.erle_smooth = 1.0;
                            reset_aec = true;
                        }
                        self.locked = true;
                        self.cand_cnt = 0;
                        self.frames_poor_erle = 0;
                    }
                }
            }
        }
        let start = (self.ring_pos + DELAY_HIST_LEN - N - self.delay_samples) % DELAY_HIST_LEN;
        for i in 0..N {
            aligned[i] = self.ref_ring[(start + i) % DELAY_HIST_LEN];
        }
        reset_aec
    }
}

pub struct Cancel {
    s: State,
    res: CustomRes,
    aligner: DelayAligner,
    last_erle: f32,
    next: Option<Instant>,
    frames: u32,
}

impl Default for Cancel {
    fn default() -> Self {
        let s = unsafe { speex_echo_state_init(160, TAIL_SAMPLES) };
        assert!(!s.is_null());
        assert_eq!(unsafe { speex_echo_ctl(s, 24, &mut 16000) }, 0);
        Self {
            s,
            res: CustomRes::new(-46.0, -3.0),
            aligner: DelayAligner::default(),
            last_erle: 1.0,
            next: None,
            frames: 0,
        }
    }
}

impl Drop for Cancel {
    fn drop(&mut self) {
        unsafe { speex_echo_state_destroy(self.s) }
    }
}

impl Cancel {
    pub fn process(&mut self, reference: &[i16], at: Instant, pcm: &mut [u8]) -> u16 {
        assert_eq!(pcm.len(), N * 2);
        let end = self
            .next
            .filter(|&t| {
                at.saturating_duration_since(t) < Duration::from_millis(100)
                    && t.saturating_duration_since(at) < Duration::from_millis(100)
            })
            .unwrap_or(at);
        let offset = self
            .next
            .map(|t| {
                at.saturating_duration_since(t).as_micros() as i64
                    - t.saturating_duration_since(at).as_micros() as i64
            })
            .unwrap_or(0);
        if offset.abs() > 200_000 {
            unsafe { speex_echo_state_reset(self.s) };
            self.res.reset();
            self.aligner.locked = false;
            self.aligner.cand_cnt = 0;
        }
        self.next = Some(end + Duration::from_millis(40));

        let mut mic_blk = [0i16; N];
        for (dst, b) in mic_blk.iter_mut().zip(pcm.chunks_exact(2)) {
            *dst = i16::from_le_bytes([b[0], b[1]]);
        }
        let mut ref_aligned = [0i16; N];
        if self.aligner.step(&mic_blk, reference, &mut ref_aligned, self.last_erle) {
            unsafe { speex_echo_state_reset(self.s) };
            self.res.reset();
        }

        // 4 x 160-sample linear Speex MDF frames (= 640 samples)
        let mut lin_blk = [0i16; N];
        let (mut mic_e, mut lin_e) = (1.0f64, 1.0f64);
        for f in 0..4 {
            let base = f * 160;
            let mic = &mic_blk[base..base + 160];
            let far = &ref_aligned[base..base + 160];
            let lin = &mut lin_blk[base..base + 160];
            unsafe {
                speex_echo_cancellation(self.s, mic.as_ptr(), far.as_ptr(), lin.as_mut_ptr());
            }
            for j in 0..160 {
                mic_e += (mic[j] as f64).powi(2);
                lin_e += (lin[j] as f64).powi(2);
            }
        }
        self.last_erle = (mic_e / lin_e) as f32;

        // 5 x 128-sample (8 ms hop) custom WOLA double-talk-safe RES (= 640 samples exact)
        let mut peak = 0u16;
        for h in 0..5 {
            let base = h * FFT_HALF;
            let (mut ef, mut yf, mut xf, mut of) = ([0.0f32; FFT_HALF], [0.0f32; FFT_HALF], [0.0f32; FFT_HALF], [0.0f32; FFT_HALF]);
            for i in 0..FFT_HALF {
                let m = mic_blk[base + i] as f32;
                let l = lin_blk[base + i] as f32;
                ef[i] = l;
                yf[i] = m - l;
                xf[i] = ref_aligned[base + i] as f32;
            }
            self.res.process128(&ef, &yf, &xf, &mut of, self.aligner.noncausal);
            for i in 0..FFT_HALF {
                let s = of[i].round().clamp(-32768.0, 32767.0) as i16;
                peak = peak.max(s.unsigned_abs());
                let byte_idx = (base + i) * 2;
                pcm[byte_idx..byte_idx + 2].copy_from_slice(&s.to_le_bytes());
            }
        }
        self.frames += 1;
        peak
    }
}
