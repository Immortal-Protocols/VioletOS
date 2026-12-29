//! Show a phone-only refusal on the affected card. Never delay the next tap.
use std::cell::Cell;
use std::time::Instant;

/// The cards with such keys.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Card {
    /// The official update (`update_card.rs`).
    Update,
    /// A system or an app from the Mac, and its sheet (`mac_offer.rs`).
    Mac,
}

thread_local! {
    static UNTIL: Cell<Option<(Card, Instant)>> = const { Cell::new(None) };
}

/// Whether the system's `answer` to a tap on this card is that it needs a hand.
pub fn wanted(card: Card, answer: &str) -> bool {
    let wanted = answer == violet::TOUCH_THE_PHONE;
    if wanted {
        println!("home: this needs a hand on the phone");
    }
    UNTIL.set(wanted.then(|| (card, Instant::now() + violet::HAND_NOTICE)));
    wanted
}

/// Asked as a key is tapped whose own command comes later, or is none of these: it was a hand.
pub fn here(card: Card) -> bool {
    !wanted(card, &violet::sys("update hand"))
}

/// What the card says meanwhile: its title and the line under it.
pub fn words(card: Card) -> Option<(&'static str, &'static str)> {
    UNTIL.get().filter(|(tapped, _)| *tapped == card).map(|_| violet::A_HAND_LINES)
}

/// The wait is over: true once, and the cards are drawn with their own words again.
pub fn over(now: Instant) -> bool {
    let over = UNTIL.get().is_some_and(|(_, t)| now >= t);
    if over {
        UNTIL.set(None);
    }
    over
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_shows_a_refusal_without_blocking_a_retry() {
        use Card::{Mac, Update};
        let touch = "error touch the phone";
        assert!(!wanted(Mac, "ok") && !wanted(Mac, "error not allowed") && !wanted(Mac, "") && words(Mac).is_none());
        for (tapped, other) in [(Mac, Update), (Update, Mac)] {
            assert!(wanted(tapped, touch) && words(tapped) == Some(violet::A_HAND_LINES));
            assert!(words(other).is_none(), "{other:?} was not tapped");
        }
        assert!(!over(Instant::now()) && words(Update).is_some());
        let later = Instant::now() + violet::HAND_NOTICE;
        assert!(over(later) && !over(later) && words(Update).is_none());
        assert!(wanted(Mac, touch) && !wanted(Mac, "ok") && words(Mac).is_none(), "a hand did it");
    }
}
