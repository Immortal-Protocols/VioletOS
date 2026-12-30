use super::*;

/// A check is drawn to its end whoever asked for it: said with it, or by its name (Home's "Done").
#[test]
fn a_check_is_drawn_to_its_end() {
    let _look = violet::faceplate::look::hold_worn();
    let ends = CHECK_AT + f64::from(KEPT_COMES);
    for s in [Say::word("Installed", With::Check), Say::word("Done", With::Nothing).sign("check")] {
        for stands in [Stands::Said(s.clone()), Stands::Small(s.clone())] {
            assert!(check_comes(&stands, 0.0) && check_comes(&stands, ends) && !check_comes(&stands, ends + 0.05));
        }
    }
    assert!(!check_comes(&Stands::Said(Say::word("Listening", With::Voice).opens("/apps/agent")), 0.1));
}

/// Whatever is said, the camera is in the middle of it, nothing stands nearer to it than it may, and no word has its sign on its own side.
#[test]
fn a_word_stands_left_and_its_sign_right() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let agent = |s: Say| s.opens("/apps/agent");
    let all = [
        (agent(Say::word("Listening", With::Voice)), "Listening", End::Ring("ring:listen".into())),
        (agent(Say::word("Thinking", With::Dots)), "Thinking", End::Ring("ring:think".into())),
        (agent(Say::word("Working", With::Share(64))), "64%", End::Ring("ring:build".into())),
        (agent(Say::word("Looking", With::Eye)), "Looking", End::Ring("ring:think".into())),
        (Say::note("Tide Table", "").share(64, "Building").sign("made"), "Building", End::Ring("made".into())),
        (agent(Say::word("Building", With::Share(64)).sign("made:phone")), "Building", End::Ring("made:phone".into())),
        (Say::note("Tide Table", "").share(64, "Copying").sign("made:copy"), "64%", End::Ring("made:copy".into())),
        (Say::note("Tide Table", "").share(64, "Tide Table").sign("app:tide"), "Tide Table", End::Figure("64%".into())),
        (Say::word("Copied", With::Check).sign("copy"), "Copied", End::Sign("copy".into())),
        (Say::word("Installed", With::Check), "Installed", End::Sign("check".into())),
        (Say::word("Delivered", With::Nothing).sign("app:meld"), "Delivered", End::Sign("app:meld".into())),
        (Say::tries("At your thumb", "thumb"), "At your thumb", End::Key("Keep".into())),
        (Say::music("Tin roof", "Mara", true), "", End::Bars),
        (Say::timer(161), "", End::Figure(String::new())),
        (plugged(62), "", End::Figure("62%".into())),
    ];
    for (s, word, end) in &all {
        let b = bead(&f, s, false);
        let shape = shape(&Stands::Small(s.clone()), &f);
        assert_eq!((shape.x, shape.w), (CAMERA_X, b.left), "{s:?}");
        assert!(b.holds.word == *word && (b.holds.end == *end || matches!((&b.holds.end, &s.what), (End::Figure(_), What::Timer { .. }))), "{s:?}: {:?}", b.holds);
        assert!(b.holds.sign.is_empty() != b.holds.word.is_empty(), "{s:?}: a sign stands left only where there is no word");
        let (l, r) = (CAMERA_X - b.left, CAMERA_X + b.right);
        assert_eq!(b.left, b.right, "{s:?}: as wide on both sides");
        // each as far from its own end as the other from its, and never nearer to the camera
        let near = |a: f32, b: f32| (a - b).abs() < 0.3;
        if let Some(x) = b.sign {
            assert!(near(x + AIR - l, AIR_OUT) && CAMERA_X - CAMERA - x - SIGN + AIR >= AIR_IN - 0.3, "{s:?}: its sign stands {} from the left end", x + AIR - l);
        }
        assert!(b.word.1 == 0.0 || near(b.word.0 - l, AIR_OUT) && CAMERA_X - CAMERA - b.word.0 - b.word.1 >= AIR_IN - 0.3, "{s:?}: its word stands at {:?} of {l}", b.word);
        let wide = end.width(&f).max(b.holds.end.width(&f)).ceil();
        assert!(wide == 0.0 || near(r - b.end - wide, AIR_OUT) && b.end - CAMERA_X - CAMERA >= AIR_IN - 0.3, "{s:?}: what ends it stands {} from the right end", r - b.end - wide);
    }
    // her ring has as much to the right end as the word to the left one, whatever she does; and it is her ring while she builds, an app or the phone's system
    for (i, mode) in [(0, ring::Mode::Listen), (4, ring::Mode::Fetch), (5, ring::Mode::Fetch)] {
        let s = &all[i].0;
        let (sign, x) = her(&Stands::Small(s.clone()), &f, false).unwrap();
        let b = bead(&f, s, false);
        assert_eq!(sign, her::Sign::Ring(mode), "{s:?}");
        let (left, right) = (b.word.0 - CAMERA_X + b.left, CAMERA_X + b.right - x - crate::cloth::LINE * her::RING);
        assert!((left - right).abs() < 0.5, "{left} at the left, {right} at the right");
    }
}

