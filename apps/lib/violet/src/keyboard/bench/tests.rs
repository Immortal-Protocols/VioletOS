use super::*;

fn lex() -> &'static Lexicon {
    lexicon::get().expect("apps/lib/violet/words/words.bin: python3 tools/build_words.py")
}

/// The owner, 28 December, on the phone: "leandef geht navh hajsd", and meant "Leander geht nach Hause".
#[test]
fn what_the_owner_typed_comes_out_right() {
    let mut mind = Mind::new(grid());
    let mut text = String::new();
    for w in ["leandef", "geht", "navh", "hajsd"] {
        text.push_str(w);
        let t = mind.think(lex(), &Learned::default(), &text, &[], For::Talk);
        space(&mut text, &t);
    }
    assert_eq!(text, "Leander geht nach Hause ");
    let (n, right, wrong) = real(lex(), &mut mind);
    assert!(right * 100 >= n * 94, "{right} of {n}: {wrong:#?}");
}

/// Of a hundred words two fast thumbs type about 77 right; right after the space are 95 of the lines nothing was ever set with, and of a thousand that were typed right at most five are made another word. (KEYBOARD_BENCH=FILE writes all of the count there.)
#[test]
fn of_a_hundred_words_typed_fast_ninety_five_are_right_after_the_space_and_what_was_right_stays() {
    for (slips, wide, least) in [(1.0, 1.0, 95.0), (0.0, 0.45, 99.4)] {
        let mut sum = Count::default();
        measure(lex(), true, slips, wide, 1).iter().for_each(|(_, c)| sum.add(c));
        assert!(sum.words > 800, "{}", sum.words);
        assert!(Count::share(sum.right + sum.nearly, sum.words) >= least, "{}", sum.say());
        assert!(Count::share(sum.spoiled, sum.clean) <= 0.5, "{}\n{:?}", sum.say(), sum.bad);
    }
    if let Ok(to) = std::env::var("KEYBOARD_BENCH") {
        std::fs::write(to, report(false)).unwrap();
    }
}

/// Numbers, addresses, links, code, names with an @, words with a large letter inside: they stay as they are.
#[test]
fn what_is_no_word_is_left_alone() {
    let mut mind = Mind::new(grid());
    for text in ["12.5", "a1", "me@hom", "www.exampl", "https://violt", "foo_ba", "/apps/not", "@leandr", "#schoen", "iPhne", "x=y", "C:\\dat", "8kg", "v26", "let mut ab.lenn"] {
        let t = mind.think(lex(), &Learned::default(), text, &[], For::Talk);
        assert_eq!(t.swaps, None, "{text}: {t:?}");
    }
}

#[test]
fn capitals_umlauts_and_apostrophes_come_by_themselves() {
    let mut mind = Mind::new(grid());
    for (typed, meant) in [
        ("das haus", "Das Haus"), ("ich gehe nach hause", "Ich gehe nach Hause"), ("fur dich", "Für dich"), ("das ist sehr schon", "Das ist sehr schön"), ("das weiss ich", "Das weiß ich"), ("ich dont know", "Ich don't know"),
        ("i dont know", "I don't know"), ("we cant wait", "We can't wait"), ("am montag", "Am Montag"), ("on monday", "On Monday"), ("leander und anna", "Leander und Anna"), ("die strasse ist gross", "Die Straße ist groß"),
        ("ich hatte gerne tee", "Ich hatte gerne Tee"), ("der haustürschlüssel", "Der Haustürschlüssel"), ("Das wochenende. ich komme", "Das Wochenende. Ich komme"), ("and i think", "And I think"),
    ] {
        let mut text = String::new();
        for w in typed.split(' ') {
            let word = w.trim_end_matches('.');
            text.push_str(word);
            let t = mind.think(lex(), &Learned::default(), &text, &[], For::Talk);
            space(&mut text, &t);
            if w.ends_with('.') {
                text.insert(text.len() - 1, '.');
            }
        }
        assert_eq!(text.trim_end(), meant);
    }
}

/// No word is proposed that nobody wants to read on their own keyboard; whoever writes one is not corrected.
#[test]
fn some_words_are_known_and_never_proposed() {
    let mut mind = Mind::new(grid());
    let never = ["shit", "fuck", "arsch", "fick", "bitch", "scheiße"];
    for word in never {
        for n in 1..word.chars().count() {
            let part: String = word.chars().take(n).collect();
            let t = mind.think(lex(), &Learned::default(), &part, &[], For::Careful);
            assert!(t.swaps.iter().chain(&t.more).all(|s| !never.contains(&s.word.to_lowercase().as_str())), "{part}: {t:?}");
        }
    }
    for word in ["shit", "fuck", "Arsch"] {
        assert_eq!(mind.think(lex(), &Learned::default(), &format!("so ein {word}"), &[], For::Talk).swaps, None, "{word}");
    }
    let fuel = mind.think(lex(), &Learned::default(), "what the fuvk", &[], For::Talk);
    assert!(fuel.swaps.iter().chain(&fuel.more).all(|s| !s.word.contains("fuck")), "{fuel:?}");
}

