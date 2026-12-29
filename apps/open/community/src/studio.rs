//! Community in the phone's own look (Studio), made of the parts every application has (violet::faceplate::kit).
//!
//! - **The Earth**: how many people build this system as the figure, the globe, and under it who it was last, or who was touched. (That stood in a tile, which looked like a row to touch.)
//! - **Contributors**: everybody, who did the most first.
use super::*;
use violet::{
    faceplate::{kit, studio as st, touch::Pressed},
    shop::parts::{self as p, Look},
};

pub fn on() -> bool {
    st::on()
}

const KEY_TOP: f32 = kit::FOOT_KEY[1];
/// The two lines under the globe.
const SAYS_TOP: f32 = KEY_TOP - st::APART - 42.0;
/// The first row of the list.
const ROWS_TOP: f32 = st::BELOW + kit::UNDER_NAME;
const PAGE_END: f32 = 24.0;

/// The globe's room: all there is between the figure and those two lines.
pub fn globe_room() -> (f32, f32, f32, f32) {
    let top = st::BELOW + st::FIGURE_H + 8.0;
    (st::EDGE, top, kit::W, SAYS_TOP - 8.0 - top)
}
pub fn most_scroll(count: usize) -> f32 {
    (ROWS_TOP + count as f32 * (st::ROW_H + st::GAP) - st::GAP + PAGE_END - 800.0).max(0.0)
}

/// How long ago, in words.
fn ago(seconds: i64) -> String {
    let of = |n: i64, one: &str| format!("{n} {one}{} ago", if n == 1 { "" } else { "s" });
    match seconds.max(0) {
        0..=49 => "just now".into(),
        s @ 50..=3599 => of(((s as f64 / 60.0).round() as i64).max(1), "minute"),
        s if s < 48 * 3600 => of((s as f64 / 3600.0).round() as i64, "hour"),
        s => of((s as f64 / 86400.0).round() as i64, "day"),
    }
}
/// Where somebody is, and when they were at work last.
fn state(person: &Person, now: i64) -> String {
    let when = if person.on(now) { "at work now".to_string() } else { format!("last at work {}", ago(now - person.last)) };
    let all: Vec<String> = person.place.iter().map(|p| p.name.clone()).chain([when]).collect();
    let line = all.join(", ");
    line[..1].to_uppercase() + &line[1..]
}

impl Community {
    /// How a key stands under the finger.
    fn stands(&self, target: Target) -> Pressed {
        self.fades.see(Some(self.pressed).filter(|t| matches!(t, Target::Contributors | Target::Back)));
        self.fades.of(target)
    }

    pub fn s_words(&self, now: i64) -> Words {
        let work = match self.at_work(now) {
            0 => String::new(),
            n => format!(", {n} at work now"),
        };
        let line = format!("{} this system{work}", if self.people.len() == 1 { "person builds" } else { "people build" });
        match self.chosen.or_else(|| people::latest(&self.people)).map(|i| &self.people[i]) {
            Some(p) => Words { now: line, who: p.name.clone(), what: state(p, now), number: String::new(), lit: p.on(now) },
            None => Words { now: line, who: String::new(), what: "Nobody yet".into(), number: String::new(), lit: false },
        }
    }

    pub fn s_main(&self, cv: &mut Canvas, f: &Typography, words: &Words) {
        cv.in_the_dark(fp::look::exchanged());
        st::page(cv);
        kit::name(cv, f, "Community", 0.0, st::NAME_TOP);
        kit::figure(cv, f, [&people::grouped(self.people.len() as u64), ""], &words.now, 0.0, st::BELOW);
        self.draw_globe(cv);
        let room = kit::LINE_END - st::COLUMN;
        p::mid(cv, f, p::title(), &f.fit(p::title(), &words.who, room), 180.0, SAYS_TOP, p::INK);
        p::mid(cv, f, p::body(), &f.fit(p::body(), &words.what, room), 180.0, SAYS_TOP + 22.0, p::SOFT);
        kit::key(cv, f, kit::FOOT_KEY, "Contributors", Look::DARK, self.stands(Target::Contributors), |cv, x, y, side, ink| fp::icon(cv, "people", x, y, side, ink));
    }

