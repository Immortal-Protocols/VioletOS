//! Settings › Mobile data › Test the connection (faceplate os/apps/settings.js `nettest`): a
//! real test, run in its own thread when the page opens and on "Test again". It reaches the
//! host Missions and the Store already fetch from (raw.githubusercontent.com,
//! apps/open/missions/src/github.rs) the way they do, over the phone's own sockets and TLS
//! (fetch.rs, as Updates downloads): the name is looked up (the time it took), a connection
//! is made to it (one round trip), the Missions fallback page is fetched whole (the time a page
//! takes), then a file of a known size is read for as long as `DOWN_FOR` allows, and its
//! bytes over that time are the speed down. Nothing is sent but the requests: the speed up is
//! not measured (there is nothing to send it to).
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::fetch;

/// Keep the timing test on the same host as the map download.
pub const HOST: &str = "raw.githubusercontent.com";
/// The legacy Missions fallback is a stable sample page on this host.
pub const PAGE: &str = "/Immortal-Protocols/VioletOS/refs/heads/main/docs/missions.json";
/// A file of a known size for the speed down: Berlin's map from the same repository, 1.2 MB.
pub const FILE: &str = "/Immortal-Protocols/VioletOS/refs/heads/main/apps/lib/atlas/maps/berlin.vmap";
/// The file is read for this long at most; what came in that time is the speed.
const DOWN_FOR: Duration = Duration::from_secs(4);

/// What one step found: not yet, how long it took (ms), or that it failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Step {
    #[default]
    Waiting,
    Took(u32),
    Failed,
}

/// The test as it stands: each step's finding and the speed down (in tenths of a megabit a
/// second), and whether it still runs.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Outcome {
    pub running: bool,
    /// A test was started at least once since the page opened.
    pub started: bool,
    pub names: Step,
    pub trip: Step,
    pub page: Step,
    pub down: Option<u32>,
}

impl Outcome {
    /// The figure at the top of the page and its unit: the speed down, else the time a page
    /// took, else nothing.
    pub fn figure(&self) -> Option<(String, &'static str)> {
        if let Some(tenths) = self.down {
            let v = if tenths >= 100 { format!("{}", (tenths + 5) / 10) } else { format!("{}.{}", tenths / 10, tenths % 10) };
            return Some((v, "Mbps"));
        }
        match self.page {
            Step::Took(ms) if !self.running => Some((ms.to_string(), "ms")),
            _ => None,
        }
    }
}

impl Outcome {
    /// The answer in a few words, for the row or the box that asked. None: nobody asked, or it is still being found out.
    pub fn says(&self) -> Option<String> {
        if self.running || !self.started {
            return None;
        }
        let trip = if let Step::Took(ms) = self.trip { format!(", {ms} ms") } else { String::new() };
        Some(match (self.figure(), self.names) {
            (Some((value, unit)), _) if self.down.is_some() => format!("{value} {unit}{trip}"),
            (Some((value, unit)), _) => format!("A page took {value} {unit}"),
            (None, Step::Failed) => "No internet".into(),
            _ => "No answer".into(),
        })
    }
}

/// The test of the page: one at a time, its findings shared with the thread that runs it.
#[derive(Default)]
pub struct Test {
    shared: Arc<Mutex<Outcome>>,
}

impl Test {
    pub fn outcome(&self) -> Outcome {
        self.shared.lock().map(|o| o.clone()).unwrap_or_default()
    }

    /// Run it (again): a test that still runs goes on and is not started twice.
    pub fn start(&self) {
        {
            let Ok(mut o) = self.shared.lock() else { return };
            if o.running {
                return;
            }
            *o = Outcome { running: true, started: true, ..Outcome::default() };
        }
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            run(&shared);
            if let Ok(mut o) = shared.lock() {
                o.running = false;
            }
        });
    }
}

fn ms(since: Instant) -> u32 {
    since.elapsed().as_millis().min(u32::MAX as u128) as u32
}

