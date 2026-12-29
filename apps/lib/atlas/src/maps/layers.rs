//! Map layers in paint order. Geometry and names share the tray clip.
use super::*;
impl Maps {
    /// Lay the tiles straight into the app surface. An intermediate map would
    /// copy another 720 × 1520 pixels for every movement on the handset.
    pub(super) fn lay_ground(&mut self, cv: &mut Canvas, cam: &Camera, tones: &Tones) {
        measure!(BASEMAP, self.base(cv, cam, tones));
        measure!(LABELS, self.labels(cv, cam, tones));
    }

    pub(super) fn base(&mut self, cv: &mut Canvas, cam: &Camera, tones: &Tones) {
        if !self.online.showing && self.tiles.is_none() && !self.ground.is_empty() {
            if let Some(region) = self.loaded {
                self.tiles = Cache::new(&self.ground, tones, cam, region);
            }
        }
        let destination = self
            .flight
            .map(|f| f.raster(self.frame.unwrap_or_else(Instant::now)))
            .or_else(|| self.destination());
        if let Some(tiles) = &mut self.tiles {
            tiles.aim(destination);
            if self.flight.is_none_or(|f| destination == Some(f.end)) {
                tiles.release_departure();
            }
        }
        if !self
            .tiles
            .as_mut()
            .is_some_and(|tiles| tiles.show(cv, cam, self.frame.unwrap_or_else(Instant::now)))
        {
            ground::paint(cv, &self.ground, cam, tones);
        }
    }

    pub(super) fn labels(&mut self, cv: &mut Canvas, cam: &Camera, tones: &Tones) {
        // what has its room already: you, and every marker and disc (each keeps 42 by 42 free)
        let mut taken: Taken = Vec::new();
        if self.fix.is_some() {
            let (ux, uy) = cam.to_px(self.you.0, self.you.1);
            taken.push([ux, uy, 30.0, 30.0]);
        }
        for seen in &self.seen {
            taken.push([seen.x, seen.y, 42.0, 42.0]);
        }
        let streets = if self.online.showing {
            &self.online.streets
        } else {
            &self.ground
        };
        let still = self.still_online();
        let now = self.frame.unwrap_or_else(Instant::now);
        self.street_fade.begin();
        ground::names(
            cv,
            &self.fonts,
            ground::Names {
                streets,
                places: &self.names,
            },
            cam,
            tones,
            &mut taken,
            |name| {
                if self.online.showing {
                    self.street_fade.opacity(name, now, still)
                } else {
                    1.0
                }
            },
        );
        self.street_fade.finish();
    }

    /// Only the visible snapshot is read. No I/O, scheduling or regrouping.
    pub(super) fn points(&self) -> Points<'_> {
        Points {
            seen: &self.seen,
            glides: &self.glides,
            sites: &self.sites,
            picked: self.picked,
            grown: self.grown.value(),
            fonts: &self.fonts,
        }
    }
}

