//! What the sound plays on: the phone itself (or what is in its jack), or headphones. It is chosen in the phone's one box (faceplate::ask), over the page in either form; Music opens it with
//! `ui.settings output`. The check goes to another row only once the host has said so.
use super::*;
use fp::ask;

/// What is chosen, over the rows and on the page.
pub(super) const PLAYS: &str = "Play sound on";
/// No more rows than this: the last one leads to the page then.
const MOST: usize = 6;
/// Asked for as the page opens it waits for what there is to choose from: that is there so long after the bonds are, or else it does without after this.
const SOON: Duration = Duration::from_millis(60);
const LATE: Duration = Duration::from_millis(600);

#[derive(Clone, PartialEq, Debug)]
enum Way {
    Local,
    Headphones(String),
    /// Only the page can help: there are none yet, or more than fit here.
    Page,
}

#[derive(Default)]
pub(super) struct Picker {
    asked: Option<Instant>,
    told: Option<Instant>,
    /// What its rows are and say, while it stands there.
    ways: Vec<Way>,
    said: Vec<ask::Row>,
}
impl Picker {
    pub fn waits(&self) -> bool {
        self.asked.is_some()
    }
}

/// There can be only one pair at a time: while one is connected (or is about to be) it is that or the phone. The others are connected on the page.
fn ways(m: &Model) -> (Vec<Way>, Vec<ask::Row>) {
    let mut all = vec![(Way::Local, ask::Row::new(m.local()).check(!m.active))];
    let peers: Vec<&String> = match m.connected.as_ref().or(m.connecting.as_ref()) {
        Some(one) => vec![one],
        None => m.bonds.iter().filter(|b| b.audio).map(|b| &b.addr).collect(),
    };
    let fit = if peers.len() > MOST { MOST - 1 } else { peers.len() };
    all.extend(peers[..fit].iter().map(|addr| {
        let row = ask::Row::new(m.name(addr));
        let row = if m.connecting.as_ref() == Some(*addr) { row.at("Connecting") } else { row.check(m.active && m.connected.as_ref() == Some(*addr)) };
        (Way::Headphones((*addr).clone()), row)
    }));
    if fit < peers.len() || peers.is_empty() {
        all.push((Way::Page, ask::Row::new(if peers.is_empty() { "Find headphones" } else { "All devices" })));
    }
    all.into_iter().unzip()
}

impl App {
    pub fn show_output(&mut self) {
        self.output.asked = Some(Instant::now());
    }
    /// It comes up when it was asked for, and says what the host has said.
    pub(super) fn tick_output(&mut self) -> bool {
        if self.model.told && self.output.told.is_none() {
            self.output.told = Some(Instant::now());
        }
        let comes = match self.output.asked {
            Some(at) => at.elapsed() > LATE || self.output.told.is_some_and(|t| t.elapsed() > SOON),
            None => false,
        };
        if !comes && !self.pages.asks() {
            self.output.ways.clear();
        }
        if !comes && self.output.ways.is_empty() {
            return false;
        }
        let (ways, rows) = ways(&self.model);
        if comes {
            self.output.asked = None;
            self.pages.offer(PLAYS, rows.clone());
        } else if rows != self.output.said {
            self.pages.offers(rows.clone());
        } else {
            return false;
        }
        (self.output.ways, self.output.said) = (ways, rows);
        true
    }
    /// Row `n` of it was chosen.
    pub(super) fn plays_on(&mut self, n: usize) {
        let (m, way) = (&self.model, self.output.ways.get(n).cloned());
        match way {
            Some(Way::Local) if m.active => self.say("audio select speaker"),
            Some(Way::Headphones(_)) if m.connected.is_some() && !m.active => self.say("audio select headphones"),
            Some(Way::Headphones(addr)) if m.connected.is_none() => self.connect(&addr),
            Some(Way::Page) if m.ready && !self.scanning() => self.scan(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_there_is_to_choose_from_and_what_is_chosen() {
        let mut m = Model::default();
        let says = |m: &Model| ways(m).1.into_iter().map(|r| (r.word, r.value, r.check)).collect::<Vec<_>>();
        let row = |word: &str, value: &str, check: Option<bool>| (word.to_string(), value.to_string(), check);
        assert_eq!(says(&m), [row("This phone", "", Some(true)), row("Find headphones", "", None)]);
        m.line("audio bond a/p 42756473");
        m.line("audio bond b/p 53706561");
        m.wired = true;
        assert_eq!(says(&m), [row("Wired headphones", "", Some(true)), row("Buds", "", Some(false)), row("Spea", "", Some(false))]);
        // the check waits for the host
        m.line("audio connecting a/p");
        assert_eq!(says(&m), [row("Wired headphones", "", Some(true)), row("Buds", "Connecting", None)]);
        m.line("audio connected a/p");
        assert_eq!(says(&m), [row("Wired headphones", "", Some(true)), row("Buds", "", Some(false))]);
        m.line("audio active a/p");
        assert_eq!(says(&m), [row("Wired headphones", "", Some(false)), row("Buds", "", Some(true))]);
        m.line("audio disconnected a/p");
        for n in 2..9 {
            m.line(&format!("audio bond {n}/p 4275647{n}"));
        }
        let all = ways(&m);
        assert_eq!((all.0.len(), all.0.last(), all.1.last().unwrap().word.as_str()), (1 + MOST, Some(&Way::Page), "All devices"));
    }
}
