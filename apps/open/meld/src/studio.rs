//! What stands round the vessel in the phone's own look (Studio), and the box at the end of a run, made of the parts every application has (violet::faceplate::kit). The vessel, its spheres and
//! the row of their kinds are the game's own.
use super::*;
use violet::{
    faceplate::{kit, studio as st, touch::Pressed},
    shop::parts::{self as p, Look, Says},
};

pub fn on() -> bool {
    st::on()
}

/// The points stand where every page has its name, larger; under them the best there was.
const POINTS_TOP: f32 = st::HEAD_TOP;
const BEST_TOP: f32 = POINTS_TOP + 40.0;

pub fn layout() -> Layout {
    let (x, _, w) = (kit::FOOT_KEY[0], 0.0, kit::FOOT_KEY[2]);
    let ladder = Frame { x, y: H - st::FOOT_BOTTOM - size::CONTROL_MD, w, h: size::CONTROL_MD };
    let top = st::BELOW + 2.0;
    Layout { head: POINTS_TOP, best: BEST_TOP, vessel: Frame { x, y: top, w, h: ladder.y - st::GAP - top }, ladder }
}

pub fn head(app: &App, cv: &mut Canvas, f: &Typography) {
    kit::steady(cv, f, p::thin(34.0, 40.0), &commas(app.run.shown.round() as u32), 180.0, POINTS_TOP, p::INK);
    let best = app.run.best.max(app.run.score);
    let says = if best == 0 { "Drop two of a kind onto each other".to_string() } else { format!("Your best is {}, {}", commas(best), game::name(app.run.best_tier.max(app.run.top))) };
    p::mid(cv, f, p::body(), &f.fit(p::body(), &says, kit::LINE_END - st::COLUMN), 180.0, BEST_TOP, p::SOFT);
}

// ---------------------------------------------------------------- the end of a run

/// The box: its name, the points and what they are, two keys.
const FIGURE_TOP: f32 = 28.0 + 22.0 + 20.0;
const KEYS_TOP: f32 = FIGURE_TOP + st::FIGURE_H + 24.0;
const BOX_H: f32 = KEYS_TOP + 2.0 * st::KEY_H + st::GAP + st::POP_IN;
/// So far below its place it is gone.
pub const TRAVEL: f32 = BOX_H + st::POP_IN;
const PLACE: [f32; 4] = [st::POP_IN, H - TRAVEL, 360.0 - 2.0 * st::POP_IN, BOX_H];

/// The box, Again, and the key that hands the game to Violet, `off` below their places.
pub fn parts(off: f32) -> (Frame, Frame, Frame) {
    let [x, y, w, h] = PLACE;
    let key = |n: f32| Frame { x: x + st::POP_IN, y: y + off + KEYS_TOP + n * (st::KEY_H + st::GAP), w: w - 2.0 * st::POP_IN, h: st::KEY_H };
    (Frame { x, y: y + off, w, h }, key(0.0), key(1.0))
}

pub fn end(app: &App, cv: &mut Canvas, f: &Typography) {
    let there = (1.0 - app.sheet.value / TRAVEL).clamp(0.0, 1.0);
    fp::afar::over(cv, there);
    let stands = |id: u64, key: Key| -> Pressed { app.presses.of(id, app.pressed == Some(key)) };
    cv.above(|cv| {
        let y = st::pop(cv, BOX_H, there, st::GROUND);
        p::mid(cv, f, p::title(), "The vessel is full", 180.0, y + 28.0, p::INK);
        let best = app.run.best.max(app.run.score);
        let says = if app.run.score >= best { "points, more than ever".to_string() } else { format!("points, your best is {}", commas(best)) };
        kit::figure(cv, f, [&commas(app.run.score), ""], &says, 0.0, y + FIGURE_TOP);
        let (_, again, change) = parts(y - PLACE[1]);
        for (at, says, look, stands) in [(again, Says::icon("Again", "turn"), Look::DARK, stands(0, Key::Again)), (change, Says::violet("Change this game"), Look::LIGHT, stands(1, Key::Change))] {
            p::key(cv, f, [at.x, at.y, at.w], st::POP_KEY_CORNER, &says, look, stands, 0.0);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{hold_worn, settings_from, wear, PHONE_BASE};

    /// The points, the vessel and the kinds under each other, and at the end two keys a finger finds where they are.
    #[test]
    fn everything_round_the_vessel_has_its_room() {
        let _held = hold_worn();
        wear(settings_from(PHONE_BASE));
        let at = super::super::layout();
        assert!(at.best + 20.0 + 8.0 <= at.vessel.y && at.vessel.y + at.vessel.h + st::GAP == at.ladder.y && at.ladder.y + at.ladder.h == H - 12.0);
        // (as high as it ever was, so a run goes on as it went)
        assert!((at.vessel.h - 618.0).abs() < 8.0, "{}", at.vessel.h);
        let mut app = App::new(1);
        app.sheet.set(0.0);
        let (what, again, change) = app.sheet_parts();
        assert_eq!((what.y + what.h, change.y + change.h, change.y - again.y - again.h), (H - 8.0, H - 16.0, st::GAP));
        assert_eq!((app.hit_sheet(180.0, again.y + 30.0), app.hit_sheet(180.0, change.y + 30.0), app.hit_sheet(180.0, what.y + 30.0)), (Some(Key::Again), Some(Key::Change), None));
        assert_eq!(app.travel(), TRAVEL);
    }

    /// `SHOTS=DIR cargo test -p meld pictures`: with DARK=1 in the dark.
    #[test]
    fn pictures() {
        use kit::shots;
        if !shots::wanted() {
            return;
        }
        let _held = hold_worn();
        let f = Typography::load();
        for (name, over) in [("1-run", false), ("2-end", true), ("3-new", false)] {
            wear(settings_from(PHONE_BASE));
            shots::wear(&[]);
            let mut app = App::new(7);
            if name != "3-new" {
                app.run.stage(&DEMO, DEMO_SCORE);
            }
            app.run.best = if over { 2539 } else { app.run.best };
            let now = Instant::now();
            app.advance(now);
            app.advance(now + Duration::from_secs(2));
            let mut cv = Canvas::new(violet::W, violet::H);
            if over {
                (app.run.over, app.sheet_up) = (true, true);
                app.sheet.set(0.0);
            }
            draw(&mut app, &mut cv, &f, now + Duration::from_secs(2));
            shots::keep(&format!("meld-{name}"), &cv);
        }
    }
}