/// A word that was learned is one: it is not corrected, it is completed, and it is what a mistake in it is made into.
#[test]
fn a_word_it_has_learned_is_a_word() {
    let mut mind = Mind::new(grid());
    let mut l = Learned::default();
    let swap = |mind: &mut Mind, l: &Learned, text: &str| mind.think(lex(), l, text, &[], For::Talk).swaps.map(|s| s.word);
    l.keeps("Mogli");
    assert_eq!(swap(&mut mind, &l, "Das ist mogli").as_deref(), Some("Mogli"));
    assert_eq!(swap(&mut mind, &l, "Das ist Mogli"), None);
    assert_eq!(swap(&mut mind, &l, "Das ist mofli").as_deref(), Some("Mogli"));
    let t = mind.think(lex(), &l, "Das ist mog", &[], For::Talk);
    assert!(t.more.iter().chain(&t.swaps).any(|s| s.word == "Mogli"), "{t:?}");
    // what was taken back is not done again
    assert_eq!(swap(&mut mind, &l, "ich gehe navh").as_deref(), Some("nach"));
    l.takes_back("navh", "nach");
    assert_ne!(swap(&mut mind, &l, "ich gehe navh").as_deref(), Some("nach"));
}

/// What may come next, after a word and at the beginning; in the language that is being written.
#[test]
fn the_next_word_goes_with_what_was_written() {
    let mut mind = Mind::new(grid());
    for (text, one_of) in [("Guten ", &["Morgen", "Tag", "Abend"][..]), ("Ich gehe nach ", &["Hause"]), ("Happy ", &["birthday"]), ("Thank ", &["you"]), ("", &["Ich", "I", "Hallo", "Hey"])] {
        let t = mind.think(lex(), &Learned::default(), text, &[], For::Talk);
        assert!(t.more.iter().any(|s| one_of.contains(&s.word.as_str())) && t.swaps.is_none(), "{text:?}: {t:?}");
    }
}

/// All that is thought about one letter takes a millisecond of the Mac at most, for a word of any length and with all it can have learned. (Measured in the middle of a hundred: other tests run beside this one.)
#[test]
fn a_letter_takes_no_time() {
    let mut mind = Mind::new(grid());
    let mut l = Learned::default();
    for n in 0..500u32 {
        let w: String = (0..7).map(|i| (b'a' + ((n * 7 + i * i * 13 + n / 26) % 26) as u8) as char).collect();
        l.keeps(&w);
    }
    for text in ["ich habe die schreibtischsch", "we have an intern", "g"] {
        let mut all: Vec<Duration> = (0..60).map(|n| {
            // (one letter back and one on again: that is what a key costs)
            mind.think(lex(), &l, &text[..text.len() - 1], &[], For::Talk);
            let _ = n;
            let at = Instant::now();
            std::hint::black_box(mind.think(lex(), &l, text, &[], For::Talk));
            at.elapsed()
        }).collect();
        all.sort();
        assert!(all[all.len() / 2] < Duration::from_millis(if cfg!(debug_assertions) { 40 } else { 3 }), "{text}: {:?}", all[all.len() / 2]);
    }
}

#[test]
fn the_file_is_what_its_makers_say() {
    let l = lex();
    let words = l.size();
    assert!((55_000..65_000).contains(&words), "{words}");
    // (it is carried by the image, and by the source the Mac has: small)
    assert!(std::fs::metadata(concat!(env!("CARGO_MANIFEST_DIR"), "/words/words.bin")).unwrap().len() < 600_000);
    // every word is found by what is typed for it, and is written as the lists have it
    for id in (0..words as u16).step_by(37) {
        let text = l.text(id);
        let letters: Vec<u8> = text.chars().filter_map(typed_as).flatten().flatten().collect();
        let node = l.walk(letters.into_iter()).unwrap_or_else(|| panic!("{text}"));
        assert!(l.words(node).any(|w| w.0 == id), "{text}");
    }
    for (word, class) in [("Haustür", 2), ("schön", 5), ("Straße", 2), ("don't", 0), ("iPhone", 18), ("Müßiggang", 99), ("Österreich", 18), ("weiß", 0)] {
        let node = l.walk(word.chars().filter_map(typed_as).flatten().flatten());
        let found = node.and_then(|n| l.words(n).find(|w| l.text(w.0) == word));
        assert_eq!(found.is_some(), class != 99, "{word}");
    }
}
