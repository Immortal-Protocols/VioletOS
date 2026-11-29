//! HFP 1.8's service level connection, both roles: the audio gateway (the
//! phone) answering a hands-free unit's AT commands, and the hands-free
//! unit's side of the same exchange, as HFP 1.8 section 4.2.1 lays it out:
//! supported features, available codecs, the indicators and their values,
//! indicator events on, call hold. Then the gateway reports indicator
//! changes (+CIEV). Calls and the SCO audio link are not here: VioletOS has
//! no cellular modem, and the controller's SCO path is not set up
//! (README.md). Pure: AT text in, AT text out.
use alloc::string::String;
use alloc::vec::Vec;

/// The gateway's features: three-way calling (bit 0), codec negotiation (9).
pub const AG_FEATURES: u32 = 1 << 0 | 1 << 9;
/// The hands-free unit's: three-way calling (1), codec negotiation (7).
pub const HF_FEATURES: u32 = 1 << 1 | 1 << 7;

/// The gateway's indicators, in order, with their ranges.
pub const INDICATORS: [(&str, &str); 7] = [
    ("service", "(0,1)"),
    ("call", "(0,1)"),
    ("callsetup", "(0-3)"),
    ("callheld", "(0-2)"),
    ("signal", "(0-5)"),
    ("roam", "(0,1)"),
    ("battchg", "(0-5)"),
];

fn num(s: &str) -> Option<u32> {
    s.trim().parse().ok()
}

/// The audio gateway.
pub struct Gateway {
    pub values: [u8; 7],
    pub hf_features: Option<u32>,
    pub codecs: Vec<u32>,
    /// Indicator events on (AT+CMER=3,0,0,1).
    pub events: bool,
    /// The service level connection is up.
    pub slc: bool,
    buffer: String,
}

impl Gateway {
    pub fn new() -> Gateway {
        // No cellular service, no call; battery from Power.
        Gateway { values: [0, 0, 0, 0, 0, 0, 5], hf_features: None, codecs: Vec::new(), events: false, slc: false, buffer: String::new() }
    }
    fn reply(lines: &[&str]) -> Vec<u8> {
        let mut s = String::new();
        for l in lines {
            s.push_str("\r\n");
            s.push_str(l);
            s.push_str("\r\n");
        }
        s.into_bytes()
    }
    fn three_way(&self) -> bool {
        self.hf_features.is_some_and(|f| f & 2 != 0) && AG_FEATURES & 1 != 0
    }
    /// Bytes from the hands-free unit (AT commands end with CR): the answer.
    pub fn receive(&mut self, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        self.buffer.push_str(&String::from_utf8_lossy(data));
        while let Some(end) = self.buffer.find('\r') {
            let line: String = self.buffer.drain(..=end).collect();
            out.extend(self.command(line.trim()));
        }
        if self.buffer.len() > 512 {
            self.buffer.clear();
        }
        out
    }
    fn command(&mut self, at: &str) -> Vec<u8> {
        let up = at.to_ascii_uppercase();
        if let Some(f) = up.strip_prefix("AT+BRSF=") {
            self.hf_features = num(f);
            return Self::reply(&[&alloc::format!("+BRSF: {}", AG_FEATURES), "OK"]);
        }
        if let Some(list) = up.strip_prefix("AT+BAC=") {
            self.codecs = list.split(',').filter_map(num).collect();
            // CVSD (1) is mandatory.
            return Self::reply(&[if self.codecs.contains(&1) { "OK" } else { "ERROR" }]);
        }
        match up.as_str() {
            "AT+CIND=?" => {
                let list: Vec<String> = INDICATORS.iter().map(|(n, r)| alloc::format!("(\"{n}\",{r})")).collect();
                Self::reply(&[&alloc::format!("+CIND: {}", list.join(",")), "OK"])
            }
            "AT+CIND?" => {
                let v: Vec<String> = self.values.iter().map(|v| alloc::format!("{v}")).collect();
                Self::reply(&[&alloc::format!("+CIND: {}", v.join(",")), "OK"])
            }
            "AT+CMER=3,0,0,1" | "AT+CMER=3,0,0,0" => {
                self.events = up.ends_with('1');
                // Without three-way calling on both sides the connection is up now.
                if !self.three_way() {
                    self.slc = self.events;
                }
                Self::reply(&["OK"])
            }
            "AT+CHLD=?" if self.three_way() => {
                self.slc = self.events;
                Self::reply(&["+CHLD: (0,1,2,3)", "OK"])
            }
            _ => Self::reply(&["ERROR"]),
        }
    }
    /// An indicator changed (1-based index): +CIEV, once events are on.
    pub fn indicate(&mut self, index: usize, value: u8) -> Vec<u8> {
        if index == 0 || index > self.values.len() {
            return Vec::new();
        }
        self.values[index - 1] = value;
        if !self.events {
            return Vec::new();
        }
        Self::reply(&[&alloc::format!("+CIEV: {},{}", index, value)])
    }
}

