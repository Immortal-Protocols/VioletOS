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
                assert_eq!(lines[found[0]].trim(), "c.m().call(c.req.op.service.slot())");
                // And it takes only a `Call`, which only a named request makes.
                assert_eq!(lines[found[0] - 1].trim(), "pub fn call(c: Call) -> Message {");
                assert!(text.contains("const fn keyed(service: Service") && text.contains("const fn plain(service: Service"));
                assert!(!text.contains("pub const fn keyed(") && !text.contains("pub const fn plain(") && !text.contains("pub fn keyed(") && !text.contains("pub fn plain("));
            }
            // data.rs is also the file bridge's source (services/files), a
            // process with its own Runtime endpoint: that build's one call.
            "data.rs" => {
                assert_eq!(found.len(), 1, "data.rs: {found:?}");
                let at = found[0];
                assert_eq!(lines[at].trim(), "Message::new(r.0, r.1, value).with_arg(arg).call(super::super::super::sys::SLOT_RUNTIME)");
                let module = lines[..at].iter().rposition(|l| l.trim() == "mod lane {").unwrap();
                assert_eq!(lines[module - 1].trim(), "#[cfg(files_bridge)]", "data.rs: the bridge's call is in the Open Runtime's build");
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
    assert!(!calls_out("services::call(m)"));
}

/// The Sentinel's first look at a request (system/sentinel/process.rs
/// `run`): the badge contract, twice. The carrier first, then the question
/// in its frame: asking about apps and scoring are every runtime's; loading
/// the consent store, recording an answer, forgetting, exporting and
/// sealing are the system runtime's. A refusal is V_BAD, never silence.
#[test]
fn the_sentinel_answers_runtimes_only_and_each_the_questions_the_contract_gives_it() {
    use crate::open::policy::wire as sentinel;
    use crate::open::services::{admits_question, gate, Service, Tier};
    use crate::protocol::{Message, EXECUTE};
    let src = std::fs::read_to_string("system/sentinel/process.rs").unwrap();
    let lp = &src[src.find("    loop {").unwrap()..];
    let gated = lp.find("contract::gate(Service::Sentinel, caller, &m)").expect("the loop asks the gate");
    let asked = lp.find("contract::services::admits_question(caller, frame[8])").expect("and the question");
    let served = lp.find("engine.serve(").unwrap();
    assert!(gated < asked && asked < served, "both checks come before the question is answered");
    assert!(!lp[..gated].contains("continue;"), "nothing is dropped before the gate");
    let carrier = Message::new(EXECUTE, sentinel::REQ_MAGIC, 1);
    assert!(matches!(gate(Service::Sentinel, 9, &carrier), Ok(Tier::Sys)));
    assert!(matches!(gate(Service::Sentinel, 10, &carrier), Ok(Tier::App)) && matches!(gate(Service::Sentinel, 11, &carrier), Ok(Tier::Jit)));
    for badge in [0, 3, 12, 24, 0x100] {
        assert!(gate(Service::Sentinel, badge, &carrier).is_err(), "badge {badge}");
        assert!(!admits_question(badge, sentinel::OP_ASK));
    }
    let every = [sentinel::OP_ASK, sentinel::OP_PATH, sentinel::OP_DEVICE, sentinel::OP_SYS, sentinel::OP_EXEC, sentinel::OP_SCORE];
    let system = [sentinel::OP_LOAD, sentinel::OP_RECORD, sentinel::OP_FORGET, sentinel::OP_EXPORT, sentinel::OP_SEAL, sentinel::OP_UNSEAL];
    for op in every {
        assert!(admits_question(9, op) && admits_question(10, op) && admits_question(11, op), "op {op}");
    }
    for op in system {
        assert!(admits_question(9, op) && !admits_question(10, op) && !admits_question(11, op), "op {op}");
    }
    // A byte that is no question is the system runtime's to get V_BAD for from the engine, and no other's to ask.
    assert!(admits_question(9, 0xee) && !admits_question(10, 0xee));
}
