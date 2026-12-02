use super::pages::{Section, Status};
use violet::{
    faceplate::{self as fp, Typography},
    keyboard::{Key, Keyboard, TOP},
    Canvas, Fonts,
};
pub fn back_key(cv: &mut Canvas, ink: u32) {
    fp::plate(cv, fp::bounds(12., 44., 32., 32.), fp::b().key);
    fp::icon(cv, "chevron-left", 20., 52., 16., ink);
}
#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    System(Section),
    Agent,
    OpenAgent,
    Home,
    Sound,
    Display,
    Brightness(u8),
    Battery,
    Unavailable,
}
struct Item {
    group: u8,
    label: &'static str,
    icon: &'static str,
    action: Action,
}
const ITEMS: [Item; 16] = {
    use Action::*;
    [
        Item {
            group: 0,
            label: "Wi-Fi",
            icon: "wifi",
            action: System(Section::Wifi),
        },
        Item {
            group: 0,
            label: "Bluetooth",
            icon: "bluetooth",
            action: System(Section::Bluetooth),
        },
        Item {
            group: 0,
            label: "Hotspot",
            icon: "link",
            action: Unavailable,
        },
        Item {
            group: 0,
            label: "Flight mode",
            icon: "plane",
            action: Unavailable,
        },
        Item {
            group: 1,
            label: "Agent",
            icon: "mic",
            action: Agent,
        },
        Item {
            group: 1,
            label: "Applications",
            icon: "grid",
            action: System(Section::AgentApps),
        },
        Item {
            group: 2,
            label: "Display",
            icon: "sun",
            action: Display,
        },
        Item {
            group: 2,
            label: "Home screen",
            icon: "home",
            action: Home,
        },
        Item {
            group: 2,
            label: "Sound and touch",
            icon: "volume",
            action: Sound,
        },
        Item {
            group: 3,
            label: "Battery",
            icon: "battery",
            action: Battery,
        },
        Item {
            group: 3,
            label: "Phone Link",
            icon: "link",
            action: System(Section::PhoneLink),
        },
        Item {
            group: 4,
            label: "Passcode",
            icon: "lock",
            action: System(Section::Passcode),
        },
        Item {
            group: 4,
            label: "Date & Time",
            icon: "clock",
            action: System(Section::Time),
        },
        Item {
            group: 5,
            label: "Updates",
            icon: "download",
            action: System(Section::Updates),
        },
        Item {
            group: 5,
            label: "About",
            icon: "info",
            action: System(Section::About),
        },
        Item {
            group: 5,
            label: "Power",
            icon: "power",
            action: System(Section::Power),
        },
    ]
};
const DETAIL_SEARCH: [Item; 10] = [
    Item {
        group: 0,
        label: "Dark appearance",
        icon: "",
        action: Action::Display,
    },
    Item {
        group: 0,
        label: "Brightness",
        icon: "",
        action: Action::Display,
    },
    Item {
        group: 0,
        label: "Appearance",
        icon: "",
        action: Action::Display,
    },
    Item {
        group: 0,
        label: "Theme",
        icon: "",
        action: Action::Display,
    },
    Item {
        group: 0,
        label: "Typeface",
        icon: "",
        action: Action::Display,
    },
    Item {
        group: 0,
        label: "Layout",
        icon: "",
        action: Action::Home,
    },
    Item {
        group: 0,
        label: "Edit Home",
        icon: "",
        action: Action::Home,
    },
    Item {
        group: 0,
        label: "Power key",
        icon: "",
        action: Action::Agent,
    },
    Item {
        group: 0,
        label: "Volume",
        icon: "",
        action: Action::Sound,
    },
    Item {
        group: 0,
        label: "Charge",
        icon: "",
        action: Action::Battery,
    },
];

fn title(page: Action) -> &'static str {
    match page {
        Action::Home => "Home screen",
        Action::Agent => "Agent",
        Action::Display => "Display",
        Action::Sound => "Sound and touch",
        Action::Battery => "Battery",
        _ => "",
    }
}

