//! What Missions says (faceplate os/apps/missions.js, 8 Dec): the missions open to build, the
//! Mac companion's under See all, the leaderboard (the draft's people) and what is built. The
//! words are the design's, word for word.

pub struct Mission {
    pub name: &'static str,
    pub kind: &'static str,
    pub points: u32,
    pub size: &'static str,
    pub icon: &'static str,
    pub text: &'static str,
    pub today: &'static str,
    pub builds: &'static str,
    /// One of the Mac companion's, shown under See all only.
    pub more: bool,
}

const fn m(name: &'static str, kind: &'static str, points: u32, size: &'static str, icon: &'static str, text: &'static str, today: &'static str, builds: &'static str, more: bool) -> Mission {
    Mission { name, kind, points, size, icon, text, today, builds, more }
}

pub const KINDS: [&str; 3] = ["Apps", "OS", "Security"];

/// The draft's six, then the Mac companion's (`MORE`): what See all adds.
pub const ALL: &[Mission] = &[
    m("Focus Timer", "Apps", 220, "Medium", "clock", "A timer for working in rounds.", "There is no timer on Violet to work in rounds.", "The round counting down large, one key to start and stop, and today\u{2019}s rounds counted under it.", false),
    m("Converter", "Apps", 120, "Small", "sliders", "Units and currencies, one field each way.", "To convert a unit you still need another phone.", "Two fields that answer each other as you type: length, weight, temperature, volume, and money at the last rates the phone fetched.", false),
    m("Keyboard", "OS", 140, "Small", "keys", "A better keyboard for the whole system.", "The keyboard has one layout and no accents.", "Accents on a long press, a row of numbers, and a layout for one hand, checked on the Moto G\u{2019}s screen.", false),
    m("Battery Monitor", "OS", 250, "Medium", "battery", "What uses the battery, and how long it will last.", "Violet shows the charge, but not what is using it or how long it will last.", "A page with the hours left, the charge over the day, and the apps that used the most.", false),
    m("File Safety", "Security", 480, "Boss", "file", "An app\u{2019}s files are its own, unless you share them.", "Apps can reach each other\u{2019}s files.", "A space of its own for every app; sharing a file is something you do, and the system checks every access, with tests that show an app can\u{2019}t read another\u{2019}s files.", false),
    m("App Sandbox", "Security", 300, "Medium", "box", "Every app runs with only what it asked for.", "An app\u{2019}s rights are declared, but not enforced everywhere.", "A sandbox for every app with its declared capabilities only, checked on every call, and a page in Settings that shows them.", false),
    m("Camera", "Apps", 450, "Medium", "camera", "An app to take, keep and show pictures.", "Violet can\u{2019}t take a picture yet. The phone has a camera, and nothing on it lets you use it.", "A live view, a round shutter key, and the last picture in the corner to open your pictures, kept on the phone.", true),
    m("Messages", "Apps", 400, "Medium", "message", "Write and read messages, with everyone you write to in one list.", "There is no way to write to someone from Violet.", "A list of the people you write to, newest first, and a conversation with a composer, on Bitchat\u{2019}s network, which Violet already speaks.", true),
    m("Offline Maps", "Apps", 280, "Medium", "pin", "Maps kept on the phone that work without a connection.", "Maps needs a connection; without one, there is nothing to look at.", "A region\u{2019}s map downloaded onto the phone and shown without a network: pan, zoom, and where you are.", true),
    m("Podcasts", "Apps", 250, "Small", "volume", "Follow shows, download episodes and listen.", "There is no way to follow a show on Violet.", "A show added by its feed, its episodes, downloaded and played, with your place kept.", true),
    m("Phone Internet", "OS", 800, "Boss", "wifi", "The modem, so the Moto G Play goes online by itself.", "The Moto G Play goes online only through another phone. Its own modem isn\u{2019}t used.", "A modem service that brings up the cellular radio, registers on the network and gives Violet a data connection of its own.", true),
    m("All Eight Cores", "OS", 700, "Boss", "grid", "The processor has eight cores. Violet should use every one.", "Violet doesn\u{2019}t use all eight cores yet.", "The other cores brought up in seL4 and the system above it, and work scheduled across all eight, with the proofs kept.", true),
    m("Bluetooth", "OS", 650, "Large", "bluetooth", "For headphones, keyboards and watches.", "Headphones, keyboards and watches can\u{2019}t connect: Bluetooth isn\u{2019}t brought up.", "A Bluetooth service for the handset\u{2019}s chip: pairing, audio out, and keyboards to start.", true),
    m("Verified Boot", "Security", 600, "Boss", "check", "The phone starts only software that is signed.", "The phone starts whatever is on it; nothing checks that the software is ours.", "A signature checked on everything the phone starts, from the first instruction on, and what isn\u{2019}t signed refused.", true),
    m("Encrypted Storage", "Security", 550, "Large", "lock", "Everything on the phone opens only with your key.", "What is kept on the phone can be read by anyone who takes its storage out.", "Everything encrypted at rest with a key only your unlock opens, and proof that the key never leaves the phone.", true),
];

