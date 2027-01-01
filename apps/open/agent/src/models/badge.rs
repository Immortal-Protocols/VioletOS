use super::*;

// Monochrome 44px coverage masks from Simple Icons 13.21.0 (OpenAI and Claude).
impl ModelPicker {
    pub(super) fn draw_badge(
        &self,
        cv: &mut violet::Canvas,
        f: &fp::Typography,
        tools_y: f32,
        studio: bool,
        ink: u32,
        dim: u32,
        key: u32,
    ) {
        let (x, available) = Self::button(studio);
        let h = if studio { 44. } else { 38. };
        let mid = tools_y + h / 2.;
        let id = self.selected.as_deref();
        let device = if id == Some("phone") { "Phone" } else { "Mac" };
        let icon: Option<&[u8; 44 * 44]> = match id {
            Some("phone" | "codex") => Some(include_bytes!("openai.alpha")),
            Some("claude") => Some(include_bytes!("claude.alpha")),
            _ => None,
        };
        let name = if self.pending() {
            "Changing".into()
        } else {
            self.caption()
        };
        let offset = if icon.is_some() { 42. } else { 13. };
        let room = available - offset - 30.;
        let mut title = fp::Style {
            size: 14.,
            line: 16.,
            weight: 600,
            mono: false,
            tracking_em: -0.015,
            uppercase: false,
        };
        let subtitle = fp::Style {
            size: 11.5,
            line: 14.,
            weight: 400,
            tracking_em: 0.,
            ..title
        };
        while title.size > 11. && f.width(title, &name) > room {
            title.size -= 0.5;
        }
        let width =
            (offset + f.width(title, &name).max(f.width(subtitle, device)) + 30.).min(available);
        fp::plate(cv, fp::bounds(x, tools_y, width, h), key);
        if let Some(mask) = icon {
            for (row, line) in mask.chunks_exact(44).enumerate() {
                cv.blend_row(fp::px(x + 12.), fp::px(mid) - 22 + row as i32, line, ink);
            }
        }
        let shown = if f.width(title, &name) > room {
            let mut short = String::new();
            for word in name.split_whitespace() {
                let next = format!("{short} {word}");
                if f.width(title, next.trim()) > room {
                    break;
                }
                short = next.trim().to_string();
            }
            if short.is_empty() {
                label(id.unwrap_or_default()).to_owned()
            } else {
                short
            }
        } else {
            name
        };
        f.label(cv, title, &shown, x + offset, mid - 15., ink);
        f.label(cv, subtitle, device, x + offset, mid + 1., dim);
        fp::icon(cv, "chevron-down", x + width - 22., mid - 5.5, 11., dim);
    }
}
