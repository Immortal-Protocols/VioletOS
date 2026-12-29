use super::*;

fn at(row: usize, col: usize, takes: usize) -> Place {
    Place { row, col, takes }
}
fn there(l: &Layout) {
    for (i, (w, p)) in l.0.iter().enumerate() {
        assert!(p.row < ROWS && p.col + p.takes <= COLS && (p.takes == ALL[*w].takes() || p.takes == WIDE && !ALL[*w].is_line()), "{l:?}");
        assert!(l.0[i + 1..].iter().all(|(o, q)| o != w && !q.touches(p)), "two in one place: {}", l.write());
    }
    assert_eq!(Layout::read(&l.write()).map(|r| r.write()), Some(l.write()), "it is read as it was written");
    assert!(violet::faceplate::look::is_controls(&l.write()), "a setting is one word, and Time Machine takes it: {}", l.write());
}

#[test]
fn it_is_written_as_one_word_and_read_again() {
    for text in ["wbnd-L-S", "-", "w..d", ".b-L--S", "wbnd-mtcp-L-S-okir-q", "w+b+-n.d+-L", ".w+"] {
        assert_eq!(Layout::read(text).unwrap().write(), text);
    }
    // (what is no arrangement: the phone is as it comes)
    for text in ["usual", "wbndm", "w+bn+", "+w", "w++", "wLbn", "ww", "w-x", "error", "", "w-b-n-d-m-t-c"] {
        assert_eq!(Layout::read(text), None, "{text}");
        assert_eq!(violet::faceplate::look::USUAL, "usual");
    }
    there(&Layout::default());
    // every letter is another's, and none is one of the two that say something else
    let letters: std::collections::BTreeSet<u8> = ALL.iter().map(|c| c.letter).collect();
    assert!(letters.len() == ALL.len() && !letters.contains(&b'.') && !letters.contains(&b'-'));
    assert!((ALL[NIGHT].does, ALL[LIGHT].does, ALL[SOUND].does) == (Does::Night, Does::Line(0), Does::Line(1)));
}

#[test]
fn others_give_way_and_no_more_than_they_have_to() {
    let usual = Layout::default();
    // two keys change places, the others stay
    assert_eq!(usual.moved(0, at(0, 3, 1)).unwrap().write(), "dbnw-L-S");
    assert_eq!(usual.moved(3, at(0, 1, 1)).unwrap().write(), "wdnb-L-S");
    // a line and the row of keys change places
    assert_eq!(usual.moved(SOUND, at(0, 0, 4)).unwrap().write(), "S-L-wbnd");
    assert_eq!(usual.moved(LIGHT, at(2, 0, 4)).unwrap().write(), "wbnd-S-L");
    // into a free place nobody moves
    assert_eq!(usual.moved(1, at(3, 0, 1)).unwrap().write(), "w.nd-L-S-b");
    // whatever is moved wherever: nothing is lost, and nothing stands on anything
    for text in ["wbnd-L-S", "w..d-L-S-mt", "wbnd-mtcp-L-S-okir-qea", "L-S", ".b.d-L-..m"] {
        let l = Layout::read(text).unwrap();
        for (what, _) in l.all() {
            for to in places(ALL[*what].takes()) {
                let Some(m) = l.moved(*what, to) else { continue };
                there(&m);
                assert!(m.all().len() == l.all().len() && m.of(*what) == Some(to), "{text}: {what} to {to:?}");
            }
            assert_eq!(l.moved(*what, l.of(*what).unwrap()).unwrap().write(), l.write(), "to its own place: nothing");
        }
    }
}

#[test]
fn put_back_as_it_was_it_is_the_same() {
    let usual = Layout::default();
    let there_and_back = usual.moved(0, at(0, 3, 1)).unwrap().moved(0, at(0, 0, 1)).unwrap();
    assert!(there_and_back.write() == usual.write() && there_and_back == usual && usual.without(3) != usual);
}

#[test]
fn one_gets_wide_and_the_next_gives_way() {
    let usual = Layout::default();
    // to the right of where it is, what stood there goes to the nearest place there is
    assert_eq!(usual.sized(0, WIDE).unwrap().write(), "w+nd-L-S-.b");
    assert_eq!(usual.without(1).sized(0, WIDE).unwrap().write(), "w+nd-L-S");
    // at the row's end it grows to the left, and gets small again with the end that stood
    assert_eq!(usual.without(2).sized(3, WIDE).unwrap().write(), "wbd+-L-S");
    assert_eq!(usual.without(2).sized(3, WIDE).unwrap().sized(3, 1).unwrap().write(), "wb.d-L-S");
    assert_eq!(usual.sized(LIGHT, WIDE), None);
    // all of them wide, wherever one is moved: nothing is lost
    let mut l = Layout::read("wbnd-L-mtcp").unwrap();
    for what in [0, 1, 2, 3, 6, 7] {
        l = l.sized(what, WIDE).unwrap();
        there(&l);
    }
    assert_eq!(l.all().len(), 9);
    for to in places(WIDE) {
        if let Some(m) = l.moved(0, to) {
            there(&m);
            assert_eq!(m.all().len(), 9);
        }
    }
}

#[test]
fn one_more_finds_a_place_and_all_of_them_do() {
    assert_eq!(Layout::read("w..d-L").unwrap().with(6).unwrap().write(), "wm.d-L");
    assert_eq!(Layout::read("-").unwrap().with(LIGHT).unwrap().write(), "L");
    let mut l = Layout::read("-").unwrap();
    for what in 0..ALL.len() {
        l = l.with(what).unwrap_or_else(|| panic!("no room for {}", ALL[what].title));
        there(&l);
    }
    assert_eq!(l.all().len(), ALL.len());
    // (gaps everywhere, and a line that needs a row for itself)
    let l = Layout::read("w...-b...-n...-d...-m...-t...").unwrap().with(LIGHT).unwrap();
    assert_eq!(l.write(), "wbnd-mt-L");
    there(&l);
}