/// The leaderboard (the draft's; the three real builders first).
pub const PEOPLE: &[(&str, u32)] = &[
    ("nskpaun", 26176), ("wonderdawg", 8686), ("tovalind", 4310), ("okonkwo-e", 3275), ("hjartarson", 2450), ("pmarsh", 1925), ("yusra-dev", 1410),
    ("kaito-n", 980), ("Leanderlorenzo", 630), ("bferreira", 455), ("adeyemi-o", 300), ("lumenk", 175), ("ziggy-r", 50),
];

/// What is built (the Mac companion's list): its name and its kind.
pub const BUILT: &[(&str, &str)] = &[
    ("Violet OS starts on the Moto G Play", "OS"), ("An agent that builds apps", "Apps"), ("The open app store", "Apps"),
    ("Pairing with your Mac", "OS"), ("Online through your other phone", "OS"), ("Violet Shield", "Security"), ("Twelve apps on Home", "Apps"),
];

/// The draft's missions (what the first page shows, and "still open" counts).
pub fn open() -> impl Iterator<Item = (usize, &'static Mission)> {
    ALL.iter().enumerate().filter(|(_, m)| !m.more)
}

/// A mission's id as the design keeps it (`name.toLowerCase().replace(/\W+/g, '-')`).
pub fn id(m: &Mission) -> String {
    let mut out = String::new();
    let mut gap = false;
    for ch in m.name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if gap {
                out.push('-');
            }
            gap = false;
            out.push(ch.to_ascii_lowercase());
        } else {
            gap = true;
        }
    }
    if gap {
        out.push('-');
    }
    out
}

/// Points as en-US writes them: 26,176.
pub fn pts(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// You on the leaderboard (`standing()`): your place (None when your name is not on it), your
/// points, the one just ahead, and what it takes to pass them.
pub struct Standing {
    pub at: Option<usize>,
    pub mine: u32,
    pub ahead: Option<(&'static str, u32)>,
    pub to_pass: u32,
}

pub fn standing(github: &str) -> Standing {
    let at = PEOPLE.iter().position(|(n, _)| n.eq_ignore_ascii_case(github));
    let mine = at.map_or(0, |i| PEOPLE[i].1);
    let ahead = match at {
        Some(0) => None,
        Some(i) => Some(PEOPLE[i - 1]),
        None => PEOPLE.last().copied(),
    };
    Standing { at, mine, ahead, to_pass: ahead.map_or(0, |(_, p)| p - mine + 1) }
}

/// What the agent is asked when a mission is taken on (`take()`).
pub fn brief(m: &Mission) -> String {
    if m.kind == "Apps" {
        format!("Mission: {}. {} Build it for my phone, then tell me how to share it to the store.", m.name, m.text)
    } else {
        format!("Mission: {}. {} This is work in Violet OS itself: give me a plan, and the prompt to hand to Claude or Codex in the repository.", m.name, m.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_points_are_the_designs() {
        assert_eq!(id(&ALL[0]), "focus-timer");
        assert_eq!(id(&ALL[11]), "all-eight-cores");
        assert_eq!(pts(26176), "26,176");
        assert_eq!(pts(980), "980");
        assert_eq!(pts(1000000), "1,000,000");
    }

    #[test]
    fn the_owner_is_ninth_and_351_short_of_kaito() {
        let st = standing("Leanderlorenzo");
        assert_eq!(st.at, Some(8));
        assert_eq!(st.mine, 630);
        assert_eq!(st.ahead.map(|a| a.0), Some("kaito-n"));
        assert_eq!(st.to_pass, 351);
        assert_eq!(standing("nskpaun").ahead, None);
    }
}