fn set(shared: &Mutex<Outcome>, f: impl FnOnce(&mut Outcome)) {
    if let Ok(mut o) = shared.lock() {
        f(&mut o);
    }
}

fn run(shared: &Mutex<Outcome>) {
    #[cfg(target_os = "macos")]
    if let Some(fixed) = fixed() {
        set(shared, |o| *o = Outcome { running: false, ..fixed });
        return;
    }
    // the name: a lookup of its own, timed (musl keeps no cache: this is the network's answer)
    let t = Instant::now();
    let addr: Option<SocketAddr> = (HOST, 443).to_socket_addrs().ok().and_then(|mut a| a.next());
    let Some(addr) = addr else {
        set(shared, |o| (o.names, o.trip, o.page) = (Step::Failed, Step::Failed, Step::Failed));
        return;
    };
    set(shared, |o| o.names = Step::Took(ms(t)));
    // one round trip: a connection opened to it and closed
    let t = Instant::now();
    match TcpStream::connect(addr) {
        Ok(s) => {
            set(shared, |o| o.trip = Step::Took(ms(t)));
            drop(s);
        }
        Err(_) => {
            set(shared, |o| (o.trip, o.page) = (Step::Failed, Step::Failed));
            return;
        }
    }
    // a page: connected, TLS, asked for and read whole
    let t = Instant::now();
    let page = TcpStream::connect(addr).and_then(|s| fetch::Download::over(s, HOST, PAGE)).and_then(|mut d| {
        let mut buf = vec![0u8; 16 << 10];
        while d.read(&mut buf)? > 0 {}
        Ok(())
    });
    set(shared, |o| o.page = if page.is_ok() { Step::Took(ms(t)) } else { Step::Failed });
    if page.is_err() {
        return;
    }
    // the speed down: the file's bytes as they come, from the first byte of its body
    let Ok(mut d) = TcpStream::connect(addr).and_then(|s| fetch::Download::over(s, HOST, FILE)) else { return };
    let t = Instant::now();
    let mut buf = vec![0u8; 32 << 10];
    let mut got: u64 = 0;
    while t.elapsed() < DOWN_FOR {
        match d.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => got += n as u64,
            Err(_) => break,
        }
    }
    let secs = t.elapsed().as_secs_f64();
    if got >= 64 << 10 && secs > 0.0 {
        let tenths = (got as f64 * 8.0 / secs / 100_000.0).round() as u32;
        set(shared, |o| o.down = Some(tenths));
    }
}

/// On the Mac (tools/faceplate_host.py) a scene gives the findings itself, so its picture does
/// not depend on the Mac's own network: VIOLET_NETTEST="NAMES TRIP PAGE DOWN" (ms, ms, ms,
/// tenths of a Mbps; "-" for a step that failed).
#[cfg(target_os = "macos")]
fn fixed() -> Option<Outcome> {
    let text = std::env::var("VIOLET_NETTEST").ok()?;
    let mut w = text.split_whitespace();
    let step = |v: Option<&str>| match v {
        Some("-") | None => Step::Failed,
        Some(v) => v.parse().map(Step::Took).unwrap_or(Step::Failed),
    };
    let (names, trip, page) = (step(w.next()), step(w.next()), step(w.next()));
    let down = w.next().and_then(|v| v.parse().ok());
    Some(Outcome { running: false, started: true, names, trip, page, down })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_figure_is_the_speed_else_the_page_s_time() {
        let mut o = Outcome { started: true, names: Step::Took(21), trip: Step::Took(48), page: Step::Took(180), down: Some(304), running: false };
        assert_eq!(o.figure(), Some(("30".into(), "Mbps")));
        o.down = Some(57);
        assert_eq!(o.figure(), Some(("5.7".into(), "Mbps")));
        o.down = None;
        assert_eq!(o.figure(), Some(("180".into(), "ms")));
        o.running = true;
        assert_eq!(o.figure(), None, "not while it still runs");
        o.page = Step::Failed;
        o.running = false;
        assert_eq!(o.figure(), None);
    }
}
