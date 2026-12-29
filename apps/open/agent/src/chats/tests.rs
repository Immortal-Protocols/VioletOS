use super::*;

fn said(lines: &[(bool, &str)]) -> Lines {
    lines.iter().map(|(y, t)| (*y, t.to_string())).collect()
}
fn id(n: usize) -> String {
    format!("{n:032x}")
}

/// A chat that was taken up again had another identifier before, and is known on the Mac by both: that is kept with it, in the file of the one that goes on as well.
#[test]
fn a_chat_keeps_the_identifiers_it_had() {
    let dir = std::env::temp_dir().join(format!("agent-was-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (list, one) = (dir.join("chats.json").display().to_string(), dir.join("chat.json").display().to_string());
    let id = |n: usize| format!("{n:032x}");
    let mut chats = Chats { path: Some(list.clone()), ..Chats::default() };
    chats.keep(&id(3), "A map", 5, &[(true, "A map".into())]);
    chats.had(&id(3), &[id(1), id(2)]);
    chats.save("p").unwrap();
    assert_eq!(Chats::load(&list, "p").list, chats.list);
    let mut chat = crate::chat::Chat::new();
    (chat.path, chat.was) = (Some(one.clone()), vec![id(1), id(2)]);
    chat.save("p", &[(true, "A map".into())]).unwrap();
    assert_eq!(crate::chat::Chat::load(&one, "p").0.was, [id(1), id(2)]);
    chat.reset();
    assert!(chat.was.is_empty(), "a new one had none");
    // all of them go
    let path = dir.join("gone").display().to_string();
    let mut gone = Gone::load(&path);
    gone.add(&chats.list[0]);
    assert_eq!(Gone::load(&path).ids, [id(1), id(2), id(3)]);
    gone.done(&[&id(1), &id(2), &id(3)]);
    assert!(gone.ids.is_empty() && !std::path::Path::new(&path).exists());
    let _ = std::fs::remove_dir_all(dir);
}

/// One that is thrown away is out of the list and still in the file, in its place, until nobody can have it back any more.
#[test]
fn what_can_still_be_had_back_is_still_in_the_file() {
    let path = std::env::temp_dir().join(format!("agent-thrown-{}", std::process::id())).display().to_string();
    let mut chats = Chats { path: Some(path.clone()), ..Chats::default() };
    (1..=3).for_each(|n| chats.keep(&id(n), "A chat", n as i64, &said(&[(true, "Hello")])));
    let all = chats.list.clone();
    chats.throw(1);
    chats.save("p").unwrap();
    assert_eq!((chats.list.len(), &Chats::load(&path, "p").list), (2, &all));
    chats.bring();
    assert_eq!((&chats.list, chats.thrown.is_empty()), (&all, true));
    chats.throw(1);
    // (written down for the Mac, and the phone goes off before it is out of the file)
    let gone = Gone { ids: vec![all[1].id.clone()], ..Gone::default() };
    let mut later = Chats::load(&path, "p");
    assert!(later.list == all && later.without(&gone) && !later.without(&gone) && later.list == [all[0].clone(), all[2].clone()]);
    chats.thrown.clear();
    chats.save("p").unwrap();
    assert_eq!(Chats::load(&path, "p").list, [all[0].clone(), all[2].clone()]);
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_chat_is_named_by_its_first_words() {
    let name = |t: &str| title(&said(&[(false, "Hello"), (true, t)]));
    assert_eq!(name("why is my battery low?"), "Why is my battery low?");
    assert_eq!(name("Make a tea timer that rings twice and then keeps quiet"), "Make a tea timer that");
    assert_eq!(name("Mod https://github.com/ann/violet-droplet-volume for me"), "Mod violet-droplet-volume");
    assert_eq!(name("VioletOS Mission #178: Focus Timer\nCategory: Apps | Tier: Medium\nIssue: https://x"), "Focus Timer");
    assert_eq!(name("Stop. Then go on"), "Stop. Then go on");
    assert_eq!(name("   \n  timer\nfive"), "Timer");
    assert_eq!(title(&said(&[(false, "Hello")])), "");
    assert!(name(&"Donaudampfschifffahrtsgesellschaft".repeat(4)).chars().count() <= 40);
}

#[test]
fn twenty_are_kept_and_come_back_after_a_restart_only_for_their_pairing() {
    let path = std::env::temp_dir().join(format!("agent-chats-{}", std::process::id())).display().to_string();
    let mut c = Chats::load(&path, "pair-a");
    for n in 0..25 {
        c.keep(&id(n), "", n as i64, &said(&[(true, &format!("question {n}")), (false, "answer")]));
    }
    c.keep(&id(30), "", 99, &said(&[(false, "nobody asked")]));
    assert_eq!((c.list.len(), c.list[0].title.as_str(), c.list[19].at), (MOST, "Question 24", 5));
    // the one that is there already moves up and keeps its name
    c.keep(&id(10), "Question 10", 100, &said(&[(true, "question 10"), (false, "answer"), (true, "more")]));
    assert_eq!((c.list.len(), c.list[0].at, c.list[0].lines.len()), (MOST, 100, 3));
    c.save("pair-a").unwrap();
    let back = Chats::load(&path, "pair-a");
    assert_eq!(back.list, c.list);
    assert!(Chats::load(&path, "pair-b").list.is_empty() && Chats::load(&path, "").list.is_empty());
    // too much for one file: the oldest go, the newest stay
    let mut big = Chats { path: Some(path.clone()), ..Chats::default() };
    for n in 0..20 {
        big.keep(&id(n), "", n as i64, &said(&[(true, &"x".repeat(300_000))]));
    }
    big.save("pair-a").unwrap();
    let kept = Chats::load(&path, "pair-a").list;
    assert!(kept.len() < 20 && kept[0].at == 19, "{}", kept.len());
    big.forget();
    assert!(!std::path::Path::new(&path).exists() && big.list.is_empty());
}

#[test]
fn a_chat_taken_up_again_tells_the_mac_what_was_said() {
    let old = said(&[(true, "Make the drops bigger"), (false, "They are\ntwice as large.")]);
    let text = told(&old, "and slower");
    assert_eq!(text, "This goes on from an earlier chat of ours.\nI: Make the drops bigger\nYou: They are twice as large.\n\nNow: and slower");
    assert_eq!(told(&[], "and slower"), "and slower");
    // never more than the Mac takes, and the end of it rather than the beginning
    let long: Lines = (0..40).map(|n| (n % 2 == 0, format!("{n} {}", "ä".repeat(900)))).collect();
    for new in ["short".to_string(), "y".repeat(3900), "z".repeat(4096)] {
        let text = told(&long, &new);
        assert!(text.len() <= MESSAGE.max(new.len()) && text.ends_with(&new), "{}", text.len());
    }
    assert!(told(&long, "short").contains("39 ä") && !told(&long, "short").contains("I: 0 ä"));
}

#[test]
fn a_search_finds_words_anywhere_in_a_chat() {
    let lines = said(&[(true, "Why is my battery low?"), (false, "Maps was open for two hours")]);
    assert!(found("maps battery", "Battery", &lines) && found("", "Battery", &lines) && !found("maps music", "Battery", &lines));
}

#[test]
fn the_time_is_said_as_people_say_it() {
    let berlin = violet::CITIES.iter().position(|c| *c == "Berlin").unwrap();
    let now = violet::time::days_from_civil(2026, 12, 24) * 86_400 + 13 * 3600;
    assert_eq!(when(now - 3 * 3600, now, berlin), "11:00");
    assert_eq!(when(now - 15 * 3600, now, berlin), "Yesterday");
    // (the day alone: 26 December 2026 is a Saturday)
    let (noon, ago) = (1_798_286_400, |days: i64| day(1_798_286_400 - days * 86_400, 1_798_286_400, berlin));
    assert_eq!([ago(0), ago(1), ago(2), ago(6), ago(7), ago(24)], ["Today", "Yesterday", "Thursday", "Sunday", "19 December", "2 December"]);
    assert_eq!((day(0, noon, berlin), day(noon + 90_000, noon, berlin)), (String::new(), "Today".into()));
    assert_eq!(when(now - 5 * 86_400, now, berlin), "19 Dec");
}
