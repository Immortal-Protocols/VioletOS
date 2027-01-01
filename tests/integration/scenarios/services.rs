//! Calls to other services leave the Open Runtime in one place
//! (runtime/open/services.rs). Its table and rule are tested beside it; this
//! reads the shipped sources for a call that goes round it.

/// Every Rust file of the Open Runtime itself (not its tests).
fn sources() -> Vec<(String, String)> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir("runtime/open").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            all.push((path.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&path).unwrap()));
        }
    }
    assert!(all.len() > 100, "run from the repository's root");
    all
}

/// Does this line call an endpoint itself: `.call(` on a slot, or the symbol under it?
fn calls_out(line: &str) -> bool {
    line.contains("ipc_call")
        || line.contains("Message::call")
        || line.match_indices(".call(").any(|(at, _)| line[at..].split(')').next().unwrap().to_lowercase().contains("slot"))
}

#[test]
fn no_file_calls_a_service_but_through_services_rs() {
    for (name, text) in sources() {
        let lines: Vec<&str> = text.lines().collect();
        let found: Vec<usize> = (0..lines.len()).filter(|&i| calls_out(lines[i])).collect();
        match name.as_str() {
            // The one call there is.
            "services.rs" => {
                assert_eq!(found.len(), 1, "services.rs: {found:?}");
                assert_eq!(lines[found[0]].trim(), "m.call(s.slot())");
            }
            // data.rs is also the file bridge's source (services/files), a
            // process with its own Runtime endpoint: that build's one call.
            "data.rs" => {
                assert_eq!(found.len(), 1, "data.rs: {found:?}");
                let at = found[0];
                assert_eq!(lines[at].trim(), "m.call(super::super::sys::SLOT_RUNTIME)");
                assert!(lines[at - 3..at].iter().any(|l| l.trim() == "#[cfg(files_bridge)]"), "data.rs: the bridge's call is in the Open Runtime's build");
            }
            _ => assert!(found.is_empty(), "{name}:{} calls a service itself: {}", found[0] + 1, lines[found[0]].trim()),
        }
    }
}

#[test]
fn the_scan_sees_the_calls_it_is_for() {
    assert!(calls_out("let r = m.call(sys::SLOT_DISPLAY);"));
    assert!(calls_out("Message::new(POLL, 0, t).call(super::super::sys::SLOT_RUNTIME)"));
    assert!(calls_out("m.call(SLOT)"));
    assert!(calls_out("m.call(s.slot())"));
    assert!(calls_out("unsafe { ipc_call(slot, &mut m) }"));
    assert!(!calls_out("let r = with(|l| l.call(m));"));
    assert!(!calls_out("services::call(Service::Display, m)"));
}
