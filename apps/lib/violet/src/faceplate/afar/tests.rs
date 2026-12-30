use super::*;

fn page() -> Canvas {
    let mut c = Canvas::new(64, 40);
    c.fill(c.bounds(), 0xFFFF_FFFF);
    c.fill(Rect::new(0, 0, 32, 40), 0xFF00_0000);
    c
}

/// The whole of it alike and evenly on its way; what is black stays black, and each line stays where it is.
#[test]
fn it_is_a_shade_and_nothing_else() {
    let page = page();
    let mut was = 256;
    for i in 0..=20 {
        let mut out = Canvas::new(64, 40);
        Afar::darker(UNDER.0).lay(&page, &mut out, page.bounds(), i as f32 / 20.0);
        let (black, white) = (out.get(31, 20) & 255, out.get(32, 20) & 255);
        assert!(black == 0 && white <= was && was - white <= 4, "{i}: {black} {white}");
        assert!(out.px.chunks(64).all(|r| r == &out.px[..64]));
        was = white;
        let mut over = Canvas::new(64, 40);
        over.copy_rows(&page, 0, 40);
        Afar::darker(UNDER.0).over(&mut over, i as f32 / 20.0);
        assert!(over.px[..] == out.px[..], "laid over it or drawn with it, it is the same");
    }
    assert!((203..=205).contains(&was), "{was}");
}

/// Only where it may be drawn on.
#[test]
fn a_part_is_the_whole_there() {
    let mut out = page();
    out.set_clip(Rect::new(40, 10, 50, 20));
    Afar::darker(0.5).over(&mut out, 1.0);
    assert!(out.get(39, 15) & 255 == 255 && out.get(40, 9) & 255 == 255 && out.get(45, 15) & 255 == 128);
}

/// Said to the system or laid by an application it is the same shade.
#[test]
fn it_is_one_shade_for_everybody() {
    for (night, by) in [(false, UNDER.0), (true, UNDER.1)] {
        assert_eq!((keeps(0.0, night), keeps(-1.0, night), keeps(2.0, night)), (256, 256, keeps(1.0, night)));
        for i in 0..=10 {
            let much = i as f32 / 10.0;
            assert!((keeps(much, night) - (256 - Afar::darker(by).own(much) as i32)).abs() <= 0, "{much}");
        }
    }
}
