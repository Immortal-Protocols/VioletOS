// Adapted from TinyASR, Apache-2.0, src/lid/mod.rs.
use std::f64::consts::PI;
const N_FFT: usize = 400;
const N_BINS: usize = 201;
/// 400-point real-input Hann-windowed FFT via 16 x 25 Cooley-Tukey (25 = 5 x 5).
pub(crate) struct Fft400 {
    hann: [f32; N_FFT],
    tw16: [(f32, f32); 8],
    tw25: [(f32, f32); 25],
    tw400: [(f32, f32); N_FFT],
}

impl Fft400 {
    pub(crate) fn new() -> Self {
        let mut hann = [0.0f32; N_FFT];
        for n in 0..N_FFT {
            hann[n] = (0.5 - 0.5 * (2.0 * PI * n as f64 / N_FFT as f64).cos()) as f32;
        }
        let mut tw16 = [(0.0f32, 0.0f32); 8];
        for k in 0..8 {
            let a = -2.0 * PI * k as f64 / 16.0;
            tw16[k] = (a.cos() as f32, a.sin() as f32);
        }
        let mut tw25 = [(0.0f32, 0.0f32); 25];
        for k in 0..25 {
            let a = -2.0 * PI * k as f64 / 25.0;
            tw25[k] = (a.cos() as f32, a.sin() as f32);
        }
        let mut tw400 = [(0.0f32, 0.0f32); N_FFT];
        for k in 0..N_FFT {
            let a = -2.0 * PI * k as f64 / N_FFT as f64;
            tw400[k] = (a.cos() as f32, a.sin() as f32);
        }
        Self {
            hann,
            tw16,
            tw25,
            tw400,
        }
    }

    #[inline(always)]
    fn fft5(r: &mut [f32; 5], i: &mut [f32; 5]) {
        const C1: f32 = 0.309_017; // cos(2pi/5)
        const S1: f32 = 0.951_056_5; // sin(2pi/5)
        const C2: f32 = -0.809_017; // cos(4pi/5)
        const S2: f32 = 0.587_785_24; // sin(4pi/5)
        let (t1r, t1i) = (r[1] + r[4], i[1] + i[4]);
        let (t2r, t2i) = (r[2] + r[3], i[2] + i[3]);
        let (t3r, t3i) = (r[1] - r[4], i[1] - i[4]);
        let (t4r, t4i) = (r[2] - r[3], i[2] - i[3]);
        let (r0, i0) = (r[0], i[0]);
        r[0] = r0 + t1r + t2r;
        i[0] = i0 + t1i + t2i;
        let (m1r, m1i) = (r0 + C1 * t1r + C2 * t2r, i0 + C1 * t1i + C2 * t2i);
        let (m2r, m2i) = (r0 + C2 * t1r + C1 * t2r, i0 + C2 * t1i + C1 * t2i);
        let (s1r, s1i) = (S1 * t3i + S2 * t4i, -(S1 * t3r + S2 * t4r));
        let (s2r, s2i) = (S2 * t3i - S1 * t4i, -(S2 * t3r - S1 * t4r));
        r[1] = m1r + s1r;
        i[1] = m1i + s1i;
        r[4] = m1r - s1r;
        i[4] = m1i - s1i;
        r[2] = m2r + s2r;
        i[2] = m2i + s2i;
        r[3] = m2r - s2r;
        i[3] = m2i - s2i;
    }

    pub(crate) fn power(&self, x: &[f32; N_FFT], out: &mut [f32]) {
        const BITREV16: [usize; 16] = [0, 8, 4, 12, 2, 10, 6, 14, 1, 9, 5, 13, 3, 11, 7, 15];
        // Stage 1: 25 x 16-point radix-2 FFTs over n = 25*n1 + n2, then twiddle by W_400^(k1*n2).
        let mut gr = [[0.0f32; 25]; 16];
        let mut gi = [[0.0f32; 25]; 16];
        for n2 in 0..25 {
            let mut rr = [0.0f32; 16];
            let mut ii = [0.0f32; 16];
            for n1 in 0..16 {
                let idx = 25 * n1 + n2;
                rr[BITREV16[n1]] = x[idx] * self.hann[idx];
            }
            for s in (0..16).step_by(2) {
                let (a, b) = (rr[s], rr[s + 1]);
                rr[s] = a + b;
                rr[s + 1] = a - b;
            }
            let mut len = 4;
            while len <= 16 {
                let half = len / 2;
                let step = 16 / len;
                for s in (0..16).step_by(len) {
                    for k in 0..half {
                        let (c, d) = self.tw16[k * step];
                        let (a, b) = (s + k, s + k + half);
                        let (xr, xi) = (rr[b] * c - ii[b] * d, rr[b] * d + ii[b] * c);
                        rr[b] = rr[a] - xr;
                        ii[b] = ii[a] - xi;
                        rr[a] += xr;
                        ii[a] += xi;
                    }
                }
                len <<= 1;
            }
            for k1 in 0..16 {
                let (c, d) = self.tw400[(k1 * n2) % N_FFT];
                gr[k1][n2] = rr[k1] * c - ii[k1] * d;
                gi[k1][n2] = rr[k1] * d + ii[k1] * c;
            }
        }
        // Stage 2: 16 x 25-point (5 x 5) FFTs; output bin k = 16*k2 + k1 for k < N_BINS (201).
        for k1 in 0..16 {
            let (ar, ai) = (&gr[k1], &gi[k1]);
            let mut tr = [[0.0f32; 5]; 5];
            let mut ti = [[0.0f32; 5]; 5];
            // 5 x 5-pt FFTs along m1 (stride 5)
            for m2 in 0..5 {
                let mut r = [ar[m2], ar[5 + m2], ar[10 + m2], ar[15 + m2], ar[20 + m2]];
                let mut i = [ai[m2], ai[5 + m2], ai[10 + m2], ai[15 + m2], ai[20 + m2]];
                Self::fft5(&mut r, &mut i);
                for q1 in 0..5 {
                    let (c, d) = self.tw25[(q1 * m2) % 25];
                    tr[q1][m2] = r[q1] * c - i[q1] * d;
                    ti[q1][m2] = r[q1] * d + i[q1] * c;
                }
            }
            // 5 x 5-pt FFTs along m2
            for q1 in 0..5 {
                Self::fft5(&mut tr[q1], &mut ti[q1]);
                for q2 in 0..5 {
                    let k2 = 5 * q2 + q1;
                    let k = 16 * k2 + k1;
                    if k < N_BINS {
                        out[k] = tr[q1][q2] * tr[q1][q2] + ti[q1][q2] * ti[q1][q2];
                    }
                }
            }
        }
    }
}
