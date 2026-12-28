//! What is done while the pages go on. A file is written: storage is another program, and what draws does not wait for it. One thread does
//! all of that, one file after the other, so what was written last is what stays.
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;

pub fn write(file: String, text: String) {
    // (on a computer at once: there it is a test that reads it next)
    if cfg!(not(target_env = "musl")) {
        return put(&file, &text);
    }
    static THREAD: OnceLock<Sender<(String, String)>> = OnceLock::new();
    let to = THREAD.get_or_init(|| {
        let (to, files) = channel::<(String, String)>();
        std::thread::spawn(move || files.into_iter().for_each(|(file, text)| put(&file, &text)));
        to
    });
    let _ = to.send((file, text));
}

/// All of it or nothing: a phone may lose its power at any time.
fn put(file: &str, text: &str) {
    let part = format!("{file}.new");
    if std::fs::write(&part, text).is_ok() {
        let _ = std::fs::rename(part, file);
    }
}