/// Her ring first: each of her words is the same bead the other way round, as wide, with the same air, alone and beside something else; and nothing else that is said is another.
#[test]
fn her_ring_can_stand_before_her_word() {
    let _look = fp::look::hold_worn();
    let f = Typography::load();
    let agent = |s: Say| s.opens("/apps/agent");
    let all = [agent(Say::word("Listening", With::Voice)), agent(Say::word("Thinking", With::Dots)), agent(Say::word("Working", With::Share(64))), Say::note("Tide Table", "").share(64, "Building").sign("made"), Say::word("Copied", With::Check).sign("copy"), Say::tries("Slim", "pill"), Say::timer(161), Say::music("Tin roof", "Mara", true)];
    for (i, s) in all.iter().enumerate() {
        for two in [false, true] {
            fp::look::wear(fp::look::settings_from(&[("herword", "word")]));
            let a = bead(&f, s, two);
            fp::look::wear(fp::look::settings_from(&[("herword", "ring")]));
            let b = bead(&f, s, two);
            if i > 3 {
                assert_eq!((a.left, a.right, a.sign, a.word, a.end), (b.left, b.right, b.sign, b.word, b.end), "{s:?}");
                continue;
            }
            let near = |a: f32, b: f32| (a - b).abs() < 0.51;
            assert_eq!((a.left, a.right), (b.right, b.left), "{s:?}");
            assert!(near(ring_of(&b), 2.0 * CAMERA_X - ring_of(&a)) && near(b.word.0, 2.0 * CAMERA_X - a.word.0 - a.word.1), "{s:?}: {} and {:?}", ring_of(&b), b.word);
            assert!(b.word.0 >= CAMERA_X + CAMERA + AIR_IN - 0.5 && b.end + b.wide_end <= CAMERA_X - CAMERA - AIR_IN + 0.5, "{s:?}: the camera is free");
        }
    }
    assert!(near_the_other_end(isle::sign()));
    fp::look::wear(fp::look::Settings::default());
    assert_eq!(isle::sign(), isle::SIGN);
}
fn near_the_other_end(x: f32) -> bool {
    (x + isle::SIGN - 2.0 * CAMERA_X).abs() < 0.01
}

/// The volume's line in its card has as much black over it, up to the camera, as under it.
#[test]
fn the_volumes_line_has_the_same_room_over_and_under_it() {
    let _look = violet::faceplate::look::hold_worn();
    let half = fp::slider::LINE.h / 2.0;
    let (over, under) = (SOUND_Y - half - CAMERA_Y - liquid::CAMERA_R, liquid::SLIDER.h - SOUND_Y - half);
    assert!((over - under).abs() < 0.25, "{over} over it and {under} under it");
}

