//! Home: the main screen. Swiss Editorial categorized grid + Pixel-style bottom Agent voice control.
mod clock;
mod sheet;
mod ui;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use clock::Glance;
use violet::{
    device::{KEY_DOWN, KEY_POWER, TOUCH_DOWN, TOUCH_UP},
    Canvas, Fonts, Screen,
};

use violet::CITIES;

/// The city whose time Home shows: the shared setting time.city, chosen in Settings.
fn city() -> &'static str {
    violet::sys("get time.city").parse::<usize>().ok().and_then(|n| CITIES.get(n).copied()).unwrap_or(CITIES[0])
}

/// The time now: UTC from the answer's Date header, the city's offset from its text.
fn fetch(name: &str) -> Result<Glance, String> {
    let url = format!("https://wttr.in/{}?format=%T", name.replace(' ', "+"));
    let r = violet::http::get(&url, &[("User-Agent", "curl/8 (VioletOS Home)")]).map_err(|e| e.to_string())?;
    if r.status != 200 {
        return Err(format!("wttr.in: {}", r.status));
    }
    Ok(Glance {
        utc: r.header("date").and_then(clock::parse_http_date),
        offset: clock::parse_offset(&r.text()),
        at: Instant::now(),
        city: name.to_string(),
    })
}

/// "TITLE<TAB>TEXT" lines from "notifications": the newest, as "Title · text".
fn latest_notice(lines: &str) -> Option<String> {
    let (title, text) = lines.lines().filter_map(|l| l.split_once('\t')).last()?;
    Some(format!("{title} · {text}"))
}

fn send_agent_cmd(seq: &mut u32, cmd: &str) {
    *seq = seq.wrapping_add(1);
    let _ = violet::sys(&format!("set agent.cmd {}:{cmd}", *seq));
}