pub struct Menu {
    fonts: Typography,
    keys: Keyboard,
    pub search: String,
    pub typing: bool,
    scroll: f32,
    down: Option<(f32, f32, f32)>,
    pub detail: Option<Action>,
    index: bool,
}
impl Menu {
    pub fn new() -> Self {
        Self {
            fonts: Typography::load(),
            keys: Keyboard::with_action("search"),
            search: String::new(),
            typing: false,
            scroll: 0.,
            down: None,
            detail: None,
            index: violet::sys("get home.layout") == "index",
        }
    }
    pub fn reset(&mut self) {
        self.detail = None;
        self.scroll = 0.;
        self.search.clear();
        self.typing = false
    }
    fn rows(&self) -> Vec<(&Item, f32)> {
        let mut rows = Vec::new();
        let mut group = None;
        let mut y = 188.;
        let query = self.search.trim().to_lowercase();
        for r in ITEMS
            .iter()
            .chain(DETAIL_SEARCH.iter().filter(|_| !query.is_empty()))
        {
            if !r.label.to_lowercase().contains(&query) {
                continue;
            }
            if query.is_empty() && group.is_some_and(|g| g != r.group) {
                y += 24.
            }
            group = Some(r.group);
            rows.push((r, y));
            y += 56.;
        }
        rows
    }
    fn value(&self, row: &Item, s: &Status) -> String {
        match row.action {
            Action::System(Section::Wifi) => s.wifi.clone(),
            Action::System(Section::Bluetooth) => if s.bt_on { "On" } else { "Off" }.into(),
            Action::Unavailable => "Unavailable".into(),
            Action::Home => if self.index { "index" } else { "bento" }.into(),
            Action::Battery if s.battery >= 0 => format!("{}%", s.battery),
            Action::Agent => if s.shield_linked { "Linked" } else { "Open" }.into(),
            Action::System(Section::AgentApps) => s.installed.len().to_string(),
            _ => String::new(),
        }
    }
    pub fn draw(&self, cv: &mut Canvas, s: &Status, old: &Fonts) {
        let f = &self.fonts;
        cv.fill(cv.bounds(), fp::g().chassis);
        if let Some(page) = self.detail {
            fp::plate(cv, fp::bounds(12., 44., 32., 32.), fp::b().key);
            fp::icon(cv, "chevron-left", 20., 52., 16., fp::g().ink_1);
            f.label(cv, fp::t().readout_md, title(page), 24., 100., fp::g().ink_1);
            let info = |cv: &mut Canvas, name: &str, value: &str, y: f32| {
                f.label(cv, fp::t().label, name, 28., y + 18., fp::g().ink_1);
                f.label(
                    cv,
                    fp::t().label,
                    value,
                    320. - f.width(fp::t().label, value),
                    y + 18.,
                    fp::g().ink_2,
                );
            };
            match page {
                Action::Home => {
                    f.label(cv, fp::t().caption, "Layout", 24., 172., fp::g().ink_2);
                    fp::plate(cv, fp::bounds(12., 196., 336., 48.), fp::g().recess);
                    for (i, name) in ["bento", "index"].iter().enumerate() {
                        let x = 16. + 164. * i as f32;
                        if self.index == (i == 1) {
                            cv.round_rect(fp::bounds(x, 200., 164., 40.), 8., fp::b().key);
                        }
                        f.label(
                            cv,
                            fp::t().label,
                            name,
                            x + 82. - f.width(fp::t().label, name) / 2.,
                            210.,
                            fp::g().ink_1,
                        )
                    }
                    f.label(
                        cv,
                        fp::t().caption,
                        "Hold a tile on Home to change its size or move it.",
                        24.,
                        252.,
                        fp::g().ink_2,
                    );
                    fp::plate(cv, fp::bounds(12., 292., 336., 56.), fp::b().key);
                    f.label(cv, fp::t().label, "Edit Home", 28., 310., fp::g().ink_1);
                    fp::icon(cv, "chevron-right", 316., 312., 16., fp::g().ink_2);
                    fp::plate(cv, fp::bounds(12., 372., 336., 280.), fp::b().key);
                    for (i, (name, value)) in [
                        ("Shape of a dot", "Fine"),
                        ("Where dots sit", "Grid"),
                        ("Neighbouring dots", "Dots"),
                        ("Small icons", "Dots"),
                        ("Home icons move", "Always"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        info(cv, name, value, 372. + i as f32 * 56.)
                    }
                }
                Action::Agent => {
                    fp::plate(cv, fp::bounds(12., 172., 336., 68.), fp::b().key);
                    f.label(cv, fp::t().label, "Agent", 28., 182., fp::g().ink_1);
                    f.label(
                        cv,
                        fp::t().caption,
                        "Answers when the power key",
                        28.,
                        203.,
                        fp::g().ink_2,
                    );
                    f.label(cv, fp::t().caption, "is pressed twice", 28., 219., fp::g().ink_2);
                    f.label(cv, fp::t().caption, "Summon", 24., 264., fp::g().ink_2);
                    fp::plate(cv, fp::bounds(12., 288., 336., 168.), fp::b().key);
                    info(cv, "Power key", "press twice", 288.);
                    info(cv, "Send it away", "press twice again", 344.);
                    f.label(cv, fp::t().label, "Try it now", 28., 418., fp::g().ink_1);
                    f.label(
                        cv,
                        fp::t().caption,
                        "Its voice is drawn as",
                        24.,
                        480.,
                        fp::g().ink_2,
                    );
                    fp::plate(cv, fp::bounds(12., 504., 336., 48.), fp::b().key);
                    f.label(cv, fp::t().label, "Bars", 28., 518., fp::g().ink_1);
                    fp::plate(cv, fp::bounds(12., 576., 336., 56.), fp::b().key);
                    info(cv, "Open Agent", "", 576.);
                    fp::icon(cv, "chevron-right", 316., 596., 16., fp::g().ink_2);
                }
                Action::Display => {
                    fp::plate(cv, fp::bounds(12., 172., 336., 64.), fp::b().key);
                    cv.set_clip(fp::bounds(
                        12.,
                        172.,
                        336. * s.brightness as f32 / 100.,
                        64.,
                    ));
                    fp::plate(cv, fp::bounds(12., 172., 336., 64.), fp::g().level);
                    cv.reset_clip();
                    let value = s.brightness.to_string();
                    f.label(cv, fp::t().readout_sm, &value, 24., 186., fp::g().ink_1);
                    f.label(
                        cv,
                        fp::t().fine,
                        "%",
                        26. + f.width(fp::t().readout_sm, &value),
                        204.,
                        fp::g().ink_2,
                    );
                    fp::icon(cv, "sun", 308., 192., 24., fp::g().ink_1);
                    fp::plate(cv, fp::bounds(12., 260., 336., 168.), fp::b().key);
                    info(cv, "Appearance", "Light", 260.);
                    info(cv, "Theme", "Ash", 316.);
                    info(cv, "Typeface", fp::TYPEFACE, 372.);
                }
                Action::Sound => {
                    let level = (s.volume.clamp(0, 15) * 100 + 7) / 15;
                    fp::plate(cv, fp::bounds(12., 188., 336., 48.), fp::b().key);
                    cv.set_clip(fp::bounds(12., 188., 336. * level as f32 / 100., 48.));
                    fp::plate(cv, fp::bounds(12., 188., 336., 48.), fp::g().level);
                    cv.reset_clip();
                    f.label(cv, fp::t().title, &format!("{level}%"), 24., 198., fp::g().ink_1);
                    fp::icon(cv, "volume", 312., 202., 20., fp::g().ink_1)
                }
                Action::Battery => {
                    fp::plate(cv, fp::bounds(12., 188., 336., 112.), fp::b().key);
                    f.label(cv, fp::t().label, "Charge", 28., 206., fp::g().ink_1);
                    f.label(
                        cv,
                        fp::t().heading,
                        &if s.battery >= 0 {
                            format!("{}%", s.battery)
                        } else {
                            "Unavailable".into()
                        },
                        260.,
                        204.,
                        fp::g().ink_2,
                    );
                    f.label(cv, fp::t().label, "Power source", 28., 262., fp::g().ink_1);
                    let v = if s.charge.is_empty() || s.charge == "none" {
                        "Battery"
                    } else {
                        &s.charge
                    };
                    f.label(
                        cv,
                        fp::t().label,
                        v,
                        332. - f.width(fp::t().label, v),
                        262.,
                        fp::g().ink_2,
                    )
                }
                _ => {}
            }
            fp::home_indicator(cv);
            return;
        }
        f.label(cv, fp::t().readout_md, "Settings", 24., 52., fp::g().ink_1);
        fp::plate(cv, fp::bounds(12., 116., 336., 48.), fp::b().key);
        f.label(
            cv,
            fp::t().label,
            if self.search.is_empty() {
                "Search settings"
            } else {
                &self.search
            },
            28.,
            130.,
            if self.search.is_empty() {
                fp::g().ink_3
            } else {
                fp::g().ink_1
            },
        );
        let clip = fp::bounds(12., 180., 336., if self.typing { 392. } else { 620. });
        cv.set_clip(clip);
        let rows = self.rows();
        let mut i = 0;
        while i < rows.len() {
            let first = i;
            while i < rows.len() && rows[i].0.group == rows[first].0.group {
                i += 1
            }
            let y = rows[first].1 - self.scroll;
            fp::plate(
                cv,
                fp::bounds(12., y, 336., (i - first) as f32 * 56.),
                fp::b().key,
            );
        }
        for (row, base) in rows {
            let y = base - self.scroll;
            if y + 56. < 180. || y > 800. {
                continue;
            }
            let nested = row.icon.is_empty();
            if !nested {
                fp::icon(cv, row.icon, 28., y + 16., 24., fp::g().ink_2);
            }
            f.label(
                cv,
                fp::t().label,
                row.label,
                if nested { 28. } else { 64. },
                y + 18.,
                fp::g().ink_1,
            );
            let value = if nested {
                title(row.action).into()
            } else {
                self.value(row, s)
            };
            cv.set_clip(clip.intersect(fp::bounds(182., y, 124., 56.)));
            f.label(
                cv,
                fp::t().label,
                &value,
                304. - f.width(fp::t().label, &value),
                y + 18.,
                fp::g().ink_2,
            );
            cv.set_clip(clip);
            if row.action != Action::Unavailable {
                fp::icon(cv, "chevron-right", 316., y + 20., 16., fp::g().ink_2)
            }
        }
        cv.reset_clip();
        if self.typing {
            self.keys.draw(cv, old)
        } else {
            fp::home_indicator(cv)
        }
    }
    pub fn key(&mut self, key: Key) {
        if key == Key::Go {
            self.typing = false
        } else {
            self.keys.press(key, &mut self.search, 128);
        }
        self.scroll = 0.
    }
    pub fn touch(&mut self, kind: u16, x: i32, y: i32) -> Option<Action> {
        use violet::device::*;
        let (x, y) = (x as f32 / 2., y as f32 / 2.);
        if kind == TOUCH_DOWN {
            self.down = Some((x, y, self.scroll));
            return None;
        }
        let Some((sx, sy, old)) = self.down else {
            return None;
        };
        if kind == TOUCH_MOVE && self.detail.is_none() && sy >= 180. {
            let max = self.rows().last().map_or(0., |(_, at)| {
                (*at + 68. - if self.typing { 572. } else { 800. }).max(0.)
            });
            self.scroll = (old + sy - y).clamp(0., max);
            return None;
        }
        if self.detail == Some(Action::Display)
            && (172. ..236.).contains(&sy)
            && matches!(kind, TOUCH_MOVE | TOUCH_UP)
        {
            if kind == TOUCH_UP {
                self.down = None
            }
            return Some(Action::Brightness(
                ((x - 12.).clamp(0., 336.) / 336. * 100.).round() as u8,
            ));
        }
        if kind != TOUCH_UP {
            return None;
        }
        self.down = None;
        if self.detail == Some(Action::Sound) && sy >= 188. && sy <= 236. {
            let level = ((x - 12.).clamp(0., 336.) / 336. * 15.).round() as u32;
            let _ = violet::sys(&format!("volume {level}"));
            return Some(Action::Sound);
        }
        if (x - sx).abs() > 7. || (y - sy).abs() > 7. {
            return None;
        }
        if self.detail.is_some() {
            if y < 84. {
                self.detail = None
            } else if self.detail == Some(Action::Agent) {
                if (400. ..456.).contains(&y) {
                    let phase = violet::sys("get agent.ui");
                    if phase.starts_with("1|") {
                        let seq = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_millis();
                        let _ = violet::sys(&format!("set agent.cmd settings{seq}:talk"));
                    } else {
                        return Some(Action::OpenAgent);
                    }
                } else if (576. ..632.).contains(&y) {
                    return Some(Action::OpenAgent);
                }
            } else if self.detail == Some(Action::Home) {
                if (196. ..244.).contains(&y) {
                    self.index = x >= 180.;
                    let _ = violet::sys(if self.index {
                        "set home.layout index"
                    } else {
                        "set home.layout bento"
                    });
                }
                if (292. ..348.).contains(&y) {
                    let _ = violet::sys("set home.edit on");
                    violet::home();
                }
            }
            return None;
        }
        if self.typing && y >= TOP as f32 / 2. {
            if let Some(k) = self
                .keys
                .key_for_text((x * 2.) as i32, (y * 2.) as i32, &self.search)
            {
                self.key(k)
            }
            return None;
        }
        if (116. ..164.).contains(&y) {
            self.typing = true;
            self.keys = Keyboard::with_action("search");
            return None;
        }
        if y >= 180. {
            if let Some(action) = self.rows().iter().find_map(|(row, at)| {
                (y + self.scroll >= *at && y + self.scroll < *at + 56.).then_some(row.action)
            }) {
                if action == Action::Unavailable {
                    return None;
                }
                self.typing = false;
                if matches!(
                    action,
                    Action::Home
                        | Action::Agent
                        | Action::Display
                        | Action::Sound
                        | Action::Battery
                ) {
                    self.detail = Some(action);
                    return None;
                }
                return Some(action);
            }
        }
        None
    }
}
