//! A new note comes with its keyboard.
use super::*;

/// So many pictures, sixty a second, from `at` on; each is looked at.
fn pictures(notes: &mut Notes, cv: &mut Canvas, now: &mut Instant, many: usize, mut each: impl FnMut(&Notes, &Canvas, usize)) {
    for n in 0..many {
        *now += Duration::from_micros(16_667);
        violet::frame::stands_at(Some(*now));
        notes.step();
        notes.draw(cv);
        each(notes, cv, n);
    }
}

/// (The audit of every movement, 28 December: the page stood there for ten pictures, and then the keyboard rose.) It is a part of the page, as it is when that goes: it comes with it from the right, whole and in its place on it from the first picture
/// on, and where the page has come to it stands, with the caret in the note; nothing of it is another then. One that says something already comes without: it is there to be read. (AUDIT_FILM=DIR: its pictures.)
#[test]
fn a_new_note_comes_with_its_keyboard() {
    for looks in [&[][..], &[("appearance", "dark"), ("theme", "studio"), ("ground", "950"), ("box", "850")]] {
        let _look = dressed(&[fp::look::PHONE_BASE, looks].concat());
        let mut notes = fresh("comes");
        let (mut cv, mut now) = (Canvas::new(violet::W, violet::H), violet::frame::time());
        pictures(&mut notes, &mut cv, &mut now, 3, |_, _, _| {});
        let (kx, ky, kw, kh) = frame(0.0, key_height(0.0)).key;
        tap(&mut notes, kx + kw / 2.0, ky + kh / 2.0);
        // (a place on the keyboard where nothing is written, beside its last row)
        let (px, py) = (fp::px(3.0), fp::px(700.0));
        let mut rows: Vec<Vec<u32>> = Vec::new();
        let mut landed = None;
        let mut came: Option<Vec<u32>> = None;
        let film = std::env::var("AUDIT_FILM").ok();
        pictures(&mut notes, &mut cv, &mut now, 60, |notes, cv, n| {
            if let Some(dir) = &film {
                let mut out = b"P6 720 1600 255\n".to_vec();
                out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                fs::write(format!("{dir}/new{}-{n:03}.ppm", looks.len().min(1)), out).unwrap();
            }
            if let Some(pane) = &notes.pane {
                let at = fp::px(pane.at.value).max(0);
                came.get_or_insert_with(|| pane.shot.px.to_vec());
                // the keyboard's own left part, where the page is
                if at < 600 {
                    let row = py as usize * violet::W;
                    rows.push(cv.px[row + (at + px) as usize..row + (at + px) as usize + 60].to_vec());
                }
            } else if landed.is_none() {
                landed = Some(n);
                assert!(notes.typing && !notes.keys.moving() && notes.up() == 1.0, "it stands");
            }
        });
        let n = landed.expect("it has come");
        assert!(rows.len() > 5 && rows.windows(2).all(|w| w[0] == w[1]), "it is on the page all the way, and moves on it nowhere");
        assert!(n < 40 && notes.typing && matches!(notes.page, Page::Edit(_)), "{n}");
        // what is there once it stands is what came: but for the caret
        let came = came.unwrap();
        let other: Vec<(usize, usize)> = (fp::px(90.0) as usize * violet::W..violet::H * violet::W).filter(|i| came[*i] != cv.px[*i]).map(|i| (i % violet::W, i / violet::W)).collect();
        let wide = |of: fn(&(usize, usize)) -> usize| other.iter().map(of).max().unwrap_or(0) - other.iter().map(of).min().unwrap_or(0);
        assert!(wide(|p| p.0) <= 6 && wide(|p| p.1) <= 60, "{} pixels are another", other.len());
        // (typed on at once)
        notes.input(Key::Typed('a'));
        assert_eq!(notes.book.notes.last().unwrap().2.to_lowercase(), "a");
        // and one that is there to be read
        notes.close();
        pictures(&mut notes, &mut cv, &mut now, 60, |_, _, _| {});
        notes.open(0);
        pictures(&mut notes, &mut cv, &mut now, 60, |notes, _, _| assert!(!notes.typing));
        violet::frame::stands_at(None);
    }
}
