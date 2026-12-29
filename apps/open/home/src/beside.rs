//! What Home says to the phone and waits for no answer to: said beside the loop, in its order. The phone answers one question after the other, and what is installed (hold.rs `Knows`) takes it a tenth of a second: whoever asked anything meanwhile
//! waited for that, and Home stood still just as a tile was taken (28 December: "home: the loop stood 137 ms").
use std::sync::{mpsc, OnceLock};

type Says = Box<dyn FnOnce() + Send>;

pub fn says(what: impl FnOnce() + Send + 'static) {
    static TELLS: OnceLock<Option<mpsc::Sender<Says>>> = OnceLock::new();
    let tells = TELLS.get_or_init(|| {
        let (tells, hears) = mpsc::channel::<Says>();
        let thread = std::thread::Builder::new().name("home-says".into()).spawn(move || hears.into_iter().for_each(|says| says()));
        thread.ok().map(|_| tells)
    });
    match tells {
        Some(tells) => _ = tells.send(Box::new(what)),
        None => what(),
    }
}