/// What is tried is asked as everything is: its name in the question, and two keys in the black with the same room on three sides, 8 apart. Beside the camera Keep is a key, and all of that side is its for a finger.
#[test]
fn something_tried_is_a_question_with_two_keys() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let s = Say::tries("Slim", "pill");
    let (small, open) = (Stands::Small(s.clone()), Stands::Said(s.clone()));
    assert!(is_bead(&small) && !is_bead(&open) && keys(&small, &f).is_empty());
    assert_eq!((asked(&f, &s).title, asked(&f, &s).sign), (vec!["Keep Slim?".to_string()], false));
    let (shape, k) = (shape(&open, &f), keys(&open, &f));
    assert_eq!(k.len(), 2);
    let (l, r) = (shape.x - shape.w, shape.x + shape.w);
    assert!((k[0].0 - l - KEYS_IN).abs() < 0.01 && (r - k[1].0 - k[1].2 - KEYS_IN).abs() < 0.01 && (shape.h - k[0].1 - k[0].3 - KEYS_IN).abs() < 0.01);
    assert!(k[0].1 >= BEAD + 12.0 && (k[1].0 - k[0].0 - k[0].2 - APART).abs() < 0.01);
    // (its corner is the card's less the room round it, and a finger finds it as wide as it needs)
    assert!((shape.r / SQ - KEYS_IN - KEYS / 2.0).abs() < 0.01 && KEYS >= 52.0 && KEY + 2.0 * 8.0 >= 52.0);
    let c = Card::still(small);
    let b = bead(&f, &s, false);
    assert_eq!([b.end - 8.0, b.end + 26.0, CAMERA_X - 40.0, CAMERA_X].map(|x| hit(&c, &f, x, 20.0)), [Some(Hit::Key(1)), Some(Hit::Key(1)), None, None]);
    assert!(CAMERA_X + b.right + 12.0 - (CAMERA_X + REST.w + 4.0) >= 48.0, "wide enough for a finger");
}

/// Two at once: the bead reaches only as far as it needs to on each side, the drop hangs 15 beside it, and all of it is on the glass.
#[test]
fn two_at_once_stand_beside_each_other() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    for s in [Say::word("Working", With::Share(64)).opens("/apps/agent"), Say::word("Thinking", With::Dots).opens("/apps/agent"), Say::timer(161), Say::note("Tide Table", "").share(64, "Tide Table").sign("ring:build"), Say::music("Tin roof", "Side A", true)] {
        let (shape, drop) = shape_of_two(&f, &s);
        let b = bead(&f, &s, true);
        assert!((drop - DROP - shape.x - shape.w - BESIDE).abs() < 0.01, "{s:?}");
        assert!(shape.x - shape.w > 24.0 && drop + DROP < 340.0, "{s:?}: from {} to {}", shape.x - shape.w, drop + DROP);
        assert!(b.end >= CAMERA_X + CAMERA + AIR_IN - 0.5 && (b.word.1 == 0.0 || b.word.0 + b.word.1 <= CAMERA_X - CAMERA - AIR_IN + 0.5), "{s:?}: the camera is free");
        assert!((shape.x - shape.w - (CAMERA_X - b.left)).abs() < 0.01 && b.left <= bead(&f, &s, false).left + 0.01);
    }
}

#[test]
fn beside_the_camera_stand_whole_words() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let said = |s: Say| bead_text(&f, &s);
    assert_eq!(said(Say::taps("Tapping Obskura", 270, 460)), "Tapping");
    assert_eq!(said(Say::looks("Looking")), "Looking");
    assert_eq!(said(Say::note("Tide Table is ready", "").sign("ring")), "Tide Table is");
    let cut = said(Say::note("My extraordinarily long name", ""));
    assert!(cut.starts_with("My extra") && cut.ends_with('\u{2026}'), "{cut}");
}
