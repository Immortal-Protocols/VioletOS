//! The day's plan and what Planiko does with it. Pure: no clock, no screen, no files.
//! Times are wall-clock minutes since 1970, so a day is `t / 1440`.

pub const DAY: i64 = 1440;
/// The hours in which Planiko looks for room by itself.
pub const OPENS: i64 = 8 * 60;
pub const CLOSES: i64 = 22 * 60;
pub const STEP: i64 = 15;
pub const LONGEST: i64 = CLOSES - OPENS;

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Priority {
    High,
    Normal,
    Low,
}

impl Priority {
    pub fn name(self) -> &'static str {
        ["High", "Normal", "Low"][self as usize]
    }
    pub fn next(self) -> Priority {
        [Priority::Normal, Priority::Low, Priority::High][self as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Planned,
    Running,
    Done,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    pub id: u32,
    pub title: String,
    pub start: i64,
    pub len: i64,
    /// An appointment: Planiko plans round it and never moves it by itself.
    pub fixed: bool,
    pub priority: Priority,
    pub state: State,
}

impl Event {
    pub fn end(&self) -> i64 {
        self.start + self.len
    }
    pub fn day(&self) -> i64 {
        self.start.div_euclid(DAY)
    }
    fn meets(&self, start: i64, end: i64) -> bool {
        self.start < end && start < self.end()
    }
    /// Whether auto-schedule may move it.
    fn loose(&self) -> bool {
        !self.fixed && self.state == State::Planned
    }
}

/// The next quarter of an hour, or this one if it is just now.
pub fn quarter(t: i64) -> i64 {
    (t + STEP - 1).div_euclid(STEP) * STEP
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Plan {
    pub events: Vec<Event>,
}

impl Plan {
    pub fn get(&self, id: u32) -> Option<&Event> {
        self.events.iter().find(|e| e.id == id)
    }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut Event> {
        self.events.iter_mut().find(|e| e.id == id)
    }
    pub fn free_id(&self) -> u32 {
        self.events.iter().map(|e| e.id).max().unwrap_or(0) + 1
    }
    pub fn running(&self) -> Option<&Event> {
        self.events.iter().find(|e| e.state == State::Running)
    }

    /// What stands on a day, in order. An event that runs past midnight is on both days.
    pub fn on(&self, day: i64) -> Vec<&Event> {
        let mut list: Vec<_> = self.events.iter().filter(|e| e.meets(day * DAY, (day + 1) * DAY)).collect();
        list.sort_by_key(|e| (e.start, e.id));
        list
    }

    /// What an event still ahead overlaps. What is done no longer takes time.
    pub fn clash(&self, id: u32) -> Option<&Event> {
        let e = self.get(id).filter(|e| e.state != State::Done)?;
        self.events.iter().find(|o| o.id != id && o.state != State::Done && o.meets(e.start, e.end()))
    }

    /// The first room for `len` minutes from `from` on, within the open hours, clear of
    /// everything `busy` counts.
    fn room(&self, from: i64, len: i64, busy: impl Fn(&Event) -> bool) -> i64 {
        let len = len.clamp(1, LONGEST);
        let mut at = quarter(from);
        loop {
            let day = at.div_euclid(DAY);
            at = at.max(day * DAY + OPENS);
            if at + len > day * DAY + CLOSES {
                at = (day + 1) * DAY + OPENS;
                continue;
            }
            match self.events.iter().filter(|e| busy(e) && e.meets(at, at + len)).map(Event::end).max() {
                Some(end) => at = quarter(end),
                None => return at,
            }
        }
    }

    pub fn room_for(&self, from: i64, len: i64, not: Option<u32>) -> i64 {
        self.room(from, len, |e| Some(e.id) != not && e.state != State::Done)
    }

    /// Move an event to the next room after where it is (or after now, if that has gone by).
    pub fn postpone(&mut self, id: u32, now: i64) -> Option<i64> {
        let e = self.get(id).filter(|e| e.state == State::Planned)?;
        let at = self.room_for((e.start + STEP).max(now), e.len, Some(id));
        self.get_mut(id)?.start = at;
        Some(at)
    }

    /// Check in: it starts now. What was running is checked out.
    pub fn check_in(&mut self, id: u32, now: i64) {
        if let Some(other) = self.running().map(|e| e.id).filter(|o| *o != id) {
            self.check_out(other, now);
        }
        if let Some(e) = self.get_mut(id).filter(|e| e.state == State::Planned) {
            e.start = now;
            e.state = State::Running;
        }
    }

    /// Check out: it took as long as it took.
    pub fn check_out(&mut self, id: u32, now: i64) {
        if let Some(e) = self.get_mut(id).filter(|e| e.state == State::Running) {
            e.len = (now - e.start).max(1);
            e.state = State::Done;
        }
    }

    /// Stop for now: the time spent is kept as done and what is left goes to the next room.
    /// Returns where. With nothing left it is a check out.
    pub fn pause(&mut self, id: u32, now: i64) -> Option<i64> {
        let e = self.get(id).filter(|e| e.state == State::Running)?.clone();
        self.check_out(id, now);
        let left = e.end() - now;
        if left <= 0 {
            return None;
        }
        let left = quarter(left);
        let at = self.room_for(now + STEP, left, None);
        self.events.push(Event { id: self.free_id(), start: at, len: left, state: State::Planned, ..e });
        Some(at)
    }

    /// Plan a day again from `now`: what is loose on it, and what was left behind on earlier
    /// days, goes into the first room there is, the most important first. Appointments, what is
    /// running and what is done stay. What does not fit goes on to the next days. Returns how
    /// many moved.
    pub fn auto(&mut self, day: i64, now: i64) -> usize {
        let today = now.div_euclid(DAY);
        let mut loose: Vec<_> = self.events.iter()
            .filter(|e| e.loose() && (e.day() == day || (day == today && e.day() < day)))
            .map(|e| (e.priority, e.start, e.id))
            .collect();
        loose.sort();
        let mut waiting: Vec<u32> = loose.iter().map(|l| l.2).collect();
        let from = now.max(day * DAY);
        let mut moved = 0;
        while !waiting.is_empty() {
            let id = waiting.remove(0);
            let (start, len) = self.get(id).map(|e| (e.start, e.len)).unwrap();
            let at = self.room(from, len, |e| e.id != id && e.state != State::Done && !waiting.contains(&e.id));
            if at != start {
                self.get_mut(id).unwrap().start = at;
                moved += 1;
            }
        }
        moved
    }

    // ------------------------------------------------------------ saved form

    /// One event a line, its fields apart by tabs, the title last.
    pub fn save(&self) -> String {
        let mut out = String::from("planiko 1");
        for e in &self.events {
            out += &format!("\n{}\t{}\t{}\t{}\t{}\t{}\t{}", e.id, e.start, e.len, e.fixed as u8, e.priority as u8, e.state as u8, e.title);
        }
        out
    }

    /// None when the text is not a plan this version can read whole: it is then left alone.
    pub fn load(text: &str) -> Option<Plan> {
        let mut lines = text.split('\n');
        if lines.next()? != "planiko 1" {
            return None;
        }
        let events = lines.map(|line| {
            let mut f = line.splitn(7, '\t');
            let mut n = || f.next()?.parse::<i64>().ok();
            let (id, start, len, fixed, priority, state) = (n()?, n()?, n()?, n()?, n()?, n()?);
            Some(Event {
                id: u32::try_from(id).ok()?,
                start,
                len: (len > 0).then_some(len)?,
                fixed: fixed == 1,
                priority: *[Priority::High, Priority::Normal, Priority::Low].get(usize::try_from(priority).ok()?)?,
                state: *[State::Planned, State::Running, State::Done].get(usize::try_from(state).ok()?)?,
                title: f.next()?.to_string(),
            })
        }).collect::<Option<Vec<_>>>()?;
        Some(Plan { events })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: i64 = 20_000;
    fn at(h: i64, m: i64) -> i64 {
        D * DAY + h * 60 + m
    }
    fn e(id: u32, start: i64, len: i64) -> Event {
        Event { id, title: format!("e{id}"), start, len, fixed: false, priority: Priority::Normal, state: State::Planned }
    }

    #[test]
    fn postpone_never_overlaps() {
        let mut p = Plan { events: vec![e(1, at(9, 0), 60), e(2, at(10, 0), 60), e(3, at(11, 30), 60)] };
        // half an hour between 2 and 3 is too little
        assert_eq!(p.postpone(1, at(8, 0)), Some(at(12, 30)));
        assert!(p.clash(1).is_none());
        // late in the evening it goes to tomorrow morning
        assert_eq!(p.postpone(1, at(21, 30)), Some(at(24 + 8, 0)));
    }

    #[test]
    fn check_in_and_out_keep_the_real_times() {
        let mut p = Plan { events: vec![e(1, at(9, 0), 60), e(2, at(10, 0), 60)] };
        p.check_in(1, at(9, 7));
        p.check_in(2, at(9, 40));
        let (one, two) = (p.get(1).unwrap(), p.get(2).unwrap());
        assert_eq!((one.start, one.len, one.state), (at(9, 7), 33, State::Done));
        assert_eq!((two.start, two.state), (at(9, 40), State::Running));
        p.check_out(2, at(9, 40));
        assert_eq!(p.get(2).unwrap().len, 1);
    }

    #[test]
    fn pause_moves_what_is_left() {
        let mut p = Plan { events: vec![e(1, at(9, 0), 60), e(2, at(9, 45), 60)] };
        p.check_in(1, at(9, 0));
        assert_eq!(p.pause(1, at(9, 20)), Some(at(10, 45)));
        let left = p.get(3).unwrap();
        assert_eq!((left.len, left.state, p.get(1).unwrap().len), (45, State::Planned, 20));
        p.check_in(2, at(9, 45));
        assert_eq!(p.pause(2, at(12, 0)), None); // it ran over: nothing is left
        assert_eq!(p.events.len(), 3);
    }

    #[test]
    fn auto_plans_round_appointments_by_priority() {
        let mut p = Plan { events: vec![e(1, at(9, 0), 60), e(2, at(9, 0), 60), e(3, at(10, 0), 60), e(4, at(7, 0) - DAY, 30)] };
        p.get_mut(3).unwrap().fixed = true;
        p.get_mut(2).unwrap().priority = Priority::High;
        assert_eq!(p.auto(D, at(8, 50)), 2); // the important one is in its place already
        assert_eq!(p.get(2).unwrap().start, at(9, 0));
        assert_eq!(p.get(3).unwrap().start, at(10, 0));
        assert_eq!(p.get(4).unwrap().start, at(11, 0)); // left behind yesterday
        assert_eq!(p.get(1).unwrap().start, at(11, 30));
        assert!(p.events.iter().all(|x| p.clash(x.id).is_none()));
        assert_eq!(p.auto(D, at(8, 50)), 0); // planned again, nothing moves
    }

    #[test]
    fn auto_spills_over_and_ends() {
        let mut p = Plan { events: (1..=6).map(|i| e(i, at(9, 0), 240)).collect() };
        p.events.push(e(7, at(9, 0), 5000)); // longer than any day
        p.auto(D, at(8, 0));
        assert!(p.events[..6].iter().all(|x| p.clash(x.id).is_none()));
        assert_eq!(p.get(4).unwrap().day(), D + 1);
    }

    #[test]
    fn saved_and_read_back() {
        let mut p = Plan { events: vec![e(1, at(9, 0), 60), e(2, -30, 15)] };
        p.events[0].title = "Caffè ☕".into();
        p.events[1].state = State::Done;
        assert_eq!(Plan::load(&p.save()), Some(p));
        assert_eq!(Plan::load(&Plan::default().save()), Some(Plan::default()));
        for bad in ["", "planiko 2", "planiko 1\n1\t2", "planiko 1\n1\t2\t0\t0\t0\t0\tx", "planiko 1\n1\t2\t3\t0\t9\t0\tx"] {
            assert_eq!(Plan::load(bad), None, "{bad}");
        }
    }
}
