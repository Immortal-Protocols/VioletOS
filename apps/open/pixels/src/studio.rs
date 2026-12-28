//! Icons in the phone's own look (Studio), made of the parts every application has (violet::faceplate::kit).
//!
//! - **The applications**: how many wear a picture of yours as the figure, then each with the picture it has now. A touch opens it on the board; the key at the foot opens an empty one.
//! - **The board**: sixteen by sixteen dots one draws on with a finger, what can be done with them under it, and at the foot the key that gives the picture to its application.
//! - **Whose is it?** A new picture belongs to nobody yet: the applications come, under the picture, and the one that is touched has it. (That was a sheet with all of them on it, which would
//!   not have fitted any more once there were thirty.)
//!
//! There are no words for Violet here: a picture she draws has no way back to the board yet (the head of main.rs), so the field only looked as if it worked.
use super::*;
use violet::{
    faceplate::{kit, studio as st, touch::Pressed},
    shop::parts::{self as p, Look, Says},
    top,
};

pub fn on() -> bool {
    st::on()
}

const GROUP_TOP: f32 = st::FIGURE_END;
const ROWS_TOP: f32 = GROUP_TOP + kit::UNDER_NAME;
const STEP: f32 = st::LINE_H + st::GAP;
pub const FOOT: f32 = kit::FOOT_KEY[1];
const PAGE_END: f32 = 24.0;
/// The picture of a row, and its name beside it.
const PIC: f32 = 32.0;
const NAME: f32 = st::COLUMN + PIC + st::BESIDE;
/// The picture that wants an application, where the figure stands.
const NEW_PIC: f32 = 64.0;
/// The board: as wide as a tile, its dots 20 apart, 12 inside it.
const BOARD_TOP: f32 = 160.0;
const BOARD_IN: f32 = 12.0;
const TOOLS_TOP: f32 = BOARD_TOP + kit::W + st::UNDER;
const TOOLS: [(Hit, &str); 4] = [(Hit::Undo, "Undo"), (Hit::Mirror, "Mirror"), (Hit::Clear, "Clear"), (Hit::System, "Original")];

pub fn builder() -> Builder {
    Builder { side: kit::W, left: st::EDGE, top: BOARD_TOP, pad: BOARD_IN, key_row: TOOLS_TOP, use_y: FOOT, use_h: st::KEY_H }
}
pub fn row_y(i: usize, off: f32) -> f32 {
    ROWS_TOP + i as f32 * STEP - off
}
pub fn content(apps: usize) -> f32 {
    ROWS_TOP + apps as f32 * STEP - st::GAP + PAGE_END
}

