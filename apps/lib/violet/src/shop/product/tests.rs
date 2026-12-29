use super::*;
use crate::{
    faceplate::look,
    shop::{arrival::Goal, page::Pen, parts::Says},
    Canvas,
};
use std::collections::HashMap;

type P = Page<Act, ()>;

fn key(word: &str) -> Option<(Arrival, bool)> {
    Some((Arrival::new(&Goal::Key(Says::word(word))), true))
}
fn figure(n: &str, word: &str, act: Option<Act>) -> (String, String, Option<Act>) {
    (n.into(), word.into(), act)
}
fn sunslip() -> Product {
    Product {
        name: "Sunslip".into(),
        line: "Steer through red canyons".into(),
        sign: p::of_app("sunslip", "Sunslip"),
        figures: vec![figure("12", "stars", None), figure("1,204", "downloads", Some(Act::Versions(From::Downloads))), figure("3", "versions", Some(Act::Versions(From::Count)))],
        key: key("Open"),
        rest: true,
        text: "Fly low and fast over the red sand. One finger steers, and what you brush past makes you faster.".into(),
        maker: Some(("@Leanderlorenzo".into(), "14 apps in the store".into())),
        forks: vec![Fork { name: "Sunslip".into(), by: "By @Leanderlorenzo".into(), ..Fork::default() }, Fork { name: "Night flight".into(), by: "@kaito-n".into(), count: "12".into(), leads: true }],
        modded: true,
        facts: vec![Fact::new("Category", "Games"), Fact::new("Version", "1.2").leads(Act::Versions(From::Row)), Fact::new("Size", "410 KB")],
        ..Product::default()
    }
}
/// One that knows much, one that only is on this phone, and one of which nothing is known but that it is there.
fn some() -> Vec<(&'static str, Product)> {
    let own = Product { name: "Rounds".into(), line: "Only on this phone".into(), sign: "myviolet".into(), key: key("Open"), rest: true, modded: true, facts: vec![Fact::new("Size", "300 KB"), Fact::new("Saved data", "1.2 MB")], ..Product::default() };
    let bare = Product { name: "Chess".into(), sign: "chess".into(), key: key("Open"), facts: vec![Fact::new("Version", "Part of Violet")], ..Product::default() };
    vec![("sunslip", sunslip()), ("own", own), ("bare", bare)]
}
fn lay(it: Product) -> P {
    page(&Typography::load(), it, &|act| act)
}
fn draw(page: &P, off: f32, dark: bool) -> Canvas {
    let (f, none) = (Typography::load(), HashMap::new());
    let pen = Pen { f: &f, pics: &none, t: 9.0, still: true, lit: 0.0, tone: &|_| 0.0, pressed: &|_| Default::default(), star: None, ask: "", face: &|_, _, _, _| {}, own: &|_, _: &(), _, _, _| {}, moves: &|_| false };
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.in_the_dark(dark);
    pen.page(&mut cv, page, off, Act::Back, (&[], 0.0));
    cv
}
fn held() -> impl Drop {
    let held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
    held
}

/// Whatever is known of it, everything has a place of its own, and at its beginning, as one comes to it, one black key is to be seen and no other: the one that opens it.
#[test]
fn one_thing_stands_under_the_other_and_one_black_key_is_in_sight() {
    let _held = held();
    for (name, it) in some() {
        let page = lay(it);
        let mut under = p::BELOW - 12.0;
        for q in page.put.iter().skip(2).filter(|q| !matches!(q.el, El::Star(_) | El::Figure(..) | El::Centre(..))) {
            assert!(q.y >= under && q.y.fract() == 0.0 && q.x >= p::TX && q.x + q.w <= p::TX + p::TW, "{name}: at {} from {under}", q.y);
            under = q.y + q.h;
        }
        assert_eq!(page.height, under + ENDS);
        let black: Vec<f32> = page.put.iter().filter(|q| matches!(q.el, El::Arrival(..) | El::Key { .. })).map(|q| q.y).collect();
        assert!(black[0] + st::KEY_H <= 700.0 && black[1..].iter().all(|y| *y >= 800.0), "{name}: {black:?}");
    }
}

/// The figures stand where they stand on every page of the stores, and each leads where it says; the round key and the row of the version as well.
#[test]
fn what_can_be_touched_leads_where_it_says() {
    let _held = held();
    let page = lay(sunslip());
    let at = |x: f32, y: f32| page.hit(x, y, 0.0, Act::Back).map(|h| h.0);
    assert_eq!([at(65.0, 560.0), at(180.0, 560.0), at(295.0, 560.0)], [None, Some(Act::Versions(From::Downloads)), Some(Act::Versions(From::Count))]);
    assert_eq!((at(34.0, 66.0), at(326.0, 66.0), at(180.0, 640.0), at(180.0, 300.0)), (Some(Act::Back), Some(Act::Rest), Some(Act::Key), None));
    let version = page.put.iter().find(|q| matches!(&q.el, El::Line { name, .. } if name == "Version")).unwrap();
    assert_eq!(page.hit(100.0, 400.0, version.y - 380.0, Act::Back).map(|h| h.0), Some(Act::Versions(From::Row)));
    assert_eq!(lay(Product { rest: false, ..sunslip() }).hit(326.0, 66.0, 0.0, Act::Back), None);
    // (without her key it ends sooner, and nothing else stands anywhere else)
    let plain = lay(Product { modded: false, ..sunslip() });
    assert_eq!(page.height - plain.height, st::KEY_H + p::GAP);
}

/// PRODUCT_SHOTS=DIR writes what these pages look like.
#[test]
fn preview() {
    let Ok(dir) = std::env::var("PRODUCT_SHOTS") else { return };
    let _held = held();
    let save = |name: &str, cv: &Canvas| {
        let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
        out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(format!("{dir}/product-{name}.ppm"), out).unwrap();
    };
    for dark in [false, true] {
        let tail = if dark { "-dark" } else { "" };
        for (name, it) in some() {
            let page = lay(it);
            save(&format!("{name}{tail}"), &draw(&page, 0.0, dark));
            save(&format!("{name}-foot{tail}"), &draw(&page, page.max(), dark));
        }
    }
}
