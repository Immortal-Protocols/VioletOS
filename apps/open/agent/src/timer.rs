//! A timer asked of the agent ("timer 5 minutes", "set a timer for ninety seconds", "stop the timer") is the phone's own to
//! set: it does not go to the Mac. The top edge counts, rings and has Stop, and reads the words too, for Home's search as for
//! the agent (violet::top `wish`).
use violet::top::{self, Wish};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    For(u32),
    Stop,
}

/// What was asked, when it was a timer and nothing else: a longer request ("make a timer app") is the Mac's.
pub fn read(text: &str) -> Option<Asked> {
    Some(match top::wish(text, false)? {
        Wish::Timer(seconds) => Asked::For(seconds),
        Wish::StopTimer => Asked::Stop,
    })
}

/// How long, in words: "5 minutes", "1 minute 30 seconds".
pub fn long(seconds: u32) -> String {
    top::in_words(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timer_is_the_phones_and_everything_else_the_macs() {
        assert_eq!(read("timer 2"), Some(Asked::For(120)));
        assert_eq!(read("Set a timer for a minute and a half, please"), Some(Asked::For(90)));
        assert_eq!(read("Cancel my timer."), Some(Asked::Stop));
        for text in ["make a tea timer that rings twice", "build a timer app", "timer", "how long is 5 minutes", "5 minutes"] {
            assert_eq!(read(text), None, "{text}");
        }
        assert_eq!([300, 90, 4830].map(long), ["5 minutes", "1 minute 30 seconds", "1 hour 20 minutes 30 seconds"]);
    }
}
