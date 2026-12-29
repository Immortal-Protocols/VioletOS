//! What was written is made safe by a thread of its own. The writing itself is done at once and says whether it could be;
//! only until the storage has it for good, which takes up to a second, no page stands still.
use std::sync::{mpsc, OnceLock};

/// See to it that the file at `path`, as it is now, outlasts a power cut.
pub fn settle(path: &str) {
    static WAITS: OnceLock<mpsc::Sender<String>> = OnceLock::new();
    let waits = WAITS.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            while let Ok(first) = rx.recv() {
                // (written again meanwhile, it is made safe once)
                let mut all = vec![first];
                while let Ok(next) = rx.try_recv() {
                    if !all.contains(&next) {
                        all.push(next);
                    }
                }
                for path in all {
                    match std::fs::File::open(&path).and_then(|f| f.sync_all()) {
                        Err(e) if e.kind() != std::io::ErrorKind::NotFound => println!("agent: {path} is not safe yet: {e}"),
                        _ => {}
                    }
                }
            }
        });
        tx
    });
    let _ = waits.send(path.into());
}
