use super::*;

type P = Page<u8, ()>;

#[test]
fn a_page_is_touched_where_it_is_drawn() {
    let mut page = P::new(800.0, true);
    page.head("Snow", "It snows");
    page.phone("", "", Some(1));
    let from = page.put.len();
    page.key(20.0, "Install", "get", true, Some(2));
    page.star(from, false, 3);
    let y = page.height - 30.0;
    assert_eq!([20.0, 200.0].map(|x| page.hit(x, y, 0.0, 0)), [Some((3, true)), Some((2, true))], "the star beside Install");
    let at = |hit: u8| page.put.iter().find(|q| q.hit == Some(hit)).map(|q| [q.x, q.x + q.w]).unwrap();
    assert_eq!((at(3), at(2)), ([8.0, 80.0], [84.0, 352.0]), "4 between them, as between all that stands beside or under each other");
    assert_eq!(page.hit(34.0, 58.0, 0.0, 0), Some((0, false)));
    assert_eq!(page.hit(34.0, 58.0, 300.0, 0), Some((0, false)), "it stays");
    page.along = true;
    assert_eq!((page.hit(34.0, 58.0, 0.0, 0), page.hit(34.0, 58.0, 300.0, 0)), (Some((0, true)), None), "or goes with the page");
    page.foot = Some((El::Star(false), Some(4)));
    assert_eq!(page.hit(200.0, 760.0, 0.0, 0), Some((4, false)));
}

#[test]
fn a_page_runs_free_to_the_glass_and_what_floats_over_it_is_asked_first() {
    let mut page = P { fixed: HEAD, ..P::new(800.0, true) };
    page.head("Looks", "");
    page.at(304.0, p::DISC_Y, 44.0, 44.0, El::Disc("plus"), Some(9));
    for n in 0..12 {
        page.row(p::GAP, El::Row { sign: "moon".into(), face: false, first: "Night".into(), second: "Black".into(), trail: Trail::None }, Some(n + 1));
    }
    assert_eq!(page.hit(200.0, 150.0, 0.0, 0), Some((1, true)));
    assert_eq!(page.hit(200.0, 150.0, 76.0, 0), Some((2, true)));
    assert_eq!((page.hit(200.0, 60.0, 76.0, 0), page.hit(320.0, 60.0, 76.0, 0)), (Some((1, true)), Some((9, false))), "a row up there is touched, but for the key over it");
    let f = Typography::load();
    let none = HashMap::new();
    let pen = Pen { f: &f, pics: &none, t: 1.0, still: false, lit: 0.0, tone: &|_| 0.0, pressed: &|_| Pressed::default(), star: None, ask: "", face: &|_, _, _, _| {}, own: &|_, _: &(), _, _, _| {}, moves: &|_| false };
    let parts = pen.lively(&page, 76.0);
    assert!(parts.len() > 7 && parts.iter().any(|r| r.y0 < (HEAD * SCALE) as i32), "a sign moves on up there: {parts:?}");
    // drawn again in those parts only, the page is the same as drawn whole
    let mut whole = Canvas::new(crate::W, crate::H);
    pen.page(&mut whole, &page, 76.0, 0, (&["A", "B"], 0.0));
    let mut again = Canvas::new(crate::W, crate::H);
    again.px.copy_from_slice(&whole.px);
    for r in parts {
        again.set_clip(r);
        pen.page(&mut again, &page, 76.0, 0, (&["A", "B"], 0.0));
    }
    assert!(whole.px[..] == again.px[..]);
    // the page's name has gone with it, the row there is seen through the veil, right up to the key, which stands clear over it, in the grey it always has
    let grey = |x: f32, y: f32| whole.px[(y * SCALE) as usize * crate::W + (x * SCALE) as usize] & 255;
    let (key, tile) = (p::DISC_Y + 22.0, st::TILE & 255);
    assert_eq!([200.0, 294.0, 302.0].map(|x| grey(x, 60.0)), [grey(250.0, 60.0); 3], "nothing white round it");
    assert!(grey(200.0, 60.0) > grey(200.0, 88.0) && grey(200.0, 88.0) > tile && grey(200.0, 60.0) < 255 && grey(200.0, 130.0) == tile, "{:?}", [60.0, 88.0, 130.0].map(|y| grey(200.0, y)));
    assert!([310.0, 344.0].iter().all(|x| grey(*x, key) == tile), "{:x}", grey(310.0, key));
}