impl Icons {
    /// How a key stands under the finger, as every key of the phone.
    fn stands(&self, hit: Hit) -> Pressed {
        if self.lies_under {
            return Pressed::default();
        }
        self.presses.of(self.id(hit), self.pressed == Some(hit))
    }
    /// The tools under the board: a new picture has no original.
    fn tools(e: &Editor) -> &'static [(Hit, &'static str)] {
        if e.app.is_some() { &TOOLS } else { &TOOLS[..3] }
    }
    fn tool_at(n: usize, all: usize) -> [f32; 3] {
        let w = (kit::FOOT_KEY[2] - (all as f32 - 1.0) * st::KEYS_APART) / all as f32;
        [kit::FOOT_KEY[0] + n as f32 * (w + st::KEYS_APART), TOOLS_TOP, w]
    }
    /// The picture an application has now.
    fn worn(app: &App) -> [u16; 16] {
        look().own_icon(&app.id).copied().unwrap_or_else(|| system_picture(app))
    }
    pub fn s_enabled(&self, hit: Hit) -> bool {
        let Some(e) = &self.editor else { return true };
        let app = e.app.and_then(|i| self.apps.get(i));
        match hit {
            Hit::Undo => !e.history.is_empty(),
            Hit::Clear => e.grid.any(),
            Hit::System => e.grid.rows() != e.system,
            // (what it has already it need not be given)
            Hit::Use => e.grid.any() && app.is_none_or(|a| Self::worn(a) != e.grid.rows()),
            _ => true,
        }
    }

    /// A new picture is done: the builder goes, and the applications under it ask whose it is.
    pub fn s_whose(&mut self) {
        let Some(e) = &self.editor else { return };
        self.whose = Some(Whose { grid: e.grid, history: e.history.clone(), mirror: e.mirror });
        self.scroll.set(0.0);
        self.asof += 1;
        self.close();
    }
    /// Back to the board with it.
    pub fn s_draws_on(&mut self) {
        let Some(w) = self.whose.take() else { return };
        self.asof += 1;
        self.open(None, "");
        if let Some(e) = &mut self.editor {
            (e.grid, e.history, e.mirror) = (w.grid, w.history, w.mirror);
            e.shown = e.grid.0.iter().map(|on| Motion::at(if *on { 1.0 } else { POINT })).collect();
        }
    }
    pub fn s_said(&self, app: &App, same: bool) {
        top::say("icons", &top::Say::note(&app.name, if same { "Has its own picture again" } else { "Has your picture" }).sign(&format!("app:{}", app.id)));
    }

    pub fn s_hit(&self, x: f32, y: f32) -> Option<Hit> {
        if self.editing() {
            let e = self.editor.as_ref()?;
            if kit::head_hit(kit::KEY_LEFT, x, y) {
                return Some(Hit::Back);
            }
            let tools = Self::tools(e);
            if let Some(n) = (0..tools.len()).find(|n| kit::on_key(Self::tool_at(*n, tools.len()), x, y)) {
                return Some(tools[n].0);
            }
            return kit::on_key(kit::FOOT_KEY, x, y).then_some(Hit::Use);
        }
        if kit::on_key(kit::FOOT_KEY, x, y) {
            return Some(Hit::Create);
        }
        let off = fp::snap(self.scroll.offset());
        ((st::EDGE..kit::RIGHT).contains(&x) && y < FOOT - st::GAP).then(|| (0..self.apps.len()).find(|i| (row_y(*i, off)..row_y(*i, off) + st::LINE_H).contains(&y)).map(Hit::Row)).flatten()
    }

    pub fn s_list(&self, cv: &mut Canvas) {
        cv.in_the_dark(look::exchanged());
        let f = &self.f;
        // (at the list's offset on whole device pixels, its words moved with it)
        let off = fp::snap(self.scroll.offset());
        let soft = fp::edges::Page::new().head(fp::edges::TIME, off).foot(FOOT, self.reach() - off).under(cv);
        st::page(cv);
        let seen = cv.clip();
        cv.shifted(-fp::px(off), |cv| {
            kit::name(cv, f, "Icons", 0.0, st::NAME_TOP - off);
            if let Some(w) = &self.whose {
                // (the board itself, small: what one drew, not how the look wears it)
                board(cv, [180.0 - NEW_PIC / 2.0, st::BELOW - off, NEW_PIC], |i| w.grid.0[i].then_some(1.0));
                p::mid(cv, f, p::body(), "Touch the application it is for", 180.0, st::BELOW + 68.0 - off, p::SOFT);
            } else {
                let n = self.apps.iter().filter(|a| look().own_icon(&a.id).is_some()).count();
                kit::figure(cv, f, [&n.to_string(), ""], if n == 1 { "application has your picture" } else { "applications have your picture" }, 0.0, st::BELOW - off);
            }
            kit::group(cv, f, "Applications", 0.0, GROUP_TOP - off);
            for (i, app) in self.apps.iter().enumerate() {
                let place = [st::EDGE, row_y(i, off), kit::W, st::LINE_H];
                if !fp::bounds(place[0], place[1], place[2], place[3]).touches(seen) {
                    continue;
                }
                kit::tile(cv, place, st::pressed_fill(st::TILE, st::PRESSED, self.stands(Hit::Row(i)).tone));
                // (the sign it has everywhere: one that somebody made may have only its letter)
                fp::initial::draws_itself(cv, &p::of_app(&app.id, &app.name), st::COLUMN, place[1] + (st::LINE_H - PIC) / 2.0, PIC, f32::INFINITY, p::INK);
                let mine = look().own_icon(&app.id).is_some();
                if mine {
                    f.label_end(cv, p::body(), "Yours", kit::LINE_END, place[1] + 22.0, p::SOFT_TILE);
                }
                let room = kit::LINE_END - NAME - if mine { f.width(p::body(), "Yours") + st::BESIDE } else { 0.0 };
                kit::lines(cv, f, [place[1], st::LINE_H], NAME, room, &[(&app.name, p::INK)]);
            }
        });
        soft.lay(cv);
        let stands = self.stands(Hit::Create);
        if self.whose.is_some() {
            p::key(cv, f, kit::FOOT_KEY, st::FOOT_CORNER, &Says::word("Draw on"), Look::LIGHT, stands, 0.0);
        } else {
            kit::key(cv, f, kit::FOOT_KEY, "Draw a new one", Look::DARK, stands, |cv, x, y, side, ink| fp::icon(cv, "plus", x, y, side, ink));
        }
    }

    pub fn s_editor(&self, cv: &mut Canvas, e: &Editor) {
        cv.in_the_dark(look::exchanged());
        let f = &self.f;
        let app = e.app.and_then(|i| self.apps.get(i));
        st::page(cv);
        kit::name_and_line(cv, f, app.map_or("New picture", |a| a.name.as_str()), "Draw with a finger", st::NAME_TOP);
        kit::head_key(cv, kit::KEY_LEFT, "left", self.stands(Hit::Back));
        kit::tile(cv, [st::EDGE, BOARD_TOP, kit::W, kit::W], st::TILE);
        board(cv, [st::EDGE + BOARD_IN, BOARD_TOP + BOARD_IN, kit::W - 2.0 * BOARD_IN], |i| Some(e.shown[i].value));
        let tools = Self::tools(e);
        for (n, (hit, word)) in tools.iter().enumerate() {
            let look = match (self.s_enabled(*hit), hit) {
                (false, _) => Look::OFF,
                (_, Hit::Mirror) if e.mirror => Look::DARK,
                _ => Look::LIGHT,
            };
            p::key(cv, f, Self::tool_at(n, tools.len()), st::POP_KEY_CORNER, &Says::word(*word), look, self.stands(*hit), 0.0);
        }
        let word = app.map_or("Use it for an application".to_string(), |a| format!("Use it for {}", a.name));
        let look = if self.s_enabled(Hit::Use) { Look::DARK } else { Look::OFF };
        p::key(cv, f, kit::FOOT_KEY, st::FOOT_CORNER, &Says::word(p::short(f, &word, kit::FOOT_KEY[2] - 2.0 * st::IN)), look, self.stands(Hit::Use), 0.0);
    }
}

/// Sixteen by sixteen dots in a box `side` across at (x, y): how large each is, of a lit one (None: it is not drawn).
fn board(cv: &mut Canvas, [x, y, side]: [f32; 3], lit: impl Fn(usize) -> Option<f32>) {
    let place = side / N as f32;
    for i in 0..N * N {
        let Some(k) = lit(i).map(|k| k.clamp(0.0, 1.2)) else { continue };
        let alpha = (FAINT + (1.0 - FAINT) * ((k - POINT) / (1.0 - POINT))).clamp(FAINT, 1.0);
        let at = |n: usize| (n as f32 + 0.5) * place;
        disc(cv, (x + at(i % N)) * fp::SCALE, (y + at(i / N)) * fp::SCALE, place * DOT * k / 2.0 * fp::SCALE, p::INK, alpha);
    }
}