pub(super) struct Points<'a> {
    seen: &'a [Seen],
    glides: &'a Glides,
    sites: &'a [Site],
    picked: Option<usize>,
    grown: f32,
    fonts: &'a Typography,
}
impl Points<'_> {
    pub(super) fn draw(&self, cv: &mut Canvas, cam: &Camera, tones: &Tones) {
        let f = self.fonts;
        let shown = ((cam.z - 0.03) / 0.03).clamp(0.0, 1.0) as f32;
        // A disc for several: round, grey, the number in it thin. It comes as its places go
        // into it; while discs glide into one another each part is drawn where it is, as one
        // shape, and the number waits until they have met.
        for seen in self.seen.iter().filter(|s| s.members.len() > 1) {
            let states: Vec<(f64, (f64, f64))> = seen
                .members
                .iter()
                .filter_map(|(site, _, _)| self.glides.get(site))
                .map(|glide| {
                    let (x, y) = cam.to_px(glide.x, glide.y);
                    (glide.gone, (f64::from(x), f64::from(y)))
                })
                .collect();
            if states.is_empty() {
                continue;
            }
            let disc = gather::disc(&states);
            let label = self.glides[&seen.members[0].0].label;
            let alpha = shown * disc.shown as f32 * label.opacity();
            if disc.apart < 0.5 {
                draw::disc(
                    cv,
                    disc.middle.0 as f32,
                    disc.middle.1 as f32,
                    disc.radius as f32,
                    tones.disc,
                    alpha,
                );
            } else {
                let mut at: Vec<(f32, f32)> = Vec::new();
                for p in &disc.at {
                    let p = (p.0 as f32, p.1 as f32);
                    if !at.iter().any(|o| (o.0 - p.0).hypot(o.1 - p.1) < 0.5) {
                        at.push(p);
                    }
                }
                draw::union(cv, &at, disc.radius as f32, tones.disc, alpha);
            }
            let mut number = |count, opacity| {
                let size = gather::figure_size(count);
                let figures = fp::Style {
                    size,
                    line: size,
                    ..fp::t().readout_sm
                };
                draw::print(
                    cv,
                    f,
                    figures,
                    &count.to_string(),
                    disc.middle.0 as f32,
                    disc.middle.1 as f32 + 0.5,
                    0.0,
                    tones.on_disc,
                    None,
                    alpha * disc.number as f32 * opacity,
                );
            };
            if let Some(old) = label.from.filter(|&n| n > 1) {
                number(old, 1. - label.weight);
                number(label.to, label.weight);
            } else {
                number(label.to, 1.);
            }
        }
        // A point: a round dark marker, large, and in it a small figure in dots. The chosen
        // one is larger, orange, lifted, and stands on a tail. One that is going into a disc,
        // or coming out of one, travels between its own place and the disc's.
        for (site, px, py) in self.seen.iter().flat_map(|s| s.members.iter()).rev() {
            let Some(glide) = self.glides.get(site) else {
                continue;
            };
            if glide.gone > 0.985 {
                continue;
            }
            let gone = glide.gone as f32;
            let (qx, qy) = cam.to_px(glide.x, glide.y);
            let (x, y) = (px + (qx - px) * gone, py + (qy - py) * gone);
            let on = self.picked == Some(*site);
            let t = if on { self.grown } else { 0.0 };
            let tone = if on {
                mix(tones.strong, tones.accent, t)
            } else {
                tones.strong
            };
            let side = (MARKER + 8.0 * t) * (1.0 - 0.3 * gone);
            let cy = y - 30.0 * t;
            let alpha = shown * (1.0 - gone) * glide.label.opacity();
            if t > 0.02 {
                let foot = cy + side / 2.0 - 2.0;
                cv.triangle(
                    [
                        [(x - 7.0 * t) * fp::SCALE, foot * fp::SCALE],
                        [x * fp::SCALE, y * fp::SCALE],
                        [(x + 7.0 * t) * fp::SCALE, foot * fp::SCALE],
                    ],
                    tone,
                );
            }
            draw::disc(cv, x, cy, side / 2.0, tone, alpha);
            let place = &self.sites[*site].place;
            let ink = if on {
                mix(tones.on_strong, tones.on_accent, t)
            } else {
                tones.on_strong
            };
            draw::figure(
                cv,
                place.figure(),
                x,
                cy,
                (PITCH + 0.3 * t) * (1.0 - 0.3 * gone),
                ink,
                alpha,
            );
            if gone < 0.02 && (on || cam.z > 1.4) {
                draw::print(
                    cv,
                    f,
                    fp::t().caption,
                    &place.label(),
                    x,
                    y + if on { 12.0 } else { 32.0 },
                    0.0,
                    tones.ink_1,
                    Some(tones.land),
                    alpha,
                );
            }
        }
    }
}

pub(super) fn location(cv: &mut Canvas, cam: &Camera, tones: &Tones, fix: Option<(f64, f64)>) {
    if let Some((x, y)) = fix {
        let (ux, uy) = cam.to_px(x, y);
        draw::disc(cv, ux, uy, 22.0, tones.accent, 0.22);
        draw::disc(cv, ux, uy, 6.0, tones.accent, 1.0);
    }
}