/// (The owner, 28 December: "it comes down but not the way I wanted and also I dont really like that either we make it smoothly or we don't have it come down at all".) A head that goes along is a part of the page: wherever
/// that is it stands `off` over its place, is touched only there, and gets out of sight as softly as the rest under the line of the time; nothing of it is over what scrolls. Its keys keep their one grey until then.
#[test]
fn a_head_that_goes_along_is_never_over_what_scrolls() {
    // (other tests change the look meanwhile: another weight of the letters is another picture)
    let _worn = fp::look::hold_worn();
    let mut page = P { along: true, ..P::new(800.0, true) };
    page.at(304.0, p::DISC_Y, 44.0, 44.0, El::Disc("plus"), Some(9));
    page.at(X, p::NAME_Y, W, 22.0, El::Title("OS Store".into()), None);
    page.at(TX, 96.0, TW, 52.0, El::Search(None), Some(7));
    page.height = 168.0;
    for n in 0..14 {
        page.at(TX, page.height, TW, 90.0, El::Own(()), Some(n + 20));
        page.height += 94.0;
    }
    let keys = |off: f32| [(20.0, 66.0), (320.0, 66.0), (180.0, 122.0)].map(|(x, y)| page.hit(x, y, off, 0));
    assert_eq!(keys(0.0), [0, 9, 7].map(|h| Some((h, true))), "one can push the page from there");
    assert!([152.0, 400.0, 900.0].iter().all(|off| keys(*off).iter().all(|h| h.is_some_and(|h| h.0 >= 20))), "away it is in nobody's way");
    let f = Typography::load();
    assert_eq!((page.key_of(&f, 9, 50.0, 0), page.key_of(&f, 0, 50.0, 0)), (Some([304.0, -6.0, 44.0, 44.0]), Some([X, -6.0, 44.0, 44.0])));
    let none = HashMap::new();
    for (dark, under) in [(false, 0xFF20_40C0), (true, 0xFFF0_D060)] {
        let own = |cv: &mut Canvas, _: &(), [x, y, w, h]: [f32; 4], _: f32, _: Pressed| cv.fill(st::rect(x, y, w, h), under);
        let pen = Pen { f: &f, pics: &none, t: 1.0, still: true, lit: 0.0, tone: &|_| 0.0, pressed: &|_| Pressed::default(), star: None, ask: "", face: &|_, _, _, _| {}, own: &own, moves: &|_| false };
        let shot = |off: f32| {
            let mut cv = Canvas::new(crate::W, crate::H);
            cv.in_the_dark(dark);
            pen.page(&mut cv, &page, off, 0, (&[], 0.0));
            cv
        };
        let first = shot(0.0);
        // every picture of a slow scroll, down and up again: under the edge all of the glass is the first picture that much higher
        let low = fp::px(edges::TIME_LOW) as usize;
        for off in (1..=100).chain((1..100).rev()).map(|n| n as f32 * 0.5) {
            let (now, up) = (shot(off), fp::px(off) as usize);
            let rows = low.max(40)..crate::H - up;
            let on = Rect::new(0, rows.start as i32, crate::W as i32, rows.end as i32);
            assert_eq!(crate::still::differs(&now, on, &first, (0, up as i32)), None, "{off}: one piece");
        }
    }
}

/// Violet's ring in the key at the foot moves on, wherever the page under it is; for somebody who wants nothing to move it stands.
#[test]
fn the_ring_in_the_key_at_the_foot_lives() {
    let (f, none) = (Typography::load(), HashMap::new());
    let mut page = P::new(800.0, true);
    (page.height, page.foot) = (2000.0, Some((El::Key { says: Says::violet("Make a new app"), look: p::Look::DARK }, Some(4))));
    let lively = |still: bool, off: f32| Pen { f: &f, pics: &none, t: 9.0, still, lit: 0.0, tone: &|_| 0.0, pressed: &|_| Pressed::default(), star: None, ask: "", face: &|_, _, _, _| {}, own: &|_, _: &(), _, _, _| {}, moves: &|_| false }.lively(&page, off);
    let at = lively(false, 0.0);
    assert!(at.len() == 1 && at[0].y0 as f32 > FOOT_KEY * SCALE && (at[0].y1 as f32) < (FOOT_KEY + st::KEY_H) * SCALE, "{at:?}");
    assert_eq!((lively(false, 700.0), lively(true, 0.0).len()), (at, 0));
}

#[test]
fn lines_under_phones_never_touch_each_other() {
    assert_eq!([THREE, TWO].map(under), [104.0, 162.0], "as wide as their phones, 12 apart");
}

#[test]
fn phones_stand_as_far_from_the_glass_as_from_each_other() {
    let card = |hit| Card { pic: String::new(), sign: String::new(), first: "A".into(), second: "B".into(), hit: Some(hit) };
    let mut page = P::new(800.0, false);
    page.phones((0..3).map(card).collect(), false);
    let at = |page: &P| page.put.iter().map(|q| (q.x, q.y.round())).collect::<Vec<_>>();
    assert_eq!(at(&page), [(16.0, 4.0), (190.0, 4.0), (16.0, 438.0)], "a frame of 4 round each: 12, 162, 12, 162, 12; the next row 32 under the names");
    assert_eq!((page.put[0].h, page.height), (342.0 + 4.0 + 12.0 + 40.0, 438.0 + 398.0 + 4.0), "its name 12 under it");
    let mut page = P::new(800.0, false);
    page.phones((0..3).map(card).collect(), true);
    assert_eq!(at(&page), [(15.0, 3.0), (131.0, 3.0), (247.0, 3.0)]);
}