    pub fn s_list(&self, cv: &mut Canvas, f: &Typography, now: i64) {
        cv.in_the_dark(fp::look::exchanged());
        // (at the list's offset on whole device pixels, its words moved with it)
        let off = fp::snap(self.scroll.offset());
        let soft = fp::edges::Page::new().head(st::HEAD_END, off).under(cv);
        st::page(cv);
        let seen = cv.clip();
        cv.shifted(-fp::px(off), |cv| {
            kit::name(cv, f, "Contributors", 0.0, st::NAME_TOP - off);
            let all: u64 = self.people.iter().map(|p| p.n as u64).sum();
            kit::group(cv, f, &format!("{} people", self.people.len()), 0.0, st::BELOW - off);
            kit::ends(cv, f, &format!("{} contributions", people::grouped(all)), 0.0, st::BELOW - off, p::SOFT);
            for (n, &i) in people::ranked(&self.people).iter().enumerate() {
                let y = ROWS_TOP + n as f32 * (st::ROW_H + st::GAP) - off;
                if !fp::bounds(st::EDGE, y, kit::W, st::ROW_H).touches(seen) {
                    continue;
                }
                let one = &self.people[i];
                kit::tile(cv, [st::EDGE, y, kit::W, st::ROW_H], st::TILE);
                let number = people::grouped(one.n as u64);
                f.label_end(cv, p::body(), &number, kit::LINE_END, y + (st::ROW_H - 20.0) / 2.0, p::SOFT_TILE);
                let room = kit::LINE_END - f.width(p::body(), &number) - st::BESIDE - st::COLUMN;
                kit::lines(cv, f, [y, st::ROW_H], st::COLUMN, room, &[(&one.name, p::INK), (&state(one, now), p::SOFT_TILE)]);
            }
        });
        soft.lay(cv);
        kit::head_key(cv, kit::KEY_LEFT, "left", self.stands(Target::Back));
    }

    pub fn s_hit(&self, x: f32, y: f32) -> Target {
        match self.page {
            Page::Globe if kit::on_key(kit::FOOT_KEY, x, y) => Target::Contributors,
            Page::Globe if inside(globe_room(), x, y) => Target::Globe,
            Page::Globe => Target::None,
            Page::List if kit::head_hit(kit::KEY_LEFT, x, y) => Target::Back,
            Page::List => Target::List,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_it_was_last_is_said_in_plain_words() {
        assert_eq!([10, 60, 12 * 60, 3600, 5 * 3600, 3 * 86400].map(ago), ["just now", "1 minute ago", "12 minutes ago", "1 hour ago", "5 hours ago", "3 days ago"]);
        let mut one = Person { name: "Paper Lane".into(), n: 4, last: 0, place: Some(people::Place { name: "San Francisco".into(), lat: 37.8, lon: -122.4 }) };
        assert_eq!(state(&one, 60), "San Francisco, at work now");
        one.place = None;
        assert_eq!(state(&one, 7200), "Last at work 2 hours ago");
    }

    /// The figure, the globe, who it was and the key: each has its room, and the list ends clear of the glass.
    #[test]
    fn everything_on_the_page_has_its_room() {
        let (x, y, w, h) = globe_room();
        let ball = Ball::in_room(x, y, w, h);
        assert!(ball.cy - ball.r >= st::BELOW + st::FIGURE_H + 8.0 && ball.cy + ball.r <= SAYS_TOP - 8.0 && ball.r > 150.0, "{ball:?}");
        assert_eq!(KEY_TOP - (SAYS_TOP + 42.0), st::APART);
        assert_eq!((most_scroll(3), most_scroll(20)), (0.0, ROWS_TOP + 20.0 * 84.0 - 4.0 + PAGE_END - 800.0));
    }

    /// `SHOTS=DIR cargo test -p community pictures`: with DARK=1 in the dark.
    #[test]
    fn pictures() {
        use kit::shots;
        if !shots::wanted() {
            return;
        }
        let _look = super::super::tests::dressed(&[]);
        shots::wear(&[]);
        let now = 1_796_300_000;
        let place = |name: &str, lat, lon| Some(people::Place { name: name.into(), lat, lon });
        let mut all: Vec<Person> = [("Berlin", 52.5, 13.4), ("Lagos", 6.5, 3.4), ("Tokyo", 35.7, 139.7), ("Lima", -12.0, -77.0)].into_iter().enumerate().map(|(i, (at, lat, lon))| Person { name: ["Paper Lane", "Aleksandra Wisniewska-Kowalczyk of the harbour", "Jo", "north roof"][i].into(), n: 1432 / (i as u32 * 7 + 1), last: now - [120, 99_999, 300, 9_999][i], place: place(at, lat, lon) }).collect();
        all.extend((0..12).map(|i| Person { name: format!("Contributor {i}"), n: 12 - i, last: now - 86_400 * i64::from(i + 1), place: None }));
        let f = Typography::load();
        for (name, page, chosen, off) in [("1-globe", Page::Globe, None, 0.0), ("2-chosen", Page::Globe, Some(1), 0.0), ("3-list", Page::List, None, 0.0), ("4-list-scrolled", Page::List, None, 130.0)] {
            let mut app = Community::new(all.clone(), Some(0.5));
            app.tick(now);
            (app.page, app.chosen) = (page, chosen);
            app.scroll.resize(800.0, most_scroll(all.len()));
            app.scroll.set(off);
            let mut cv = Canvas::new(violet::W, violet::H);
            app.draw_page(&mut cv, &f, &app.words(now), now);
            shots::keep(&format!("community-{name}"), &cv);
        }
    }
}
