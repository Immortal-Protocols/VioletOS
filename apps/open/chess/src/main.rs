mod rules;
use rules::{side, Move, Position};
use std::time::{Duration, Instant};
use violet::{
    device,
    faceplate::{self as fp, Typography},
    Canvas, Screen,
};

const BOARD_Y: f32 = 176.;
const CELL: f32 = 42.;
fn square(x: f32, y: f32) -> Option<usize> {
    ((12. ..348.).contains(&x) && (BOARD_Y..BOARD_Y + 8. * CELL).contains(&y))
        .then(|| ((y - BOARD_Y) / CELL) as usize * 8 + ((x - 12.) / CELL) as usize)
}
fn center(sq: usize) -> (f32, f32) {
    (
        33. + (sq % 8) as f32 * CELL,
        BOARD_Y + 21. + (sq / 8) as f32 * CELL,
    )
}
fn fig(cv: &mut Canvas, piece: u8, cx: f32, cy: f32, size: f32, flip: bool, color: u32) {
    let rows: [u16; 9] = match piece.to_ascii_lowercase() {
        b'p' => [0, 0, 16, 56, 56, 16, 56, 124, 254],
        b'r' => [0, 186, 254, 124, 124, 124, 124, 254, 511],
        b'n' => [24, 60, 126, 119, 243, 248, 252, 254, 511],
        b'b' => [16, 56, 108, 124, 56, 56, 124, 254, 511],
        b'q' => [341, 341, 254, 254, 124, 124, 254, 254, 511],
        b'k' => [16, 56, 16, 238, 511, 254, 124, 254, 511],
        _ => return,
    };
    let lit = |x: i32, y: i32| {
        (0..9).contains(&x) && (0..9).contains(&y) && rows[y as usize] & (1 << x) != 0
    };
    let pitch = size / 9.;
    for y in 0..9 {
        for x in 0..9 {
            if !lit(x, y)
                || (piece.is_ascii_uppercase()
                    && lit(x - 1, y)
                    && lit(x + 1, y)
                    && lit(x, y - 1)
                    && lit(x, y + 1))
            {
                continue;
            }
            let dir = if flip { -1. } else { 1. };
            cv.circle(
                (cx + dir * (x - 4) as f32 * pitch) * fp::SCALE,
                (cy + dir * (y - 4) as f32 * pitch) * fp::SCALE,
                0.38 * pitch * fp::SCALE,
                color,
            );
        }
    }
}
struct Game {
    pos: Position,
    legal: Vec<Move>,
    picked: Option<usize>,
    promotion: Option<Move>,
    last: Option<Move>,
    captured: Vec<u8>,
    face_to_face: bool,
    elapsed: [Duration; 2],
    turn_start: Instant,
    carry: Option<(f32, f32)>,
    glide: Option<(Instant, (f32, f32))>,
}
impl Game {
    fn new(face_to_face: bool) -> Self {
        let pos = Position::default();
        let legal = pos.moves();
        Self {
            pos,
            legal,
            picked: None,
            promotion: None,
            last: None,
            captured: Vec::new(),
            face_to_face,
            elapsed: [Duration::ZERO; 2],
            turn_start: Instant::now(),
            carry: None,
            glide: None,
        }
    }
    fn clock(&self, side: i8) -> Duration {
        let running = side == self.pos.turn && self.last.is_some() && !self.legal.is_empty();
        self.elapsed[(side < 0) as usize]
            + if running {
                self.turn_start.elapsed()
            } else {
                Duration::ZERO
            }
    }
    fn make(&mut self, m: Move, piece: u8) {
        self.elapsed[(self.pos.turn < 0) as usize] = self.clock(self.pos.turn);
        let taken = self.pos.board[m.passing.unwrap_or(m.to)];
        if taken != b'.' {
            self.captured.push(taken);
            self.captured.sort_by_key(|p| -rules::worth(*p));
        }
        self.glide = Some((
            Instant::now(),
            self.carry.take().unwrap_or_else(|| center(m.from)),
        ));
        self.pos = self.pos.play(m, piece);
        self.legal = self.pos.moves();
        self.last = Some(m);
        self.turn_start = Instant::now();
        self.picked = None;
        self.promotion = None;
    }
    fn select(&mut self, sq: usize) {
        if let Some(m) = self
            .legal
            .iter()
            .copied()
            .find(|m| Some(m.from) == self.picked && m.to == sq)
        {
            if m.promote {
                self.promotion = Some(m);
                self.carry = None;
            } else {
                self.make(m, b'q')
            }
        } else {
            self.picked = (side(self.pos.board[sq]) == self.pos.turn).then_some(sq);
            self.carry = None;
        }
    }
    fn tap(&mut self, x: f32, y: f32) {
        if let Some(m) = self.promotion {
            if (12. ..348.).contains(&x) && (700. ..781.).contains(&y) {
                self.make(m, b"qrbn"[((x - 12.) / 85.) as usize]);
            } else {
                self.promotion = None;
            }
        } else if let Some(sq) = square(x, y) {
            self.select(sq)
        } else if (12. ..348.).contains(&x) && (672. ..720.).contains(&y) {
            self.face_to_face = x >= 180.
        } else if (12. ..348.).contains(&x) && (724. ..788.).contains(&y) {
            *self = Self::new(self.face_to_face)
        }
    }
}
fn draw_bar(g: &Game, cv: &mut Canvas, f: &Typography, side_id: i8, y: f32) {
    let mine = g.pos.turn == side_id;
    let over = g.legal.is_empty();
    let check = g.pos.check(g.pos.turn);
    let on = if over { !mine && check } else { mine };
    let ink = if on { fp::g().ink_1 } else { fp::g().ink_3 };
    if on {
        fp::plate(cv, fp::bounds(12., y, 336., 64.), fp::b().key)
    }
    fig(
        cv,
        if side_id > 0 { b'K' } else { b'k' },
        40.,
        y + 32.,
        32.,
        false,
        ink,
    );
    f.label(
        cv,
        fp::t().label,
        if side_id > 0 { "White" } else { "Black" },
        68.,
        y + 13.,
        ink,
    );
    let taken: Vec<_> = g
        .captured
        .iter()
        .copied()
        .filter(|p| side(*p) == -side_id)
        .collect();
    let lead: i32 = g
        .captured
        .iter()
        .map(|p| -i32::from(side(*p) * side_id) * ((rules::worth(*p) as f32 / 100.).round() as i32))
        .sum();
    for (i, p) in taken.iter().enumerate() {
        fig(cv, *p, 76. + 12. * i as f32, y + 45., 16., false, fp::g().ink_2)
    }
    if lead > 0 {
        f.label(
            cv,
            fp::t().fine,
            &format!("+{lead}"),
            80. + 12. * taken.len() as f32,
            y + 34.,
            fp::g().ink_2,
        )
    }
    let seconds = g.clock(side_id).as_secs();
    let timer = format!("{}:{:02}", seconds / 60, seconds % 60);
    let x = 314. - f.width(fp::t().data, &timer);
    f.label(cv, fp::t().data, &timer, x, y + 23., ink);
    let word = if over && check {
        if mine {
            "mate"
        } else {
            "wins"
        }
    } else if over {
        "no move left"
    } else if mine && check {
        "check"
    } else {
        ""
    };
    f.label(
        cv,
        fp::t().fine,
        word,
        x - 12. - f.width(fp::t().fine, word),
        y + 25.,
        fp::g().ink_2,
    );
    cv.circle(
        656.,
        (y + 32.) * 2.,
        8.,
        if on {
            if over {
                fp::g().active
            } else {
                fp::g().accent
            }
        } else {
            fp::g().lamp_off
        },
    );
    if side_id < 0 && g.face_to_face {
        let left = fp::px(12.) as usize;
        let top = fp::px(y) as usize;
        let w = fp::px(336.) as usize;
        let h = fp::px(64.) as usize;
        for dy in 0..h / 2 {
            for dx in 0..w {
                cv.px.swap(
                    (top + dy) * violet::W + left + dx,
                    (top + h - 1 - dy) * violet::W + left + w - 1 - dx,
                )
            }
        }
    }
}
fn draw(g: &Game, cv: &mut Canvas, f: &Typography) {
    cv.fill(cv.bounds(), fp::g().chassis);
    draw_bar(g, cv, f, -1, 108.);
    draw_bar(g, cv, f, 1, 516.);
    for (sq, &piece) in g.pos.board.iter().enumerate() {
        let (x, y) = center(sq);
        let tone = if g.last.is_some_and(|m| m.from == sq) {
            violet::canvas::mix(fp::b().key, fp::g().accent, 0.20)
        } else if g.last.is_some_and(|m| m.to == sq) {
            violet::canvas::mix(fp::b().key, fp::g().accent, 0.46)
        } else if Some(sq) == g.picked {
            fp::g().level
        } else if (sq % 8 + sq / 8) % 2 == 1 {
            fp::g().level_soft
        } else {
            fp::b().key
        };
        cv.fill(fp::bounds(x - 21., y - 21., 42., 42.), tone);
        let floating = (g.carry.is_some() && g.picked == Some(sq))
            || (g.glide.is_some() && g.last.is_some_and(|m| m.to == sq));
        if !floating {
            fig(
                cv,
                piece,
                x,
                y,
                CELL * 0.76,
                g.face_to_face && side(piece) < 0,
                fp::g().ink_1,
            )
        }
        if g.legal
            .iter()
            .any(|m| Some(m.from) == g.picked && m.to == sq)
        {
            if piece == b'.' {
                cv.circle(x * 2., y * 2., 8., fp::g().accent)
            } else {
                cv.round_rect(fp::bounds(x - 12., y - 19., 24., 4.), 4., fp::g().accent)
            }
        }
        if piece.to_ascii_lowercase() == b'k'
            && side(piece) == g.pos.turn
            && g.pos.check(g.pos.turn)
        {
            cv.fill(fp::bounds(x - 17., y + 17., 34., 2.), fp::g().accent);
        }
    }
    if let (Some(sq), Some((x, y))) = (g.picked, g.carry) {
        let p = g.pos.board[sq];
        fig(
            cv,
            p,
            x,
            y,
            CELL * 0.76,
            g.face_to_face && side(p) < 0,
            fp::g().ink_1,
        )
    }
    if let (Some(m), Some((start, (sx, sy)))) = (g.last, g.glide) {
        let (x, y) = center(m.to);
        let t = (start.elapsed().as_secs_f32() / 0.22).min(1.);
        let k = 1. - (1. - t).powi(3);
        let p = g.pos.board[m.to];
        fig(
            cv,
            p,
            sx + (x - sx) * k,
            sy + (y - sy) * k,
            CELL * 0.76,
            g.face_to_face && side(p) < 0,
            fp::g().ink_1,
        )
    }
    fp::plate(cv, fp::bounds(12., 672., 336., 48.), fp::g().recess);
    cv.round_rect(
        fp::bounds(if g.face_to_face { 180. } else { 16. }, 676., 164., 40.),
        6.,
        fp::b().key,
    );
    for (x, value) in [(98., "Side by side"), (262., "Face to face")] {
        f.label(
            cv,
            fp::t().label,
            value,
            x - f.width(fp::t().label, value) / 2.,
            686.,
            fp::g().ink_1,
        );
    }
    fp::plate(cv, fp::bounds(12., 724., 336., 64.), fp::g().strong);
    f.label(
        cv,
        fp::t().label,
        "New game",
        180. - f.width(fp::t().label, "New game") / 2.,
        746.,
        fp::g().on_strong,
    );
    if g.promotion.is_some() {
        fp::plate(cv, fp::bounds(8., 631., 344., 157.), fp::g().recess);
        f.label(cv, fp::t().heading, "The pawn becomes", 24., 648., fp::g().ink_1);
        for (i, p) in b"qrbn".iter().enumerate() {
            let x = 12. + 85. * i as f32;
            fp::plate(cv, fp::bounds(x, 700., 81., 81.), fp::b().key);
            fig(
                cv,
                if g.pos.turn > 0 {
                    p.to_ascii_uppercase()
                } else {
                    *p
                },
                x + 40.5,
                740.5,
                48.,
                false,
                fp::g().ink_1,
            );
        }
    }
    fp::home_indicator(cv);
}
fn main() {
    let mut screen = Screen::open().expect("display");
    let events = violet::events().expect("touch");
    let fonts = Typography::load();
    let mut game = Game::new(false);
    let mut cv = screen.canvas();
    let mut active = true;
    let mut down = None;
    let mut dirty = true;
    println!("chess: ready");
    loop {
        if active && dirty {
            draw(&game, &mut cv, &fonts);
            screen.show_all(&cv);
            dirty = false;
        }
        let delay = if game.glide.is_some() {
            Some(Duration::from_millis(16))
        } else if game.last.is_some() && !game.legal.is_empty() {
            Some(Duration::from_secs(1))
        } else {
            None
        };
        let event = if let Some(delay) = delay.filter(|_| active) {
            match events.recv_timeout(delay) {
                Ok(e) => e,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if game
                        .glide
                        .is_some_and(|(t, _)| t.elapsed() >= Duration::from_millis(220))
                    {
                        game.glide = None;
                    }
                    dirty = true;
                    continue;
                }
                Err(_) => return,
            }
        } else {
            let Ok(e) = events.recv() else { return };
            e
        };
        if event.kind == device::LIFECYCLE {
            active = event.focus_gained();
            game.carry = None;
            down = None;
            dirty |= active;
            continue;
        }
        if !active {
            continue;
        }
        let (x, y) = (event.x as f32 / 2., event.y as f32 / 2.);
        match event.kind {
            device::TOUCH_DOWN => down = Some((x, y)),
            device::TOUCH_MOVE => {
                if let Some((sx, sy)) = down {
                    if (x - sx).hypot(y - sy) > 4. && game.promotion.is_none() {
                        if let Some(s) =
                            square(sx, sy).filter(|s| side(game.pos.board[*s]) == game.pos.turn)
                        {
                            game.picked = Some(s);
                            game.carry = Some((x, y));
                            dirty = true;
                        }
                    }
                }
            }
            device::TOUCH_UP => {
                if let Some((sx, sy)) = down.take() {
                    if game.carry.is_some() {
                        if let Some(s) = square(x, y) {
                            game.select(s);
                        }
                        game.carry = None;
                    } else if (x - sx).hypot(y - sy) < 6. {
                        game.tap(x, y);
                    }
                    dirty = true;
                }
            }
            _ => {}
        }
    }
}
