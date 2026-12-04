//! Home: the main screen. Swiss Editorial categorized grid + Pixel-style bottom Agent voice control.
mod clock;
mod sheet;
mod ui;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use clock::Glance;
use violet::{
    device::{KEY_DOWN, KEY_POWER, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    Canvas, Fonts, Rect, Screen,
};

struct RowDrag {
    cat: usize,
    max_scroll: i32,
    band: Rect,
    start_x: i32,
    start_scroll: i32,
    moved: bool,
}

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
        wifi: ui::WifiStatus::Off,
        battery: -1,
        charging: false,
        listening: false,
        agent: Default::default(),
        setup: ui::Setup::Ready,
        anim_tick: 0,
        row_scroll: [0; ui::CATEGORY_COUNT],
        sheet: None,
    };
    let mut drag: Option<RowDrag> = None;
    let mut glance: Option<Glance> = None;
    let mut cmd_seq: u32 = 0;
    let (tx, glances) = mpsc::channel::<Result<Glance, String>>();
    let refresh = move || {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fetch(city()));
        });
    };
    let poll_agent = |s: &mut ui::State, include_idle_line: bool| {
        let ui_val = violet::sys("get agent.ui");
        let is_idle = ui_val.contains("|idle|") || ui_val.trim().is_empty();
        let line_val = if !is_idle || include_idle_line {
            let v = violet::sys("get agent.line");
            if v.starts_with("error ") || v == "empty" {
                String::new()
            } else {
                v
            }
        } else {
            s.agent.line.replace(' ', "~")
        };
        let parsed = ui::AgentUi::parse(&ui_val, &line_val, s.shield.linked);
        s.agent = parsed;
    };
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
        let radio = violet::wifi::state();
        s.wifi = ui::WifiStatus::from_radio(&radio);
        s.setup = ui::Setup::needed(&radio, st.get("paired").map(|v| v == "1"));
        poll_agent(s, true);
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
        } else if focused && (s.agent.active() || s.wifi.animating()) {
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
                drag = None;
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
                drag = None;
                s.sheet = None;
            }
            Ok(e) if e.kind == KEY_DOWN && e.code == KEY_POWER => {
                println!("home: power sheet");
                s.pressed = None;
                drag = None;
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
                drag = ui::row_at(&s, e.y)
                    .filter(|&(_, max_scroll, _)| max_scroll > 0)
                    .map(|(cat, max_scroll, band)| RowDrag {
                        cat,
                        max_scroll,
                        band,
                        start_x: e.x,
                        start_scroll: s.row_scroll[cat],
                        moved: false,
                    });
                s.pressed = ui::hit(&s, e.x, e.y);
                if let Some(i) = s.pressed {
                    let r = ui::region(&s, i);
                    ui::draw_clipped(&mut c, &fonts, &art, &s, r);
                    screen.show(&c, r);
                }
            }
            Ok(e) if e.kind == TOUCH_MOVE => {
                if let Some(d) = drag.as_mut() {
                    let dx = e.x - d.start_x;
                    if !d.moved && dx.abs() > 28 {
                        d.moved = true;
                        s.pressed = None;
                    }
                    if d.moved {
                        let next = (d.start_scroll - dx).clamp(0, d.max_scroll);
                        if next != s.row_scroll[d.cat] {
                            s.row_scroll[d.cat] = next;
                            ui::draw_clipped(&mut c, &fonts, &art, &s, d.band);
                            screen.show(&c, d.band);
                        }
                    }
                }
            }
            Ok(e) if e.kind == TOUCH_UP => {
                if drag.take().is_some_and(|d| d.moved) {
                    s.pressed = None;
                    continue;
                }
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
                    if i == ui::SETUP {
                        let path = match s.setup {
                            ui::Setup::Wifi => {
                                // Settings opens at its Wi-Fi page (settings main.rs requested_section).
                                let _ = violet::sys("set ui.settings wifi");
                                "/apps/settings"
                            }
                            _ => "/apps/agent",
                        };
                        println!("home: setup {:?} -> {path}", s.setup);
                        let answer = violet::sys(&format!("open {path}"));
                        if answer != "ok" {
                            let reason = answer.strip_prefix("error ").unwrap_or(&answer).trim();
                            s.launch_error = Some(format!("Couldn’t open app · {reason}"));
                            draw(&mut c, &mut s, &art, &glance, &mut screen);
                        }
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
            poll_agent(&mut s, false);
            if s.agent.phase != prev_phase || s.agent.line != prev_line {
                dock_dirty = true;
            } else if s.agent.level != prev_level {
                halo_dirty = true;
            }
        }
        if s.agent.animating() || s.wifi.animating() {
            s.anim_tick = s.anim_tick.wrapping_add(1);
            if s.agent.animating() {
                halo_dirty = true;
            }
            if s.wifi.animating() {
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
            let setup = s.setup;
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
            if !matches!(wifi, ui::WifiStatus::Connected(_)) && matches!(s.wifi, ui::WifiStatus::Connected(_)) && glance.is_none() {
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
                || setup != s.setup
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
            wifi: ui::WifiStatus::Connected(3),
            battery: 84,
            charging: true,
            listening: true,
            agent: Default::default(),
            setup: ui::Setup::Ready,
            anim_tick: 0,
            row_scroll: [0; ui::CATEGORY_COUNT],
            sheet: None,
        }
    }

    #[test]
    fn wifi_badge_shows_recovery_and_switching_even_with_a_cached_connection() {
        let mut w = violet::wifi::State { connected: 7, rssi: Some(-50), ..Default::default() };
        assert!(ui::WifiStatus::from_radio(&w) == ui::WifiStatus::Connected(3));
        w.busy = Some("joining".into());
        assert!(ui::WifiStatus::from_radio(&w) == ui::WifiStatus::Connecting);
        w.link = "reconnecting".into();
        assert!(ui::WifiStatus::from_radio(&w) == ui::WifiStatus::Reconnecting);
        w.link = "unavailable".into();
        assert!(ui::WifiStatus::from_radio(&w) == ui::WifiStatus::Off);
    }

    #[test]
    fn setup_asks_for_wifi_then_pairing() {
        use ui::Setup;
        let off = violet::wifi::State { link: "down".into(), ..Default::default() };
        let joining = violet::wifi::State { link: "connecting".into(), busy: Some("joining".into()), ..Default::default() };
        let up = violet::wifi::State { link: "up".into(), connected: 3, rssi: Some(-55), ..Default::default() };
        let hosting = violet::wifi::State { link: "down".into(), hosting: true, ..Default::default() };
        let no_radio = violet::wifi::State::default();
        let unavailable = violet::wifi::State { link: "unavailable".into(), ..Default::default() };

        // No Wi-Fi comes first, paired or not.
        assert_eq!(Setup::needed(&off, Some(false)), Setup::Wifi);
        assert_eq!(Setup::needed(&off, Some(true)), Setup::Wifi);
        assert_eq!(Setup::needed(&joining, None), Setup::Wifi);
        // On Wi-Fi: pair until the agent has a Mac.
        assert_eq!(Setup::needed(&up, Some(false)), Setup::Pair);
        assert_eq!(Setup::needed(&up, Some(true)), Setup::Ready);
        // A runtime that does not say: no pairing button.
        assert_eq!(Setup::needed(&up, None), Setup::Ready);
        // Nothing to join with, or online through Phone Internet.
        assert_eq!(Setup::needed(&no_radio, Some(true)), Setup::Ready);
        assert_eq!(Setup::needed(&unavailable, Some(false)), Setup::Pair);
        assert_eq!(Setup::needed(&hosting, Some(true)), Setup::Ready);
    }

    #[test]
    fn setup_button_replaces_the_agent_dock() {
        let mut s = state(0);
        let (mx, my) = ui::mic_center();
        let tr = ui::transcript_rect();
        assert_eq!(ui::hit(&s, mx, my), Some(ui::MIC));

        for setup in [ui::Setup::Wifi, ui::Setup::Pair] {
            s.setup = setup;
            // The mic, the Agent card and the button's middle all land on the button.
            let b = ui::setup_button_rect();
            assert_eq!(ui::hit(&s, mx, my), Some(ui::SETUP));
            assert_eq!(ui::hit(&s, (tr.x0 + tr.x1) / 2, (tr.y0 + tr.y1) / 2), Some(ui::SETUP));
            assert_eq!(ui::hit(&s, (b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2), Some(ui::SETUP));
            // It is big, inside the card, below every app row and inside what a redraw covers.
            assert!(b.width() >= 600 && b.height() >= 96);
            assert!(ui::setup_rect().contains(b.x0, b.y0) && ui::setup_rect().contains(b.x1 - 1, b.y1 - 1));
            let rows = ui::layout(&s.apps, &s.row_scroll);
            assert!(rows.iter().all(|r| r.band.y1 <= ui::setup_rect().y0 + 24));
            let region = ui::region(&s, ui::SETUP);
            assert!(region.contains(ui::setup_rect().x0, ui::setup_rect().y0 - 4));
        }

        // A conversation in progress keeps the dock (e.g. Wi-Fi reconnecting mid-call).
        s.setup = ui::Setup::Wifi;
        s.agent.phase = ui::AgentPhase::Listening;
        assert!(!s.setup_shown());
        assert_eq!(ui::hit(&s, mx, my), Some(ui::MIC));
    }

    /// HOME_PREVIEW=dir writes Home as raw RGBA (720x1600) with and without the setup button.
    #[test]
    fn preview() {
        let Ok(dir) = std::env::var("HOME_PREVIEW") else { return };
        let fonts = violet::Fonts::load();
        let art = ui::Art::new();
        let mut c = violet::Canvas::new(violet::W, violet::H);
        let mut s = state(0);
        for (name, setup, wifi) in [
            ("ready", ui::Setup::Ready, ui::WifiStatus::Connected(3)),
            ("wifi", ui::Setup::Wifi, ui::WifiStatus::Off),
            ("wifi-connecting", ui::Setup::Wifi, ui::WifiStatus::Connecting),
            ("pair", ui::Setup::Pair, ui::WifiStatus::Connected(3)),
        ] {
            s.setup = setup;
            s.wifi = wifi;
            ui::draw(&mut c, &fonts, &art, &s);
            let bytes: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
            std::fs::write(format!("{dir}/{name}.rgba"), bytes).unwrap();
        }
    }

    #[test]
    fn five_categories_and_horizontal_row_scroll() {
        let listing = concat!(
            "locomo\tLocomo\n",
            "afterglow\tAfterglow\n",
            "kino\tKino\n",
            "podcasts\tPodcasts\n",
            "books\tBooks\n",
            "hypernova\tHypernova\n",
            "moonlander\tMoon Lander\n",
            "orbit\tOrbit\n",
            "stack\tStack\n",
            "meld\tMeld\n",
            "bastion\tBastion\n",
            "agent\tAgent\n",
            "violet-repos\tApp Store\n",
            "obskura\tCamera\n",
            "settings\tSettings\n",
            "buzz\tChat\n",
        );
        let mut s = state(0);
        s.apps = ui::apps(listing);

        let secs = ui::layout(&s.apps, &s.row_scroll);
        let labels: Vec<&str> = secs.iter().map(|sec| sec.label).collect();
        assert_eq!(labels, ["LISTEN, WATCH & LEARN", "PLAY", "WORK", "PERSONAL", "PEOPLE"]);

        // 5 media apps & 6 games scroll horizontally; 2-item and 1-item rows stay unscrollable.
        assert!(secs[0].max_scroll > 0, "LISTEN, WATCH & LEARN should scroll horizontally");
        assert!(secs[1].max_scroll > 0, "PLAY should scroll horizontally");
        assert_eq!(secs[2].max_scroll, 0);
        assert_eq!(secs[3].max_scroll, 0);
        assert_eq!(secs[4].max_scroll, 0);

        // All 5 category bands stay strictly above the dedicated Agent status strip above the mic.
        let status = ui::transcript_rect();
        assert!(secs[4].band.y1 <= status.y0 + 24, "PEOPLE row must clear Agent status card");
        assert!(status.y1 < ui::mic_rect().y0, "Agent status card must sit above the mic dial");

        // Scrolling PLAY horizontally shifts only PLAY tiles and updates hit-testing cleanly.
        let play_idx = ui::Category::Play.index();
        let bastion_i = s.apps.iter().position(|a| a.name == "bastion").unwrap();
        let before = ui::tile_rect_scrolled(bastion_i, &s.apps, &s.row_scroll);
        assert!(before.x0 >= violet::W as i32, "6th game starts off-screen right");
        s.row_scroll[play_idx] = secs[1].max_scroll;
        let after = ui::tile_rect_scrolled(bastion_i, &s.apps, &s.row_scroll);
        assert!(after.x1 <= violet::W as i32, "6th game scrolls cleanly on-screen");
        assert_eq!(ui::hit(&s, (after.x0 + after.x1) / 2, (after.y0 + after.y1) / 2), Some(bastion_i));
        // Row 0 (LISTEN, WATCH & LEARN) did not move when PLAY scrolled.
        assert_eq!(s.row_scroll[ui::Category::ListenWatchLearn.index()], 0);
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
