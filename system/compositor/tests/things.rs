//! What stands on Display's black, and how it is drawn (things.rs).
use super::*;
use super::super::{ask_card::tests::on_page, asked, pad_page::{Pad, Page}, Body, Card, Way};
use crate::trusted::{Ask, Mode};

/// There is room for every letter of the longest question there is, with a picture or the figures of a pairing, and for the pad with its keyboard: none is left out, and nothing has to be unpacked twice in a picture.
#[test]
fn there_is_room_for_all_of_it() {
    let long = b"WQMwqm GJgjpy @&%ABCDEFHI";
    let asks = [
        Ask::pair(7, b"Headphones of the kitchen", b"482913", crate::trusted::PAIR_NUMERIC),
        Ask::owner_os(7, crate::trusted::CAP_OWNER_TRY, long, *b"1A2B-3C4D"),
        Ask::new(7, crate::trusted::CAP_LOCATION, long, false),
    ];
    let mut most = (0, 0);
    for ask in asks {
        let asked = asked(Some(&ask), false);
        let card = Card::new(&asked, &Way::OPEN, 0.0);
        let t = things();
        (t.cuts.n, t.cuts.used) = (0, 0);
        t.begin(|t| card.lay(t));
        assert!(!t.cuts.full && t.n < MOST && t.cuts.used > 0);
        most = (most.0.max(t.cuts.used), most.1.max(t.n));
    }
    for keyboard in [false, true] {
        for mode in [Mode::Lock, Mode::Entry] {
            let pad = Pad { mode, keyboard, shift: true, title: "PASSCODE TO ALLOW", note: "STORAGE UNREADABLE - RESTART", wait: 0, notes: 12, warnings: 3, finger: "TOUCH SENSOR TO UNLOCK", typed: 32, wrong: None };
            let page = Page::new(&pad, &Way::OPEN, &Body::new(0.0, 0.0, 0.0));
            let t = things();
            (t.cuts.n, t.cuts.used) = (0, 0);
            t.begin(|t| page.lay(t));
            assert!(!t.cuts.full && t.n < MOST, "{mode:?}, keyboard {keyboard}: {} things", t.n);
            most = (most.0.max(t.cuts.used), most.1.max(t.n));
        }
    }
    println!("{} of {ROOM} bytes, {} of {MOST} things", most.0, most.1);
    assert!(most.0 * 10 < ROOM * 9, "{most:?}");
}

/// A thing on its way is neither lighter nor darker than it is: what there is of a letter is what there is of it at rest, less by how much smaller it is, whatever the size; and it never gets lighter or darker by more than a little from one picture to the next.
#[test]
fn a_letter_keeps_its_weight_on_its_way() {
    let asked = asked(None, false);
    let ink = |way: &Way| {
        let card = Card::new(&asked, way, 0.0);
        things().begin(|t| card.lay(t));
        let stands = card.stands();
        let all = on_page(|p| {
            p.rect(0, 0, W, 800, BLACK);
            // (as if all of it were there, so that only its size counts)
            things().draw(p, Stands { share: 256, by: stands.by });
        });
        let size = stands.by.map_or(1.0, |c| c.size as f64);
        all[..720 * 800].iter().map(|c| (c & 255) as f64).sum::<f64>() / (size * size)
    };
    let whole = ink(&Way::OPEN);
    let mut was = whole;
    for k in (20..100).rev() {
        let mut way = Way::OPEN;
        way.at = k as f32 / 100.0;
        let now = ink(&way);
        assert!((0.93..1.07).contains(&(now / whole)) && (now / was - 1.0).abs() < 0.03, "at {k}: {} of it", now / whole);
        was = now;
    }
}