fn main() {
    let mut screen = Screen::open().expect("no screen");
    let events = violet::events().expect("no events");
    let fonts = Fonts::load();
    let mut c = screen.canvas();
    let mut art = ui::Art::new();
    let mut s = ui::State {
        now: None,
        apps: Vec::new(),
        running: Default::default(),
        pressed: None,
        launch_error: None,
        notice: None,
        can_lock: false,
        shield: Default::default(),
        wifi: ui::WifiStatus::Loading,
        battery: -1,
        charging: false,
        listening: false,
        agent: Default::default(),
        anim_tick: 0,
        sheet: None,
    };
    let mut glance: Option<Glance> = None;
    let mut cmd_seq: u32 = 0;
    let (tx, glances) = mpsc::channel::<Result<Glance, String>>();
    let refresh = move || {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fetch(city()));
        });
    };
    let poll_agent = |s: &mut ui::State| {
        let ui_val = violet::sys("get agent.ui");
        let line_val = if ui_val.contains("|idle|") || ui_val.trim().is_empty() {
            String::new()
        } else {
            violet::sys("get agent.line")
        };
        let parsed = ui::AgentUi::parse(&ui_val, &line_val, s.shield.linked);
        s.agent = parsed;
    };
    let boot_at = Instant::now();
    let status = |s: &mut ui::State, art: &mut ui::Art| {
        s.apps = ui::apps(&std::fs::read_to_string("/apps/.home").unwrap_or_default());
        art.prepare(&fonts, &s.apps);
        let st = violet::fields(&violet::sys("status"));
        s.listening = st.get("listening").is_some_and(|v| v == "1");
        let st_batt = st.get("battery").and_then(|v| v.parse::<i32>().ok()).filter(|b| (0..=100).contains(b));
        if let Some(b) = st_batt {
            s.battery = b;
        }
        if !s.agent.active() {
            let pw = violet::fields(&violet::sys("power"));
            if let Some(b) = pw.get("battery").and_then(|v| v.parse::<i32>().ok()).filter(|b| (0..=100).contains(b)) {
                s.battery = b;
            }
            s.charging = pw.get("charge").is_some_and(|v| v == "charging" || v == "full");
        }
        s.running = violet::sys("running").split_whitespace().map(String::from).collect();
        s.notice = latest_notice(&violet::sys("notifications"));
        s.can_lock = violet::fields(&violet::sys("passcode")).get("set").is_some_and(|v| v == "1");
        let sh = violet::fields(&violet::sys("shield"));
        s.shield = ui::Shield {
            known: sh.contains_key("linked"),
            on: sh.get("on").is_some_and(|v| v == "1"),
            linked: sh.get("linked").is_some_and(|v| v == "1"),
            warnings: sh.get("warnings").and_then(|v| v.parse().ok()).unwrap_or(0),
        };
        let w = violet::wifi::state();
        s.wifi = if w.connected != 0 {
            ui::WifiStatus::Connected
        } else if w.busy.is_some() || boot_at.elapsed() < Duration::from_secs(20) {
            ui::WifiStatus::Loading
        } else {
            ui::WifiStatus::Off
        };
        poll_agent(s);
    };
    let draw = |c: &mut Canvas, s: &mut ui::State, art: &ui::Art, glance: &Option<Glance>, screen: &mut Screen| {
        s.now = glance.as_ref().and_then(|g| g.now());
        ui::draw(c, &fonts, art, s);
        screen.show_all(c);
    };
    status(&mut s, &mut art);
    refresh();
    draw(&mut c, &mut s, &art, &glance, &mut screen);
    println!("home: ready");
    let mut online = false;
    let mut last_fetch = Instant::now();
    let mut last_status = Instant::now();
    let mut last_agent = Instant::now();
    let mut shown_tick = None;
    let mut focused = true;
    loop {
        let timeout = if focused && s.agent.animating() {
            Duration::from_millis(125)
        } else if focused && (s.agent.active() || s.wifi == ui::WifiStatus::Loading) {
            Duration::from_millis(140)
        } else if focused {
            Duration::from_millis(160)
        } else {
            Duration::from_secs(1)
        };
        match events.recv_timeout(timeout) {
            Ok(e) if e.focus_gained() => {
                focused = true;
                println!("home: shown");
                s.pressed = None;
                s.launch_error = None;
                status(&mut s, &mut art);
                draw(&mut c, &mut s, &art, &glance, &mut screen);
                if last_fetch.elapsed() > Duration::from_secs(120) || glance.as_ref().is_some_and(|g| g.city != city()) {
                    last_fetch = Instant::now();
                    refresh();
                }
            }
            Ok(e) if e.kind == violet::device::LIFECYCLE && e.value == violet::device::FOCUS_LOST => {
                focused = false;
                s.sheet = None;
            }
            Ok(e) if e.kind == KEY_DOWN && e.code == KEY_POWER => {
                println!("home: power sheet");
                s.pressed = None;
                s.sheet = Some(sheet::Sheet::default());
                draw(&mut c, &mut s, &art, &glance, &mut screen);
            }
            Ok(e) if e.kind == TOUCH_DOWN && s.sheet.is_some() => {
                let hit = sheet::sheet_hit(e.x, e.y);
                if hit.is_none() && !sheet::CARD.contains(e.x, e.y) {
                    s.sheet = None;
                } else if let Some(sheet) = &mut s.sheet {
                    sheet.pressed = hit;
                }
                draw(&mut c, &mut s, &art, &glance, &mut screen);
            }
            Ok(e) if e.kind == TOUCH_UP && s.sheet.is_some() => {
                match s.sheet.as_mut().and_then(|sheet| sheet.pressed.take()) {
                    Some(sheet::SheetHit::Off) => {
                        s.sheet = Some(sheet::Sheet { pressed: None, going: true });
                        draw(&mut c, &mut s, &art, &glance, &mut screen);
                        println!("home: powering off");
                        let answer = violet::sys("power off");
                        println!("home: power off -> {answer}");
                        if answer != "ok" {
                            s.sheet = None;
                            s.launch_error = Some("Couldn’t power off".into());
                        }
                    }
                    Some(sheet::SheetHit::Cancel) => s.sheet = None,
                    None => {}
                }
                draw(&mut c, &mut s, &art, &glance, &mut screen);
            }
            Ok(e) if e.kind == TOUCH_DOWN => {
                s.pressed = ui::hit(&s, e.x, e.y);
                if let Some(i) = s.pressed {
                    let r = ui::region(&s, i);
                    ui::draw_clipped(&mut c, &fonts, &art, &s, r);
                    screen.show(&c, r);
                }
            }
            Ok(e) if e.kind == TOUCH_UP => {
                if let Some(i) = s.pressed.take() {
                    let r = ui::region(&s, i);
                    ui::draw_clipped(&mut c, &fonts, &art, &s, r);
                    screen.show(&c, r);
                    if i == ui::LOCK {
                        println!("home: lock -> {}", violet::sys("lock").trim());
                        continue;
                    }
                    if i == ui::MIC {
                        match s.agent.phase {
                            ui::AgentPhase::Idle => {
                                if !s.agent.paired && !s.shield.linked {
                                    let _ = violet::sys("open /apps/agent");
                                } else {
                                    send_agent_cmd(&mut cmd_seq, "talk");
                                    s.agent.phase = ui::AgentPhase::Connecting;
                                    let r = ui::region(&s, ui::MIC);
                                    ui::draw_clipped(&mut c, &fonts, &art, &s, r);
                                    screen.show(&c, r);
                                }
                            }
                            ui::AgentPhase::Listening => {
                                send_agent_cmd(&mut cmd_seq, "mute");
                                s.agent.phase = ui::AgentPhase::Muted;
                                let r = ui::region(&s, ui::MIC);
                                ui::draw_clipped(&mut c, &fonts, &art, &s, r);
                                screen.show(&c, r);
                            }
                            ui::AgentPhase::Muted => {
                                send_agent_cmd(&mut cmd_seq, "talk");
                                s.agent.phase = ui::AgentPhase::Listening;
                                let r = ui::region(&s, ui::MIC);
                                ui::draw_clipped(&mut c, &fonts, &art, &s, r);
                                screen.show(&c, r);
                            }
                            ui::AgentPhase::Speaking => {
                                send_agent_cmd(&mut cmd_seq, "barge");
                                s.agent.phase = ui::AgentPhase::Listening;
                                let r = ui::region(&s, ui::MIC);
                                ui::draw_clipped(&mut c, &fonts, &art, &s, r);
                                screen.show(&c, r);
                            }
                            ui::AgentPhase::Connecting => {
                                send_agent_cmd(&mut cmd_seq, "end");
                                s.agent.phase = ui::AgentPhase::Idle;
                                let r = ui::region(&s, ui::MIC);
                                ui::draw_clipped(&mut c, &fonts, &art, &s, r);
                                screen.show(&c, r);
                            }
                        }
                        continue;
                    }
                    if i == ui::MIC_END {
                        send_agent_cmd(&mut cmd_seq, "end");
                        s.agent.phase = ui::AgentPhase::Idle;
                        s.agent.line.clear();
                        let r = ui::region(&s, ui::MIC);
                        ui::draw_clipped(&mut c, &fonts, &art, &s, r);
                        screen.show(&c, r);
                        continue;
                    }
                    if i == ui::MIC_OPEN {
                        let _ = violet::sys("open /apps/agent");
                        continue;
                    }
                    let (name, path) = match s.apps.get(i) {
                        Some(a) => (a.name.clone(), a.path()),
                        None => ("settings".to_string(), "/apps/settings".to_string()),
                    };
                    println!("home: opening {}", name);
                    let answer = violet::sys(&format!("open {path}"));
                    if answer != "ok" {
                        println!("home: open {} -> {}", path, answer);
                        let reason = answer.strip_prefix("error ").unwrap_or(&answer).trim();
                        s.launch_error = Some(format!("Couldn’t open app · {reason}"));
                        draw(&mut c, &mut s, &art, &glance, &mut screen);
                    }
                }
            }
            Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        while let Ok(result) = glances.try_recv() {
            match result {
                Ok(g) => {
                    println!("home: time for {}", g.city);
                    online = true;
                    glance = Some(g);
                }
                Err(e) => {
                    println!("home: time: {e}");
                    online = false;
                }
            }
            if focused {
                draw(&mut c, &mut s, &art, &glance, &mut screen);
            }
        }
        if !focused {
            continue;
        }
        // Sync with top-bar voice ear taps and live Agent audio levels every 120 ms while focused,
        // keeping foreground redraws tiny (only the 244x244 halo at ~8 FPS) so background Agent audio
        // gets full single-core CPU priority.
        let mut dock_dirty = false;
        let mut halo_dirty = false;
        if last_agent.elapsed() >= Duration::from_millis(120) {
            last_agent = Instant::now();
            let prev_phase = s.agent.phase;
            let prev_line = s.agent.line.clone();
            let prev_level = s.agent.level;
            poll_agent(&mut s);
            if s.agent.phase != prev_phase || s.agent.line != prev_line {
                dock_dirty = true;
            } else if s.agent.level != prev_level {
                halo_dirty = true;
            }
        }
        if s.agent.animating() || s.wifi == ui::WifiStatus::Loading {
            s.anim_tick = s.anim_tick.wrapping_add(1);
            if s.agent.animating() {
                halo_dirty = true;
            }
            if s.wifi == ui::WifiStatus::Loading {
                let r = ui::region(&s, ui::WIFI);
                ui::draw_clipped(&mut c, &fonts, &art, &s, r);
                screen.show(&c, r);
            }
        }
        if dock_dirty {
            let r = ui::region(&s, ui::MIC);
            ui::draw_clipped(&mut c, &fonts, &art, &s, r);
            screen.show(&c, r);
        } else if halo_dirty {
            let r = ui::mic_halo_region();
            ui::draw_clipped(&mut c, &fonts, &art, &s, r);
            screen.show(&c, r);
        }
        if last_fetch.elapsed() > Duration::from_secs(if online { 3600 } else { 60 }) {
            last_fetch = Instant::now();
            refresh();
        }
        if last_status.elapsed() > Duration::from_secs(2) {
            last_status = Instant::now();
            let (apps, running, shield, wifi, battery, charging, listening, notice, can_lock, agent) = (
                s.apps.clone(),
                s.running.clone(),
                s.shield.clone(),
                s.wifi,
                s.battery,
                s.charging,
                s.listening,
                s.notice.clone(),
                s.can_lock,
                s.agent.clone(),
            );
            status(&mut s, &mut art);
            if wifi != ui::WifiStatus::Connected && s.wifi == ui::WifiStatus::Connected && glance.is_none() {
                last_fetch = Instant::now();
                refresh();
            }
            let tick = glance.as_ref().and_then(|g| g.now()).map(|t| (t.day, t.hour, t.minute));
            if tick != shown_tick
                || apps != s.apps
                || running != s.running
                || shield != s.shield
                || wifi != s.wifi
                || battery != s.battery
                || charging != s.charging
                || listening != s.listening
                || notice != s.notice
                || can_lock != s.can_lock
                || agent != s.agent
            {
                shown_tick = tick;
                draw(&mut c, &mut s, &art, &glance, &mut screen);
            }
        }
    }
}

