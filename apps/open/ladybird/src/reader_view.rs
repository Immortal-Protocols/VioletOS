//! Faceplate-styled Reader Mode view powered by `@engine`'s `reader::extract`.
//! Automatically adapts to Elfenbein (light) and Night (dark) themes via
//! `fp::g()` / `fp::b()` / `fp::t()`, supports decoded images and clickable links.
use crate::image::{self, ImageCache};
use crate::reader::Block;
use crate::tabs::ReaderArticle;
use crate::url::Url;
use violet::faceplate::{
    self as fp,
    parts::{self, W},
    tokens::{layout, size, space},
    Style, Typography,
};
use violet::{Canvas, Rect};

const READER_MARGIN: f32 = 20.0;
const READER_W: f32 = W - 2.0 * READER_MARGIN;

pub struct ReaderDrawResult {
    pub height: f32,
    pub links: Vec<(Rect, String)>,
}

/// Draw the Faceplate Reader Mode article inside `view_top..view_bottom` scrolled by `scroll`.
/// Returns total logical content height and clickable link rects (in device pixels).
#[allow(clippy::too_many_arguments)]
pub fn draw(
    cv: &mut Canvas,
    fonts: &Typography,
    ra: &ReaderArticle,
    base_url: Option<&Url>,
    images: &ImageCache,
    view_top: f32,
    view_bottom: f32,
    scroll: f32,
) -> ReaderDrawResult {
    let g = fp::g();
    let b = fp::b();
    let t = fp::t();
    let article = &ra.article;

    let clip = cv.clip();
    let vp_rect = fp::bounds(0.0, view_top, W, view_bottom - view_top);
    cv.set_clip(clip.intersect(vp_rect));
    cv.fill(vp_rect, g.chassis);

    let snapped = fp::snap(scroll);
    let shift_dy = -fp::px(snapped);
    let origin_y = view_top + space::S20;
    let mut y = origin_y - snapped;
    let mut links = Vec::new();

    // Reader eyebrow badge
    cv.shifted(shift_dy, |cv| {
        let eyebrow = format!("READER · {}", ra.host.to_uppercase());
        fonts.label(cv, t.stamp, &eyebrow, READER_MARGIN, y, b.accent);
    });
    y += t.stamp.line + space::S8;

    // Article title
    let title_style = Style { line: t.title.line + 4.0, ..t.title };
    let title_lines = parts::wrap(fonts, title_style, &article.title, READER_W);
    for line in &title_lines {
        if y + title_style.line > view_top && y < view_bottom {
            cv.shifted(shift_dy, |cv| {
                fonts.label(cv, title_style, line, READER_MARGIN, y, g.ink_1);
            });
        }
        y += title_style.line;
    }

    if let Some(by) = &article.byline {
        y += space::S8;
        if y + t.caption.line > view_top && y < view_bottom {
            cv.shifted(shift_dy, |cv| {
                parts::clip(cv, fonts, t.caption, by, READER_MARGIN, y, READER_W, g.ink_2);
            });
        }
        y += t.caption.line;
    }

    y += space::S16;
    if y > view_top && y < view_bottom {
        parts::hairline(cv, READER_MARGIN, y, READER_W, g);
    }
    y += space::S16;

    let body_style = Style { size: t.body.size + 1.0, line: t.body.line + 5.0, ..t.body };
    let h2_style = Style { size: t.heading.size + 1.0, line: t.heading.line + 4.0, weight: 500, ..t.heading };
    let h3_style = Style { weight: 500, ..t.body };

    for block in &article.blocks {
        match block {
            Block::Heading(level, text) => {
                if *level == 1
                    && (text.eq_ignore_ascii_case(&article.title)
                        || article.title.to_ascii_lowercase().starts_with(&text.to_ascii_lowercase()))
                {
                    continue;
                }
                y += space::S12;
                let st = if *level <= 2 { h2_style } else { h3_style };
                let lines = parts::wrap(fonts, st, text, READER_W);
                for line in &lines {
                    if y + st.line > view_top && y < view_bottom {
                        cv.shifted(shift_dy, |cv| {
                            fonts.label(cv, st, line, READER_MARGIN, y, g.ink_1);
                        });
                    }
                    y += st.line;
                }
                y += space::S8;
            }
            Block::Paragraph(text) => {
                let lines = parts::wrap(fonts, body_style, text, READER_W);
                for line in &lines {
                    if y + body_style.line > view_top && y < view_bottom {
                        cv.shifted(shift_dy, |cv| {
                            fonts.label(cv, body_style, line, READER_MARGIN, y, g.ink_1);
                        });
                    }
                    y += body_style.line;
                }
                y += space::S12;
            }
            Block::Quote(text) => {
                let q_w = READER_W - space::S16;
                let lines = parts::wrap(fonts, body_style, text, q_w);
                let h = lines.len() as f32 * body_style.line;
                if y + h > view_top && y < view_bottom {
                    cv.fill(fp::bounds(READER_MARGIN, y + 2.0, size::STROKE_BOLD, (h - 4.0).max(4.0)), b.accent);
                    cv.shifted(shift_dy, |cv| {
                        for (i, line) in lines.iter().enumerate() {
                            fonts.label(cv, body_style, line, READER_MARGIN + space::S16, y + i as f32 * body_style.line, g.ink_2);
                        }
                    });
                }
                y += h + space::S12;
            }
            Block::Code(text) => {
                let code_w = READER_W - 2.0 * layout::PAD;
                let lines = parts::wrap(fonts, t.data, text, code_w);
                let box_h = lines.len().max(1) as f32 * t.data.line + 2.0 * layout::PAD;
                if y + box_h > view_top && y < view_bottom {
                    fp::plate(cv, fp::bounds(READER_MARGIN, y, READER_W, box_h), b.key);
                    cv.shifted(shift_dy, |cv| {
                        for (i, line) in lines.iter().enumerate() {
                            fonts.label(cv, t.data, line, READER_MARGIN + layout::PAD, y + layout::PAD + i as f32 * t.data.line, b.ink_1);
                        }
                    });
                }
                y += box_h + space::S12;
            }
            Block::ListItem(text) => {
                let item_w = READER_W - space::S16;
                let lines = parts::wrap(fonts, body_style, text, item_w);
                let h = lines.len() as f32 * body_style.line;
                if y + h > view_top && y < view_bottom {
                    cv.circle(
                        (READER_MARGIN + 4.0) * fp::SCALE,
                        (y + body_style.line / 2.0) * fp::SCALE,
                        2.5 * fp::SCALE,
                        b.accent,
                    );
                    cv.shifted(shift_dy, |cv| {
                        for (i, line) in lines.iter().enumerate() {
                            fonts.label(cv, body_style, line, READER_MARGIN + space::S16, y + i as f32 * body_style.line, g.ink_1);
                        }
                    });
                }
                y += h + space::S8;
            }
            Block::Image { src, alt } => {
                let resolved = base_url.and_then(|u| u.join(src)).map(|u| u.document());
                let cached = resolved.as_deref().and_then(|k| images.peek(k)).or_else(|| images.peek(src));
                if let Some(img) = cached {
                    let scale = (READER_W / (img.width.max(1) as f32 / fp::SCALE)).min(1.0);
                    let dw = ((img.width as f32 / fp::SCALE) * scale).clamp(48.0, READER_W);
                    let dh = ((img.height as f32 / fp::SCALE) * scale).clamp(32.0, 260.0);
                    if y + dh > view_top && y < view_bottom {
                        let dst = fp::bounds(READER_MARGIN, y, dw, dh);
                        image::blit(cv, img, dst);
                    }
                    y += dh + space::S4;
                    if !alt.is_empty() {
                        let lines = parts::wrap(fonts, t.micro, alt, READER_W);
                        for line in lines.iter().take(2) {
                            if y + t.micro.line > view_top && y < view_bottom {
                                cv.shifted(shift_dy, |cv| {
                                    fonts.label(cv, t.micro, line, READER_MARGIN, y, g.ink_3);
                                });
                            }
                            y += t.micro.line;
                        }
                    }
                    y += space::S12;
                } else if !alt.is_empty() {
                    let lines = parts::wrap(fonts, t.caption, alt, READER_W - 2.0 * layout::PAD);
                    let bh = lines.len().min(2) as f32 * t.caption.line + 2.0 * space::S8;
                    if y + bh > view_top && y < view_bottom {
                        fp::plate(cv, fp::bounds(READER_MARGIN, y, READER_W, bh), b.key);
                        cv.shifted(shift_dy, |cv| {
                            for (i, line) in lines.iter().take(2).enumerate() {
                                fonts.label(cv, t.caption, line, READER_MARGIN + layout::PAD, y + space::S8 + i as f32 * t.caption.line, b.ink_2);
                            }
                        });
                    }
                    y += bh + space::S12;
                }
            }
            Block::Link { text, href } => {
                let lines = parts::wrap(fonts, body_style, text, READER_W);
                let h = lines.len() as f32 * body_style.line;
                if y + h > view_top && y < view_bottom {
                    cv.shifted(shift_dy, |cv| {
                        for (i, line) in lines.iter().enumerate() {
                            fonts.label(cv, body_style, line, READER_MARGIN, y + i as f32 * body_style.line, b.link);
                        }
                    });
                    links.push((fp::bounds(READER_MARGIN, y, READER_W, h).intersect(vp_rect), href.clone()));
                }
                y += h + space::S8;
            }
        }
    }

    y += space::S32;
    cv.set_clip(clip);
    ReaderDrawResult {
        height: (y + snapped - origin_y).max(0.0),
        links,
    }
}
