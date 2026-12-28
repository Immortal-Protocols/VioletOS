//! "Your GitHub name": the page one types it on, from the leaderboard and from one's own page. (It was a key that did nothing until 27 December.) It is kept on the phone alone, as a
//! setting of Missions' own, and says which of the builders one is.
use std::time::{Duration, Instant};
use violet::{
    faceplate::{kit, studio as st, Typography},
    keyboard::{Key, Keyboard},
    select::Field,
    shop::parts as p,
    Canvas, Fonts, Rect,
};

/// GitHub's own rule: letters, figures and single hyphens, 39 at the most.
const MOST: usize = 39;
const SAYS: &str = "It shows your place on the leaderboard and stays on this phone.";
const FIELD: [f32; 3] = [st::EDGE, st::BELOW, kit::W];

pub struct Who {
    pub typed: String,
    field: Field,
    keys: Keyboard,
    fonts: Fonts,
    /// The keyboard has the finger that is down.
    on_keys: bool,
}

impl Who {
    pub fn new() -> Who {
        let field = Field::new(MOST);
        field.awake(false);
        Who { typed: String::new(), field, keys: keyboard(), fonts: Fonts::faceplate(), on_keys: false }
    }
    /// The page is about to come, with the name that is known.
    pub fn begin(&mut self, name: &str) {
        (self.typed, self.keys, self.on_keys) = (name.into(), keyboard(), false);
        self.field.clear();
        self.field.awake(false);
    }
    /// It is there: its keyboard comes up, and the caret stands behind the name.
    pub fn arrived(&mut self) {
        self.field.at_end();
        self.field.awake(true);
        self.keys.show();
    }
    /// Whether GitHub could have somebody of that name.
    pub fn may_be(name: &str) -> bool {
        !name.is_empty() && name.len() <= MOST && !name.starts_with('-') && !name.ends_with('-') && !name.contains("--") && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    }

    pub fn draw(&self, cv: &mut Canvas, f: &Typography) {
        self.field.dark(violet::faceplate::look().settings.dark_appearance());
        self.field.around(cv, f, &self.typed, |cv| {
            kit::field(cv, f, FIELD, "", "octocat", &self.typed, kit::Writes::Field);
            for (n, line) in p::pretty(f, SAYS, kit::LINE_END - st::COLUMN).iter().enumerate() {
                f.label(cv, p::body(), line, st::COLUMN, st::BELOW + st::SEARCH_H + st::UNDER + 20.0 * n as f32, p::SOFT);
            }
        });
        if self.keys.in_view() {
            self.keys.draw(cv, &self.fonts);
        }
    }

    /// A touch, in device pixels. True: it was the keyboard's or the field's.
    pub fn touch(&mut self, kind: u16, x: i32, y: i32) -> (bool, Option<String>) {
        use violet::device::{TOUCH_DOWN, TOUCH_UP};
        if self.on_keys || kind == TOUCH_DOWN && self.keys.in_view() && y >= violet::keyboard::TOP {
            self.on_keys = kind != TOUCH_UP;
            let typed = self.typed.clone();
            let keys = self.keys.touch(kind, x, y, &typed);
            return (true, keys.into_iter().filter_map(|k| self.input(k)).last());
        }
        let (px, py) = (x as f32 / violet::faceplate::SCALE, y as f32 / violet::faceplate::SCALE);
        if kind == TOUCH_DOWN && !self.typed.is_empty() && kit::clears(FIELD[0], FIELD[2], px) && (FIELD[1]..FIELD[1] + st::SEARCH_H).contains(&py) {
            self.typed.clear();
            self.field.clear();
            return (true, None);
        }
        (self.field.touch(&mut self.typed, kind, px, py).is_some(), None)
    }
    /// A key. The name, when it is said to be done and can be one.
    pub fn input(&mut self, key: Key) -> Option<String> {
        if key == Key::Go {
            return Who::may_be(&self.typed).then(|| self.typed.clone());
        }
        self.field.press(&mut self.keys, key, &mut self.typed, MOST);
        self.typed.retain(|c| c.is_ascii_alphanumeric() || c == '-');
        None
    }

    /// One frame further. True: it is to be drawn again.
    pub fn step(&mut self, now: Instant) -> bool {
        let rises = self.keys.moving();
        if rises {
            self.keys.advance(now);
        }
        let (keys, redraw) = self.keys.tick();
        let typed = !keys.is_empty();
        keys.into_iter().for_each(|k| drop(self.input(k)));
        self.field.step(&self.typed, &self.keys) || rises || redraw || typed
    }
    pub fn moving(&self) -> bool {
        self.keys.moving() || self.field.moving()
    }
    pub fn wait(&self) -> Option<Duration> {
        let tick = self.keys.next_tick().map(|at| at.saturating_duration_since(Instant::now()));
        [tick, Some(self.field.wait())].into_iter().flatten().min()
    }
    /// Where only the caret is another than was drawn.
    pub fn lives(&self) -> Option<Rect> {
        self.field.lives(&self.typed).into_iter().reduce(|a, b| a.union(b))
    }
}

fn keyboard() -> Keyboard {
    Keyboard::with_action("save").without_emoji().without_words().leading()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_github_could_have() {
        assert!(["octocat", "Leanderlorenzo", "a-b", "x1"].iter().all(|n| Who::may_be(n)));
        assert!(["", "-a", "a-", "a--b", "a b", "ä", &"a".repeat(40)].iter().all(|n| !Who::may_be(n)));
    }

    #[test]
    fn what_no_name_can_hold_is_not_written_and_save_gives_the_name() {
        let mut who = Who::new();
        who.begin("octo");
        who.arrived();
        for c in "@ cat!".chars() {
            assert_eq!(who.input(if c == ' ' { Key::Space } else { Key::Typed(c) }), None);
        }
        assert_eq!(who.typed, "octocat");
        assert_eq!(who.input(Key::Go), Some("octocat".into()));
        who.begin("");
        assert_eq!(who.input(Key::Go), None, "nobody has no name");
    }
}
