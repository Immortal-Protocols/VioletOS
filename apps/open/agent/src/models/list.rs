//! Scrollable model list for local phone chat and paired Mac services.
use super::*;
const X: f32 = 60.;
const W: f32 = 234.;
const ROW: f32 = 56.;
const SLIDER: f32 = 48.;
const PAD: f32 = 8.;
type Selection = (String, Option<String>, Option<String>);
struct Entry<'a> {
    service: &'a ModelOption,
    model: Option<&'a Model>,
    selected: bool,
}
impl Entry<'_> {
    fn slider(&self) -> bool {
        self.selected && self.model.is_some_and(|m| m.usable && m.levels.len() > 1)
    }
    fn height(&self) -> f32 {
        ROW + if self.slider() { SLIDER } else { 0. }
    }
}
impl ModelPicker {
    pub(super) fn detailed(&self) -> bool {
        self.options.iter().any(|o| !o.models.is_empty())
    }
    fn rows(&self) -> Vec<Entry<'_>> {
        let mut rows = vec![];
        for service in &self.options {
            if service.id == "mac" || (service.id == "phone" && self.selected.as_deref() != Some("phone")) {
                continue;
            }
            let current = self.selected.as_ref() == Some(&service.id);
            if service.models.is_empty() || !service.available {
                rows.push(Entry {
                    service,
                    model: None,
                    selected: current,
                });
            } else {
                for model in &service.models {
                    rows.push(Entry {
                        service,
                        model: Some(model),
                        selected: current && service.model.as_ref() == Some(&model.id),
                    });
                }
            }
        }
        rows
    }
    pub(super) fn caption(&self) -> String {
        let Some(id) = self.selected.as_deref() else {
            return if self.models_include_phone() && !self.ready { "Offline" } else { "Model" }.into();
        };
        let name = self.options.iter().find(|o| o.id == id)
            .and_then(|o| o.models.iter().find(|m| Some(&m.id) == o.model.as_ref()))
            .map(|m| m.name.as_str())
            .unwrap_or_else(|| if id == "phone" { "ChatGPT" } else { label(id) });
        match id {
            "codex" | "phone" => name.trim_start_matches("GPT-"),
            "claude" => name.trim_start_matches("Claude "),
            _ => name,
        }.into()
    }
    fn device_header(&self) -> f32 {
        if self.models_include_phone() { 84. } else { 0. }
    }
    fn geometry(&self, y: f32) -> (f32, f32, f32) {
        let total: f32 = self.rows().iter().map(Entry::height).sum();
        let bottom = y - 8.;
        let view = total.min((bottom - 68. - 2. * PAD - self.device_header()).clamp(0., 640.));
        (bottom - view - PAD, view, total - view)
    }
    pub(super) fn center_selection(&mut self, y: f32) {
        let (_, height, max) = self.geometry(y);
        let before: f32 = self
            .rows()
            .iter()
            .take_while(|r| !r.selected)
            .map(Entry::height)
            .sum();
        self.offset = (before + ROW - height / 2.).clamp(0., max);
    }
    pub(crate) fn begin_drag(&mut self, y: f32) -> bool {
        if !self.open || !self.detailed() {
            return false;
        }
        self.drag = Some((y, self.offset));
        true
    }
    pub(crate) fn drag_to(&mut self, y: f32, tools: f32) -> bool {
        let Some((origin, start)) = self.drag else {
            return false;
        };
        self.offset = (start + origin - y).clamp(0., self.geometry(tools).2);
        true
    }
    pub(crate) fn end_drag(&mut self) {
        self.drag = None;
    }
    pub(super) fn at(&self, x: f32, y: f32, tools: f32) -> Option<Selection> {
        let (top, h, max) = self.geometry(tools);
        if self.models_include_phone() && (X+8. .. X+W-8.).contains(&x)
            && (top-84. ..top-36.).contains(&y) {
            let phone = x < X + W/2.;
            if phone == (self.selected.as_deref() == Some("phone")) { return None; }
            return Some((if phone { "phone" } else { "mac" }.into(), None, None));
        }
        if !(X..X + W).contains(&x) || !(top..top + h).contains(&y) {
            return None;
        }
        let mut pos = y - top + self.offset.min(max);
        for r in self.rows() {
            if pos < r.height() {
                let m = r.model;
                let chosen = if pos >= ROW {
                    let levels = &m?.levels;
                    let part = ((x - X - 12.) / (W - 24.)).clamp(0., 0.99999);
                    Some(levels[(part * levels.len() as f32) as usize].clone())
                } else if r.selected {
                    return None;
                } else {
                    None
                };
                return Some((r.service.id.clone(), m.map(|v| v.id.clone()), chosen));
            }
            pos -= r.height();
        }
        None
    }
    pub(super) fn paint_list(&self, cv: &mut violet::Canvas, f: &fp::Typography, tools: f32) {
        let (top, h, max) = self.geometry(tools);
        let (ink, dim, plate) = (0xffececec, 0xff999999, 0xff1c1c1c);
        cv.round_rect(
            fp::bounds(X, top - PAD - self.device_header(), W, h + 2. * PAD + self.device_header()),
            26. * fp::SCALE,
            plate,
        );
        if self.models_include_phone() {
            let phone = self.selected.as_deref() == Some("phone");
            let y = top - 84.;
            let w = (W-16.) / 2.;
            fp::plate(cv, fp::bounds(X+8., y, W-16., 46.), 0xff101010);
            for (i, label) in ["Phone", "Mac"].into_iter().enumerate() {
                let x = X + 8. + i as f32 * w;
                let selected = (i == 0) == phone;
                if selected { fp::plate(cv, fp::bounds(x+3.,y+3.,w-6.,40.),0xff38383b); }
                f.label_mid(cv,fp::t().label,label,x,x+w,y+12.,if selected { ink } else { dim });
            }
            let hint = if !self.ready { "Mac offline · Use Phone" } else { "Each has its own chat" };
            f.label_mid(cv,fp::t().caption,hint,X,X+W,top-26.,dim);
        }
        cv.set_clip(fp::bounds(X, top, W, h));
        let mut y = top - self.offset.min(max);
        for r in self.rows() {
            if y >= top + h {
                break;
            }
            if y + r.height() <= top {
                y += r.height();
                continue;
            }
            let can = r.service.available && r.model.is_none_or(|m| m.usable);
            let provider = if r.service.id=="codex" && self.models_include_phone() {"ChatGPT · Mac"} else {label(&r.service.id)};
            let title = r.model.map_or(provider, |m| m.name.as_str());
            let subtitle = if !can {
                if r.service.reason.is_empty() {
                    "Unavailable"
                } else {
                    &r.service.reason
                }
            } else if r.service.id == "phone" && r.model.is_none() {
                if r.selected { "Loading models…" } else { "Switch to phone" }
            } else if r.model.is_none() && r.service.id == "account" {
                "Manage sign-in"
            } else if r.service.id == "local" {
                "On your Mac"
            } else {
                provider
            };
            let style = fp::t().caption;
            f.label(
                cv,
                style,
                &f.fit(style, title, W - 64.),
                X + 24.,
                y + 8.,
                if can { ink } else { dim },
            );
            f.label(
                cv,
                style,
                &f.fit(style, subtitle, W - 48.),
                X + 24.,
                y + 28.,
                dim,
            );
            if r.selected {
                fp::icon(cv, "check", X + W - 40., y + 20., 12., ink);
            }
            if r.slider() {
                let levels = &r.model.unwrap().levels;
                let width = W - 24.;
                let v = y + ROW + 6.;
                fp::plate(cv, fp::bounds(X + 12., v, width, 36.), 0xff303030);
                let step = width / levels.len() as f32;
                if let Some(i) = levels
                    .iter()
                    .position(|l| Some(l) == r.service.level.as_ref())
                {
                    let used = (i + 1) as f32 * step;
                    fp::plate(cv, fp::bounds(X + 12., v, used, 36.), 0xffffffff);
                    for j in i + 1..levels.len() {
                        cv.circle(
                            (X + 12. + (j as f32 + 0.5) * step) * fp::SCALE,
                            (v + 18.) * fp::SCALE,
                            2. * fp::SCALE,
                            dim,
                        );
                    }
                    f.label(cv, style, &level(&levels[i]), X + 20., v + 9., 0xff000000);
                } else {
                    f.label(cv, style, "Thinking", X + 22., v + 9., ink);
                }
            }
            y += r.height();
        }
        cv.reset_clip();
        if !self.error.is_empty() {
            f.label(
                cv,
                fp::t().caption,
                &f.fit(fp::t().caption, &self.error, 320.),
                20.,
                top - 32. - self.device_header(),
                ink,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn paired() -> ModelPicker {
        let mut p = ModelPicker::new();
        let choices = json!({"selected":"codex","revision":"r1","sequence":5,"options":[{"id":"local","available":true},{"id":"codex","available":true,"models":[{"id":"gpt-a","name":"GPT-A","levels":["low","high"]},{"id":"retired","usable":false}],"model":"gpt-a","level":"low"}]});
        assert!(p.receive(&choices));
        p
    }
    #[test]
    fn level_tap_waits_for_mac_without_changing_the_current_choice() {
        let mut p = paired();
        let top = p.geometry(500.).0;
        let (id, m, l) = p.at(X + W - 20., top + ROW * 2. + 20., 500.).unwrap();
        let packet = p
            .choose_detail(&id, m.as_deref(), l.as_deref(), Instant::now())
            .unwrap();
        assert_eq!(packet["level"], "high");
        assert_eq!(packet["model"], "gpt-a");
        assert_eq!(packet["revision"], "r1");
        assert_eq!(p.caption(), "A");
        assert!(p.pending());
    }
    #[test]
    fn unavailable_and_unsupported_choices_cannot_be_sent() {
        let mut p = paired();
        assert!(p
            .choose_detail("codex", Some("retired"), None, Instant::now())
            .is_err());
        assert!(p
            .choose_detail("codex", Some("gpt-a"), Some("max"), Instant::now())
            .is_err());
        assert!(!p.pending());
        p.disconnected();
        assert!(!p.detailed());
    }
}
