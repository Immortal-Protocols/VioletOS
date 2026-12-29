//! A test in a process of its own. The look, the phone that answers and what Home keeps are one for a whole process, so tests that wear or need them wait for each other; and those of Home's own loop (phone.rs) go in real time and mostly
//! wait. Each of them alone in a process shares nothing with anybody, and they all run at once.
use std::process::Command;

/// The first line of such a test: `if alone::ran() { return }`. True: it ran, over there, and all was well. (Over there, and where tests run one after the other anyway, it is false, and the test goes on.)
pub fn ran() -> bool {
    const THERE: &str = "HOME_ALONE";
    let name = std::thread::current().name().filter(|n| *n != "main").map(String::from);
    let (None, Some(name)) = (std::env::var_os(THERE), name) else { return false };
    let out = Command::new(std::env::current_exe().unwrap()).args([&name, "--exact", "--nocapture", "--include-ignored"]).env(THERE, "1").output().expect("a process of its own");
    let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    print!("{said}");
    assert!(out.status.success() && said.contains("1 passed"), "{name}, in a process of its own");
    true
}
