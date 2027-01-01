//! Smart Turn's existing MLX preprocessing, at fixed 16 kHz / eight seconds.
//! This shares TinyASR's 400-point FFT and preserves Whisper's Slaney mel scale.
use crate::fft::Fft400;
pub const SAMPLES: usize = 128_000;
pub struct Features {
    fft: Fft400,
    filters: Vec<Vec<(usize, f32)>>,
}
fn mel(hz: f32) -> f32 {
    if hz < 1000. {
        hz / (200. / 3.)
    } else {
        15. + (hz / 1000.).ln() / (6.4f32.ln() / 27.)
    }
}
fn hz(m: f32) -> f32 {
    if m < 15. {
        m * (200. / 3.)
    } else {
        1000. * ((m - 15.) * (6.4f32.ln() / 27.)).exp()
    }
}
impl Default for Features {
    fn default() -> Self {
        let max = mel(8000.);
        let points: Vec<f32> = (0..82).map(|i| hz(max * i as f32 / 81.)).collect();
        let filters = (0..80)
            .map(|i| {
                (0..201)
                    .filter_map(|bin| {
                        let f = bin as f32 * 40.;
                        let a = (f - points[i]) / (points[i + 1] - points[i]);
                        let b = (points[i + 2] - f) / (points[i + 2] - points[i + 1]);
                        let w = a.min(b).max(0.) * 2. / (points[i + 2] - points[i]);
                        (w > 0.).then_some((bin, w))
                    })
                    .collect()
            })
            .collect();
        Self {
            fft: Fft400::new(),
            filters,
        }
    }
}
impl Features {
    /// [80, 800], with the same left padding and normalization as Smart Turn.
    pub fn extract(&self, audio: &[f32]) -> Result<Vec<f32>, String> {
        if audio.iter().any(|x| !x.is_finite()) {
            return Err("non-finite microphone sample".into());
        }
        let audio = &audio[audio.len().saturating_sub(SAMPLES)..];
        let mut padded = vec![0f32; SAMPLES];
        padded[SAMPLES - audio.len()..].copy_from_slice(audio);
        let mean = padded.iter().sum::<f32>() / SAMPLES as f32;
        let std = (padded.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / SAMPLES as f32)
            .sqrt()
            .max(1e-7);
        for v in &mut padded {
            *v = (*v - mean) / std;
        }
        let mut output = vec![0.; 80 * 800];
        let mut window = [0f32; 400];
        let mut power = [0f32; 201];
        for frame in 0..800 {
            for (i, v) in window.iter_mut().enumerate() {
                let n = frame as isize * 160 + i as isize - 200;
                let n = if n < 0 {
                    -n
                } else if n >= SAMPLES as isize {
                    2 * SAMPLES as isize - 2 - n
                } else {
                    n
                };
                *v = padded[n as usize];
            }
            self.fft.power(&window, &mut power);
            for (m, filter) in self.filters.iter().enumerate() {
                output[m * 800 + frame] = filter
                    .iter()
                    .map(|(b, w)| power[*b] * w)
                    .sum::<f32>()
                    .max(1e-10)
                    .log10();
            }
        }
        let floor = output.iter().copied().fold(f32::NEG_INFINITY, f32::max) - 8.;
        for v in &mut output {
            *v = (v.max(floor) + 4.) / 4.;
        }
        Ok(output)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silence_is_finite_and_fixed_size() {
        let x = Features::default().extract(&[]).unwrap();
        assert_eq!(x.len(), 64000);
        assert!(x.iter().all(|v| (*v + 1.5).abs() < 1e-6));
    }
    #[test]
    fn old_audio_outside_the_window_is_ignored() {
        let f = Features::default();
        let mut a = vec![0.; SAMPLES + 512];
        a[..512].fill(0.8);
        assert_eq!(f.extract(&a).unwrap(), f.extract(&[]).unwrap());
        assert!(f.extract(&[f32::NAN]).is_err());
    }
}
