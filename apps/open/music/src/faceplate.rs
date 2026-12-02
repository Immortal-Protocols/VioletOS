use crate::{
    library::Track,
    ui::{UiState, View},
};
use std::{collections::BTreeMap, f32::consts::PI};
use violet::{
    faceplate::{self as fp, Typography},
    Canvas,
};
pub fn tapes(tracks: &[Track]) -> Vec<(&str, Vec<&Track>)> {
    let mut tapes = BTreeMap::<&str, Vec<&Track>>::new();
    for t in tracks {
        tapes.entry(t.station.as_str()).or_default().push(t)
    }
    tapes.into_iter().collect()
}
fn time(ms: u64) -> String {
    let s = ms.saturating_add(500) / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}
fn ease(now: f32, to: f32, up: f32, down: f32, dt: f32) -> f32 {
    now + (to - now) * (1. - (-dt * if to > now { up } else { down }).exp())
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
struct Pattern {
    at: std::time::Instant,
    bands: [f32; 8],
    level: f32,
    live: f32,
    track: String,
    n: usize,
    amp: Vec<f32>,
}
pub struct Music {
    pub native: bool,
    patterns: Vec<Pattern>,
    fonts: Typography,
}
impl Music {
    pub fn new() -> Self {
        Self {
            native: true,
            patterns: Vec::new(),
            fonts: Typography::load(),
        }
    }
    fn grille(
        &mut self,
        cv: &mut Canvas,
        t: &Track,
        s: &UiState,
        x: f32,
        y: f32,
        side: f32,
        n: usize,
        color: u32,
    ) {
        let i = self
            .patterns
            .iter()
            .position(|p| p.track == t.id && p.n == n);
        let fresh = i.is_none();
        let i = i.unwrap_or_else(|| {
            if self.patterns.len() >= 60 {
                self.patterns.remove(0);
            }
            self.patterns.push(Pattern {
                track: t.id.clone(),
                n,
                amp: vec![0.; n * n],
                at: std::time::Instant::now(),
                bands: [0.; 8],
                level: 0.,
                live: 0.,
            });
            self.patterns.len() - 1
        });
        let state = &mut self.patterns[i];
        let dt = if fresh {
            0.016
        } else {
            state.at.elapsed().as_secs_f32().min(0.05)
        };
        state.at = std::time::Instant::now();
        let pitch = side / n as f32;
        let mid = (n - 1) as f32 / 2.;
        let on = s.is_playing && s.current_track.is_some_and(|c| c.id == t.id);
        for i in 0..8 {
            let target = if on {
                s.bands[2 * i]
                    .max(s.bands[2 * i + 1])
                    .clamp(0., 1.)
                    .powf(1.7)
            } else {
                0.
            };
            state.bands[i] = ease(state.bands[i], target, 22., 5., dt);
        }
        state.level = ease(
            state.level,
            if on { (s.level * 1.5).min(1.) } else { 0. },
            24.,
            4.5,
            dt,
        );
        state.live = ease(state.live, if on { 1. } else { 0. }, 6., 3., dt);
        let band = |fraction: f32| {
            let x = (fraction * 8. - 0.5).clamp(0., 7.);
            let i = x as usize;
            state.bands[i] + (state.bands[(i + 1).min(7)] - state.bands[i]) * (x - i as f32)
        };
        // Locomo supplies PCM levels and time. Its library has no per-track
        // visual seed or BPM, so use a stable ID seed and the playback clock.
        let seed =
            t.id.bytes()
                .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
        let song = crate::synth::song(&t.id);
        let seed = song.map_or(seed, |s| s.seed);
        let beat = if on {
            s.pos_ms as f32 / 1000. * song.map_or(1., |s| s.bpm as f32 / 60.)
        } else {
            0.
        };
        let rings = (2 + seed % 3) as f32;
        let arms = (2 + seed % 2) as f32;
        for row in 0..n {
            for col in 0..n {
                let dx = col as f32 - mid;
                let dy = row as f32 - mid;
                let d = dx.hypot(dy) / (n as f32 / 2.);
                if d > 1. {
                    continue;
                }
                let a = dy.atan2(dx);
                let (play, rest) = match seed % 4 {
                    0 => {
                        let w = 0.5 + 0.5 * (d * rings * 2. * PI - beat * PI).cos();
                        (
                            ((0.12 + 0.88 * w) * (0.45 * state.level + 0.75 * band(d))).min(1.),
                            0.12 + 0.3 * (0.5 + 0.5 * (d * rings * 2. * PI).cos()),
                        )
                    }
                    1 => (
                        (band(d) * (0.82 + 0.18 * (a * 6. + beat * PI).cos())
                            + 0.25 * state.level * (1. - d))
                            .min(1.),
                        0.34 - 0.2 * d,
                    ),
                    2 => {
                        let freq = (col as f32 + 0.5) / n as f32;
                        let yn = dy.abs() / (n as f32 / 2.);
                        let rest_band = [0.3, 0.5, 0.75, 0.45, 0.6, 0.38, 0.55, 0.3]
                            [((freq * 8.) as usize).min(7)];
                        (
                            0.05 + 0.9 * (1. - smooth(-0.42, 0.3, yn - band(freq) * 1.05)),
                            0.08 + 0.37 * (1. - smooth(-0.25, 0.2, yn - rest_band)),
                        )
                    }
                    _ => {
                        let sw = 0.5 + 0.5 * (a * arms + d * 7. - beat * PI / 2.).cos();
                        ((sw * (0.12 + band(d) * 1.05)).min(1.), 0.1 + 0.34 * sw)
                    }
                };
                let target = rest + (play - rest) * state.live;
                let cell = &mut state.amp[row * n + col];
                *cell = if fresh {
                    target
                } else {
                    ease(*cell, target, 20., 8., dt)
                };
                let r = pitch * (0.07 + 0.4 * *cell);
                cv.circle(
                    (x + (col as f32 + 0.5) * pitch) * 2.,
                    (y + (row as f32 + 0.5) * pitch) * 2.,
                    r * 2.,
                    color,
                )
            }
        }
    }
    pub fn draw(&mut self, cv: &mut Canvas, s: &UiState) {
        cv.fill(cv.bounds(), fp::g().chassis);
        match s.view {
            View::Stations => {
                self.fonts
                    .label(cv, fp::t().readout_md, "Music", 24., 52., fp::g().ink_1);
                key(cv, 316., 44., 32., 32., "more", fp::b().key);
                let tapes = tapes(s.tracks);
                let bottom = if s.current_track.is_some() {
                    638.
                } else {
                    695.
                };
                cv.set_clip(fp::bounds(12., 116., 336., bottom - 116.));
                if tapes.is_empty() {
                    self.fonts
                        .label(cv, fp::t().heading, "No mixtapes yet", 28., 140., fp::g().ink_1);
                    self.fonts.label(
                        cv,
                        fp::t().label,
                        "Generate a track or sync your library.",
                        28.,
                        174.,
                        fp::g().ink_2,
                    )
                }
                for (i, (name, list)) in tapes.iter().enumerate() {
                    let y = 116. + 148. * i as f32 - s.scroll / 2.;
                    if y + 144. < 116. || y > bottom {
                        continue;
                    }
                    fp::plate(cv, fp::bounds(12., y, 336., 144.), fp::b().key);
                    self.fonts
                        .label(cv, fp::t().title, name, 28., y + 16., fp::g().ink_2);
                    let live = s
                        .current_track
                        .filter(|t| t.station == *name && s.is_playing);
                    self.grille(
                        cv,
                        live.unwrap_or(list[0]),
                        s,
                        28.,
                        y + 64.,
                        64.,
                        13,
                        fp::g().ink_2,
                    );
                    if live.is_some() {
                        cv.circle(648., 2. * (y + 24.), 8., fp::g().accent)
                    }
                    let summary = format!(
                        "{} tracks · {}",
                        list.len(),
                        time(list.iter().map(|t| t.duration_ms).sum())
                    );
                    self.fonts.label(
                        cv,
                        fp::t().fine,
                        &summary,
                        332. - self.fonts.width(fp::t().fine, &summary),
                        y + 115.,
                        fp::g().ink_2,
                    )
                }
                cv.reset_clip();
                fp::plate(cv, fp::bounds(12., 707., 336., 81.), fp::g().accent);
                fp::icon(cv, "plus", 109., 731.5, 32., fp::g().on_accent);
                self.fonts
                    .label(cv, fp::t().title, "Generate", 149., 733.5, fp::g().on_accent);
                self.mini(cv, s, 646.);
            }
            View::Playlist(kind) => {
                key(cv, 12., 44., 32., 32., "chevron-left", fp::b().key);
                key(cv, 316., 44., 32., 32., "more", fp::b().key);
                self.fonts
                    .label(cv, fp::t().readout_md, kind.title(), 24., 100., fp::g().ink_1);
                let bottom = if s.current_track.is_some() {
                    652.
                } else {
                    720.
                };
                cv.set_clip(fp::bounds(12., 164., 336., bottom - 164.));
                for (row, &i) in s.filtered.iter().enumerate() {
                    let y = 164. + 68. * row as f32 - s.scroll / 2.;
                    if y + 64. < 164. || y > bottom {
                        continue;
                    }
                    let t = &s.tracks[i];
                    fp::plate(cv, fp::bounds(12., y, 336., 64.), fp::b().key);
                    self.grille(cv, t, s, 24., y + 12., 40., 9, fp::g().ink_2);
                    let len = time(t.duration_ms);
                    cv.set_clip(fp::bounds(76., y, 196., 64.).intersect(fp::bounds(
                        12.,
                        164.,
                        336.,
                        bottom - 164.,
                    )));
                    self.fonts
                        .label(cv, fp::t().label, &t.title, 76., y + 23., fp::g().ink_1);
                    cv.set_clip(fp::bounds(12., 164., 336., bottom - 164.));
                    self.fonts.label(
                        cv,
                        fp::t().data,
                        &len,
                        332. - self.fonts.width(fp::t().data, &len),
                        y + 24.,
                        fp::g().ink_2,
                    )
                }
                cv.reset_clip();
                self.mini(cv, s, 656.);
                fp::plate(cv, fp::bounds(12., 724., 336., 64.), fp::g().accent);
                fp::icon(cv, "plus", 97., 740., 32., fp::g().on_accent);
                self.fonts.label(
                    cv,
                    fp::t().label,
                    "Generate a track",
                    137.,
                    748.,
                    fp::g().on_accent,
                );
            }
            View::NowPlaying => {
                key(cv, 12., 44., 32., 32., "chevron-down", fp::b().key);
                key(cv, 316., 44., 32., 32., "more", fp::b().key);
                if let Some(t) = s.current_track {
                    self.grille(cv, t, s, 45.6, 177., 268.8, 21, fp::g().ink_1);
                    fp::plate(cv, fp::bounds(12., 535., 336., 64.), fp::b().key);
                    let number = s
                        .tracks
                        .iter()
                        .filter(|r| r.station == t.station)
                        .position(|r| r.id == t.id)
                        .unwrap_or(0)
                        + 1;
                    fp::numerals(cv, &format!("{number:02}"), 28., 551., 32., fp::g().ink_2);
                    cv.set_clip(fp::bounds(94., 535., 191., 64.));
                    self.fonts
                        .label(cv, fp::t().heading, &t.title, 94., 546., fp::g().ink_1);
                    self.fonts
                        .label(cv, fp::t().fine, &t.station, 94., 572., fp::g().ink_2);
                    cv.reset_clip();
                    for (v, y, st) in [
                        (s.pos_ms, 550., fp::t().data),
                        (t.duration_ms, 570., fp::t().fine),
                    ] {
                        let label = time(v);
                        let width = self.fonts.width(st, &label);
                        self.fonts.label(cv, st, &label, 332. - width, y, fp::g().ink_2)
                    }
                    self.scale(cv, s, t);
                } else {
                    self.fonts
                        .label(cv, fp::t().heading, "Choose a track", 24., 260., fp::g().ink_2)
                }
                key(cv, 12., 655., 81., 81., "previous", fp::b().key);
                key(
                    cv,
                    97.,
                    655.,
                    166.,
                    81.,
                    if s.is_playing { "pause" } else { "play" },
                    fp::g().strong,
                );
                key(cv, 267., 655., 81., 81., "next", fp::b().key);
                fp::plate(cv, fp::bounds(12., 740., 336., 48.), fp::b().key);
                let percent = (s.volume.min(15) * 100 + 7) / 15;
                let fraction = percent as f32 / 100.;
                cv.set_clip(fp::bounds(12., 740., 336. * fraction, 48.));
                fp::plate(cv, fp::bounds(12., 740., 336., 48.), fp::g().level);
                cv.reset_clip();
                self.fonts
                    .label(cv, fp::t().title, &format!("{percent}%"), 24., 750., fp::g().ink_1);
                fp::icon(cv, "volume", 309., 754., 20., fp::g().ink_1)
            }
            View::Generate => {}
        }
        fp::home_indicator(cv)
    }
    fn scale(&self, cv: &mut Canvas, s: &UiState, t: &Track) {
        fp::plate(cv, fp::bounds(12., 603., 336., 48.), fp::g().recess);
        let at = s.pos_ms as f32 / 1000.;
        for sec in
            ((at - 21.).max(0.) as u32)..=((at + 21.) as u32).min((t.duration_ms / 1000) as u32)
        {
            let x = 180. + (sec as f32 - at) * 8.;
            let h = if sec % 15 == 0 {
                14.
            } else if sec % 5 == 0 {
                9.
            } else {
                5.
            };
            cv.fill(
                fp::bounds(x, 611., 1., h),
                if sec as f32 <= at { fp::g().ink_1 } else { fp::g().level },
            );
            if sec % 15 == 0 {
                let q = time(sec as u64 * 1000);
                self.fonts.label(
                    cv,
                    fp::t().fine,
                    &q,
                    x - self.fonts.width(fp::t().fine, &q) / 2.,
                    630.,
                    fp::g().ink_2,
                )
            }
        }
        cv.fill(fp::bounds(179., 603., 2., 48.), fp::g().accent)
    }
    pub fn playback_frame(&mut self, cv: &mut Canvas, s: &UiState, screen: &mut violet::Screen) {
        if let Some(t) = s.current_track {
            let grille = fp::bounds(45., 176., 270., 270.);
            cv.fill(grille, fp::g().chassis);
            self.grille(cv, t, s, 45.6, 177., 268.8, 21, fp::g().ink_1);
            let clock = fp::bounds(285., 546., 48., 22.);
            cv.fill(clock, fp::b().key);
            let elapsed = time(s.pos_ms);
            self.fonts.label(
                cv,
                fp::t().data,
                &elapsed,
                332. - self.fonts.width(fp::t().data, &elapsed),
                550.,
                fp::g().ink_2,
            );
            self.scale(cv, s, t);
            screen.show(cv, grille);
            screen.show(cv, clock.union(fp::bounds(12., 603., 336., 48.)));
        }
    }
    fn mini(&self, cv: &mut Canvas, s: &UiState, y: f32) {
        if let Some(t) = s.current_track {
            fp::plate(cv, fp::bounds(12., y, 336., 64.), fp::b().key);
            fp::icon(cv, "wave", 28., y + 20., 24., fp::g().ink_2);
            self.fonts
                .label(cv, fp::t().label, &t.title, 68., y + 12., fp::g().ink_1);
            self.fonts
                .label(cv, fp::t().fine, &t.station, 68., y + 32., fp::g().ink_2);
            key(
                cv,
                292.,
                y + 8.,
                48.,
                48.,
                if s.is_playing { "pause" } else { "play" },
                fp::g().strong,
            )
        }
    }
}
fn key(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, icon: &str, fill: u32) {
    fp::plate(cv, fp::bounds(x, y, w, h), fill);
    let size = if h > 64. { 32. } else { 16. };
    fp::icon(
        cv,
        icon,
        x + (w - size) / 2.,
        y + (h - size) / 2.,
        size,
        if fill == fp::g().strong {
            fp::g().on_strong
        } else {
            fp::g().ink_1
        },
    )
}