/// The hands-free unit's side: sends the set-up and reads the answers.
pub struct HandsFree {
    step: u8,
    pub ag_features: Option<u32>,
    pub indicators: Vec<String>,
    pub values: Vec<u8>,
    pub slc: bool,
    buffer: String,
    /// +CIEV updates heard: (index, value).
    pub updates: Vec<(usize, u8)>,
}

impl HandsFree {
    pub fn new() -> HandsFree {
        HandsFree { step: 0, ag_features: None, indicators: Vec::new(), values: Vec::new(), slc: false, buffer: String::new(), updates: Vec::new() }
    }
    /// The first command.
    pub fn start(&mut self) -> Vec<u8> {
        self.step = 1;
        alloc::format!("AT+BRSF={}\r", HF_FEATURES).into_bytes()
    }
    fn both_codecs(&self) -> bool {
        self.ag_features.is_some_and(|f| f & 1 << 9 != 0) && HF_FEATURES & 1 << 7 != 0
    }
    fn both_three_way(&self) -> bool {
        self.ag_features.is_some_and(|f| f & 1 != 0) && HF_FEATURES & 2 != 0
    }
    /// Bytes from the gateway: the next command, if any.
    pub fn receive(&mut self, data: &[u8]) -> Vec<u8> {
        self.buffer.push_str(&String::from_utf8_lossy(data));
        let mut next = Vec::new();
        while let Some(end) = self.buffer.find("\r\n") {
            let line: String = self.buffer.drain(..end + 2).collect();
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(f) = line.strip_prefix("+BRSF: ") {
                self.ag_features = num(f);
            } else if let Some(list) = line.strip_prefix("+CIND: ") {
                if list.starts_with('(') {
                    self.indicators = list.split("(\"").skip(1).filter_map(|p| p.split('"').next()).map(String::from).collect();
                } else {
                    self.values = list.split(',').filter_map(num).map(|v| v as u8).collect();
                }
            } else if let Some(c) = line.strip_prefix("+CIEV: ") {
                let mut w = c.split(',');
                if let (Some(i), Some(v)) = (w.next().and_then(num), w.next().and_then(num)) {
                    self.updates.push((i as usize, v as u8));
                }
            } else if line == "OK" {
                let cmd = match self.step {
                    1 if self.both_codecs() => {
                        self.step = 2;
                        "AT+BAC=1,2\r"
                    }
                    1 | 2 => {
                        self.step = 3;
                        "AT+CIND=?\r"
                    }
                    3 => {
                        self.step = 4;
                        "AT+CIND?\r"
                    }
                    4 => {
                        self.step = 5;
                        "AT+CMER=3,0,0,1\r"
                    }
                    5 if self.both_three_way() => {
                        self.step = 6;
                        "AT+CHLD=?\r"
                    }
                    5 | 6 => {
                        self.step = 7;
                        self.slc = true;
                        ""
                    }
                    _ => "",
                };
                next.extend_from_slice(cmd.as_bytes());
            }
        }
        next
    }
}
