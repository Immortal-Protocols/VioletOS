//! What the hold costs, turn by turn, as main.rs has it.
use super::*;
use crate::carrysim::{self, Sim};

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}
#[test]
#[ignore = "a measurement"]
fn what_the_hold_costs() {
    let _held = fp::look::hold_worn();
    for looks in [&[][..], &[("appearance", "dark")]] {
        for round in 0..3 {
            let (mut home, mut s, fonts) = carrysim::home(looks);
            s.apps = carrysim::LIST.iter().map(|(n, t)| App { name: n.to_string(), title: t.to_string() }).collect();
            home.arrange_for(&s.apps, &s);
            let mut c = Canvas::new(W, H);
            let all = c.bounds();
            home.draw(&mut c, &fonts, &s, all);
            let mut board = Board::default();
            let now = Instant::now();
            let mut turns = Vec::new();
            loop {
                let t = Instant::now();
                let more = board.prepare(&home, &s, true);
                turns.push(ms(t));
                if !more { break }
            }
            println!("pictures while it is held: {:?}", turns.iter().map(|t| (t * 100.0).round() / 100.0).collect::<Vec<_>>());
            let (t, i) = (Instant::now(), 3);
            home.editing = true;
            home.arrange_for(&s.apps, &s);
            board.begins(&mut home, &s, false);
            let began = ms(t);
            let r = home.tile_rect(i).unwrap();
            let at = ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2);
            let t = Instant::now();
            board.lifts(i, (0.976, -0.1), at, Trail::new(at.0, at.1, 0), &mut home, &s, now);
            let lifted = ms(t);
            let t = Instant::now();
            board.learns(carrysim::knows(), &mut home, &s, now);
            let learned = ms(t);
            println!("round {round}: begins {began:.2}, lifts {lifted:.2}, learns {learned:.2}");
            for k in 1..14 {
                let at = now + Duration::from_micros(16_667 * k);
                let part = |does: &mut dyn FnMut()| { let t = Instant::now(); does(); (ms(t) * 100.0).round() / 100.0 };
                let step = part(&mut || { board.step(&mut home, &mut s, at); home.bins.step(at) });
                let draw = part(&mut || board.draw(&mut c, &mut home, &s, &fonts));
                let foot = part(&mut || home.bins.lay(&mut c));
                let more = part(&mut || _ = board.prepare(&home, &s, false));
                println!("  picture {k}: goes on {step}, tiles {draw}, foot {foot}, one more {more}");
            }
        }
    }
    let _ = Sim::new;
}