#[cfg(test)]
mod preview {
    use super::ui;

    fn state(extra: usize) -> ui::State {
        let t = super::clock::parse_http_date("Thu, 26 Nov 2026 02:47:33 GMT");
        let g = super::Glance { utc: t, offset: -8 * 3600, at: std::time::Instant::now(), city: "Oakland".into() };
        let mut listing: String = ui::BUILT_IN.iter().map(|(n, t)| format!("{n}\t{t}\n")).collect();
        for (n, t) in [("scorekeeper", "Scorekeeper"), ("tips", "Tip Calculator"), ("dice", "Dice")].iter().take(extra) {
            listing += &format!("{n}\t{t}\n");
        }
        ui::State {
            now: g.now(),
            apps: ui::apps(&listing),
            running: ["/apps/music".to_string()].into_iter().collect(),
            pressed: None,
            launch_error: None,
            notice: None,
            can_lock: true,
            shield: ui::Shield { known: true, on: true, linked: true, warnings: 0 },
            wifi: ui::WifiStatus::Connected,
            battery: 84,
            charging: true,
            listening: true,
            agent: Default::default(),
            anim_tick: 0,
            sheet: None,
        }
    }

    #[test]
    fn notices() {
        assert_eq!(super::latest_notice("DICE\trolled 6\nCHAT\tnew message\n").as_deref(), Some("CHAT · new message"));
        assert_eq!(super::latest_notice("error not allowed"), None);
        assert_eq!(super::latest_notice(""), None);
    }

    #[test]
    fn lock_button() {
        let mut s = state(3);
        let r = ui::lock_rect();
        let (x, y) = ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2);
        assert_eq!(ui::hit(&s, x, y), Some(ui::LOCK));
        assert!(r.y0 >= ui::pill_rect().y1, "below the pill");
        for i in 0..s.apps.len() {
            assert!(ui::tile_rect(i, &s.apps).y0 >= r.y1, "above tile {i}");
        }
        s.can_lock = false;
        assert_eq!(ui::hit(&s, x, y), None, "no passcode: no Lock");
    }

    #[test]
    fn grid_order() {
        let apps = ui::apps("scorekeeper\tScorekeeper\nsettings\tSettings\nhome\tHome\nmusic\tMusic\nladybird\tLadybird\n");
        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["ladybird", "music", "settings", "scorekeeper"]);
        assert_eq!(apps[2].title, "Settings");
    }
}
