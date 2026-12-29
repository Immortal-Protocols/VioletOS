//! Dual-path Mac sync engine:
//! 1. Fast LAN HTTP (when on the same Wi-Fi as the Mac) — 5ms library sync, Wi-Fi speed downloads.
//! 2. Remote Chariot relay fallback (on ANY Wi-Fi anywhere in the world) via /tmp/.locomo.*.
//! All downloaded tracks are saved persistently in /data/music/tracks/<id>.mp3.
use crate::library::{self, Track};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const REQUEST: &str = "/tmp/.locomo.make";
const BROWSE: &str = "/tmp/.locomo.browse";
const LIBRARY: &str = "/tmp/.locomo.library";
const STATUS: &str = "/tmp/.locomo.status";
const TRACK: &str = "/tmp/.locomo.track";
const ENDPOINT: &str = "/tmp/.locomo.endpoint";

#[derive(Clone, Debug, Deserialize)]
struct Endpoint {
    urls: Vec<String>,
    token: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkMode {
    Lan,
    Relay,
    Offline,
}

impl LinkMode {
    pub fn is_connected(&self) -> bool {
        !matches!(self, LinkMode::Offline)
    }

    pub fn label(&self) -> &'static str {
        match self {
            LinkMode::Lan => "Mac · LAN",
            LinkMode::Relay => "Mac · Relay",
            LinkMode::Offline => "Offline",
        }
    }
}

pub enum SyncCmd {
    RefreshLibrary,
    DownloadAndPlay(String),
    SyncFavorites(Vec<String>),
    ToggleFavorite(String),
    MarkPlayed(String),
    Generate {
        station: String,
        length: Option<u32>,
        count: u32,
        overnight: bool,
    },
    Control(String),
}

pub enum SyncEvent {
    Link(LinkMode),
    LibraryUpdated(Vec<Track>),
    TrackCached { id: String, play_now: bool },
    DownloadFailed { id: String, error: String },
    SyncProgress(String),
    MacStatus(String),
    FavoriteUpdated { id: String, favorite: bool },
    GeneratedTrack(Track),
}

pub fn spawn() -> (Sender<SyncCmd>, Receiver<SyncEvent>) {
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (evt_tx, evt_rx) = mpsc::channel();
    std::thread::spawn(move || worker(cmd_rx, evt_tx));
    (cmd_tx, evt_rx)
}

fn read_endpoint_raw() -> Option<Vec<u8>> {
    fs::read(ENDPOINT).ok()
}

fn read_endpoint() -> Option<Endpoint> {
    let bytes = read_endpoint_raw()?;
    serde_json::from_slice(&bytes).ok()
}

fn publish_tmp(path: &str, value: Value) -> io::Result<()> {
    let staged = format!("{path}.music");
    fs::write(&staged, value.to_string())?;
    fs::rename(staged, path)
}

fn read_mac_status() -> String {
    fs::read_to_string(STATUS).unwrap_or_default().trim().to_string()
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn status_means_offline(status: &str) -> bool {
    status.contains("Waiting for Violet Agent")
        || status.contains("Connect to Violet Agent")
        || status.contains("Connect to the Mac")
        || status.contains("Enable Locomo")
}

fn status_means_transfer_error(status: &str) -> bool {
    status_means_offline(status)
        || status.contains("transfer failed")
        || status.contains("Could not encode")
        || status.contains("finish its first-run setup")
        || status.contains("No new track arrived")
        || status.contains("Select the signed Locomo")
        || status.contains("already making a song")
        || status.contains("options are invalid")
}

fn classify_non_lan_link(status: &str, has_endpoint: bool) -> LinkMode {
    if status_means_offline(status) {
        LinkMode::Offline
    } else if !status.is_empty() || has_endpoint {
        LinkMode::Relay
    } else {
        LinkMode::Offline
    }
}

fn normalize_mac_tracks(tracks: Vec<Track>) -> Vec<Track> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(tracks.len());
    for mut t in tracks {
        let key = t.id.trim().to_lowercase();
        if key.is_empty() || library::is_builtin(&key) || !seen.insert(key.clone()) {
            continue;
        }
        t.id = key;
        out.push(t);
    }
    out
}

fn filter_sync_favorite_ids<F>(ids: Vec<String>, is_local_fn: F) -> Vec<String>
where
    F: Fn(&str) -> bool,
{
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in ids {
        let key = raw.trim().to_lowercase();
        if key.is_empty() || library::is_builtin(&key) || !seen.insert(key.clone()) {
            continue;
        }
        if !is_local_fn(&key) {
            out.push(key);
        }
    }
    out
}

/// Minimal HTTP/1.1 client over plain TCP for the local LAN Mac server.
fn lan_http(url: &str, token: &str, method: &str, path: &str, timeout_secs: u64) -> io::Result<(u16, Vec<u8>)> {
    let host_port = url
        .trim_end_matches('/')
        .strip_prefix("http://")
        .ok_or_else(|| io::Error::other("bad url"))?;
    let addr: SocketAddr = host_port
        .parse()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad addr"))?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1200))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(timeout_secs)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host_port}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes())?;
    stream.flush()?;

    let mut reader = BufReader::with_capacity(32 * 1024, stream);
    let mut status_line = String::new();
    if reader.read_line(&mut status_line)? == 0 {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "eof"));
    }
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut content_len: Option<usize> = None;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().ok();
            }
        }
    }
    let mut body = Vec::new();
    if let Some(n) = content_len {
        if n > 16 * 1024 * 1024 {
            return Err(io::Error::other("response too large"));
        }
        body.resize(n, 0);
        reader.read_exact(&mut body)?;
    } else {
        reader.read_to_end(&mut body)?;
    }
    Ok((status, body))
}

fn find_working_lan(ep: &Endpoint) -> Option<String> {
    for url in &ep.urls {
        if let Ok((200, _)) = lan_http(url, &ep.token, "GET", "/v1/ping", 2) {
            return Some(url.clone());
        }
    }
    None
}

fn fetch_library_via_lan(url: &str, token: &str) -> Result<Vec<Track>, io::Error> {
    let (status, body) = lan_http(url, token, "GET", "/v1/library", 10)?;
    if status != 200 {
        return Err(io::Error::other(format!("HTTP {status}")));
    }
    let tracks: Vec<Track> = serde_json::from_slice(&body)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(normalize_mac_tracks(tracks))
}

#[derive(Deserialize)]
struct RelayTrackHeader {
    id: String,
    title: String,
    duration_ms: u64,
    #[serde(default)]
    station: String,
}

#[derive(Deserialize)]
struct RelayLibrarySong {
    id: String,
    title: String,
    #[serde(default)]
    station: String,
    duration_ms: u64,
    #[serde(default)]
    favorite: bool,
    #[serde(default)]
    played: bool,
    #[serde(default)]
    remake: bool,
    #[serde(default)]
    created_at: i64,
}

#[derive(Deserialize)]
struct RelayLibraryPage {
    request: u32,
    tracks: Vec<RelayLibrarySong>,
    more: bool,
    #[serde(default)]
    error: String,
}

fn match_generated_track<'a>(tracks: &'a [Track], hdr: &RelayTrackHeader) -> Option<&'a Track> {
    tracks.iter().find(|t| {
        t.title.eq_ignore_ascii_case(&hdr.title)
            && (hdr.station.is_empty() || t.station.eq_ignore_ascii_case(&hdr.station))
            && t.duration_ms.abs_diff(hdr.duration_ms) <= 3_000
    })
}

/// Read /tmp/.locomo.track if present and return (header, mp3_bytes).
fn read_relay_track() -> Option<(RelayTrackHeader, Vec<u8>)> {
    let mut file = BufReader::new(File::open(TRACK).ok()?);
    let mut header_bytes = Vec::new();
    (&mut file).take(1024).read_until(b'\n', &mut header_bytes).ok()?;
    if header_bytes.last() != Some(&b'\n') {
        return None;
    }
    let header: RelayTrackHeader = serde_json::from_slice(&header_bytes).ok()?;
    let mut audio = Vec::new();
    file.read_to_end(&mut audio).ok()?;
    if audio.len() < 1024 {
        return None;
    }
    Some((header, audio))
}

fn next_req_id(counter: &mut u32) -> u32 {
    if *counter == 0 {
        *counter = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .subsec_nanos()
            .max(1);
    } else {
        *counter = counter.wrapping_add(1).max(1);
    }
    *counter
}

/// Fetch library pages over the remote Chariot relay when LAN is unavailable.
fn fetch_library_via_relay(counter: &mut u32, evt: &Sender<SyncEvent>) -> Option<Vec<Track>> {
    let mut all = Vec::new();
    for page in 0..125usize {
        let req = next_req_id(counter);
        let _ = publish_tmp(
            BROWSE,
            json!({"request": req, "query": "", "page": page, "favorites": false}),
        );
        let mut got: Option<RelayLibraryPage> = None;
        for _ in 0..40 {
            if let Ok(bytes) = fs::read(LIBRARY) {
                if let Ok(list) = serde_json::from_slice::<RelayLibraryPage>(&bytes) {
                    if list.request == req {
                        got = Some(list);
                        break;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        let page_res = got?;
        if !page_res.error.is_empty() {
            let _ = evt.send(SyncEvent::MacStatus(page_res.error));
            return None;
        }
        for s in page_res.tracks {
            all.push(Track {
                id: s.id,
                title: s.title,
                station: s.station,
                duration_ms: s.duration_ms,
                favorite: s.favorite,
                played: s.played,
                remake: s.remake,
                created_at: s.created_at,
            });
        }
        if !page_res.more {
            break;
        }
    }
    Some(normalize_mac_tracks(all))
}

/// Request a track over the remote Chariot relay and save it persistently into /data/music/tracks/.
fn download_via_relay(
    track_id: &str,
    last_relay_id: &mut String,
    progress_label: &str,
    evt: &Sender<SyncEvent>,
) -> Result<(), String> {
    let mut last_seen_status = read_mac_status();
    if status_means_offline(&last_seen_status) {
        return Err(last_seen_status);
    }
    let _ = evt.send(SyncEvent::SyncProgress(progress_label.into()));
    publish_tmp(REQUEST, json!({"track": track_id})).map_err(|e| e.to_string())?;
    for _ in 0..180 {
        std::thread::sleep(Duration::from_millis(250));
        if let Some((hdr, audio)) = read_relay_track() {
            if hdr.id != *last_relay_id {
                *last_relay_id = hdr.id.clone();
                library::save_track_bytes(track_id, &audio).map_err(|e| e.to_string())?;
                return Ok(());
            }
        }
        let st = read_mac_status();
        if !st.is_empty() && st != last_seen_status {
            last_seen_status = st.clone();
            let _ = evt.send(SyncEvent::MacStatus(st.clone()));
            if status_means_transfer_error(&st) {
                return Err(st);
            }
        }
    }
    Err("Timed out waiting for relay download".into())
}

fn worker(cmd_rx: Receiver<SyncCmd>, evt: Sender<SyncEvent>) {
    let mut lan: Option<(String, String)> = None; // (base_url, token)
    let mut last_status = String::new();
    let mut last_endpoint_raw = read_endpoint_raw();
    let mut last_probe = Instant::now();
    let mut synced_via_lan = false;
    let mut last_relay_id = read_relay_track().map(|(h, _)| h.id).unwrap_or_default();
    let mut req_counter: u32 = 0;
    let mut pending_fav_sync: Vec<String> = Vec::new();
    let mut fav_sync_total: usize = 0;
    let mut fav_sync_done: usize = 0;
    let mut fav_sync_failed: usize = 0;

    let probe_lan = |current: &mut Option<(String, String)>| -> LinkMode {
        let ep = read_endpoint();
        if let Some(ref ep) = ep {
            if let Some((url, tok)) = current.as_ref() {
                if tok == &ep.token {
                    if let Ok((200, _)) = lan_http(url, tok, "GET", "/v1/ping", 2) {
                        return LinkMode::Lan;
                    }
                }
            }
            if let Some(url) = find_working_lan(ep) {
                println!("music: connected to Mac LAN server at {url}");
                *current = Some((url, ep.token.clone()));
                return LinkMode::Lan;
            }
        }
        *current = None;
        let st = read_mac_status();
        classify_non_lan_link(&st, ep.is_some())
    };

    let fetch_and_emit_library = |lan: &mut Option<(String, String)>,
                                  mode: &mut LinkMode,
                                  synced_via_lan: &mut bool,
                                  req_counter: &mut u32,
                                  show_progress: bool,
                                  evt: &Sender<SyncEvent>| {
        if let Some((url, tok)) = lan.clone() {
            if show_progress {
                let _ = evt.send(SyncEvent::SyncProgress("Syncing library…".into()));
            }
            match fetch_library_via_lan(&url, &tok) {
                Ok(tracks) => {
                    let count = tracks.len();
                    *synced_via_lan = true;
                    let _ = evt.send(SyncEvent::LibraryUpdated(tracks));
                    if show_progress {
                        let _ = evt.send(SyncEvent::SyncProgress(format!("Synced {count} tracks")));
                    }
                    return;
                }
                Err(_) => {
                    *lan = None;
                    let next_mode = probe_lan(lan);
                    if next_mode != *mode {
                        *mode = next_mode;
                        let _ = evt.send(SyncEvent::Link(*mode));
                    }
                }
            }
        }
        if *mode == LinkMode::Relay {
            if show_progress {
                let _ = evt.send(SyncEvent::SyncProgress("Syncing library via relay…".into()));
            }
            if let Some(tracks) = fetch_library_via_relay(req_counter, evt) {
                let count = tracks.len();
                let _ = evt.send(SyncEvent::LibraryUpdated(tracks));
                if show_progress {
                    let _ = evt.send(SyncEvent::SyncProgress(format!("Synced {count} tracks")));
                }
            } else if show_progress {
                let _ = evt.send(SyncEvent::SyncProgress(String::new()));
            }
        } else if show_progress {
            let _ = evt.send(SyncEvent::SyncProgress(String::new()));
        }
    };

    // Initial connect + status + library refresh on startup
    let mut mode = probe_lan(&mut lan);
    let _ = evt.send(SyncEvent::Link(mode));
    let init_status = read_mac_status();
    if !init_status.is_empty() {
        last_status = init_status.clone();
        let _ = evt.send(SyncEvent::MacStatus(init_status));
    }
    if mode.is_connected() {
        fetch_and_emit_library(&mut lan, &mut mode, &mut synced_via_lan, &mut req_counter, false, &evt);
    }

    loop {
        let timeout = if pending_fav_sync.is_empty() {
            Duration::from_millis(500)
        } else {
            Duration::from_millis(50)
        };
        match cmd_rx.recv_timeout(timeout) {
            Ok(SyncCmd::RefreshLibrary) => {
                mode = probe_lan(&mut lan);
                last_probe = Instant::now();
                last_endpoint_raw = read_endpoint_raw();
                let _ = evt.send(SyncEvent::Link(mode));
                if mode == LinkMode::Offline {
                    let _ = evt.send(SyncEvent::SyncProgress(String::new()));
                    let st = read_mac_status();
                    if !st.is_empty() {
                        last_status = st.clone();
                        let _ = evt.send(SyncEvent::MacStatus(st));
                    } else {
                        let _ = evt.send(SyncEvent::MacStatus(
                            "Connect to Violet Agent on Mac to sync.".into(),
                        ));
                    }
                } else {
                    fetch_and_emit_library(
                        &mut lan,
                        &mut mode,
                        &mut synced_via_lan,
                        &mut req_counter,
                        true,
                        &evt,
                    );
                }
            }
            Ok(SyncCmd::DownloadAndPlay(id)) => {
                let key = id.trim().to_lowercase();
                if library::is_builtin(&id) || library::is_local(&id) || library::is_local(&key) {
                    let _ = evt.send(SyncEvent::TrackCached { id, play_now: true });
                    continue;
                }
                if lan.is_none() {
                    let next = probe_lan(&mut lan);
                    last_probe = Instant::now();
                    if next != mode {
                        mode = next;
                        let _ = evt.send(SyncEvent::Link(mode));
                    }
                }
                let mut done = false;
                if let Some((url, tok)) = lan.clone() {
                    let _ = evt.send(SyncEvent::SyncProgress("Downloading over Wi-Fi…".into()));
                    match lan_http(&url, &tok, "GET", &format!("/v1/audio/{key}.mp3"), 30) {
                        Ok((200, bytes)) if bytes.len() > 1024 => {
                            if library::save_track_bytes(&key, &bytes).is_ok() {
                                println!("music: cached {key} ({} B via LAN)", bytes.len());
                                let _ = evt.send(SyncEvent::SyncProgress(String::new()));
                                let _ = evt.send(SyncEvent::TrackCached { id: key.clone(), play_now: true });
                                done = true;
                            }
                        }
                        Ok((400 | 404, _)) => {
                            let _ = evt.send(SyncEvent::SyncProgress(String::new()));
                            let _ = evt.send(SyncEvent::DownloadFailed {
                                id: key.clone(),
                                error: "Track unavailable on Mac".into(),
                            });
                            done = true;
                        }
                        _ => {
                            lan = None;
                            let next = probe_lan(&mut lan);
                            if next != mode {
                                mode = next;
                                let _ = evt.send(SyncEvent::Link(mode));
                            }
                        }
                    }
                }
                if !done {
                    if mode == LinkMode::Offline {
                        let _ = evt.send(SyncEvent::SyncProgress(String::new()));
                        let _ = evt.send(SyncEvent::DownloadFailed {
                            id: key,
                            error: "Offline — connect to Mac to play".into(),
                        });
                    } else {
                        match download_via_relay(&key, &mut last_relay_id, "Downloading via relay…", &evt) {
                            Ok(()) => {
                                let _ = evt.send(SyncEvent::SyncProgress(String::new()));
                                let _ = evt.send(SyncEvent::TrackCached { id: key, play_now: true });
                            }
                            Err(e) => {
                                let _ = evt.send(SyncEvent::SyncProgress(String::new()));
                                let _ = evt.send(SyncEvent::DownloadFailed { id: key, error: e });
                            }
                        }
                    }
                }
            }
            Ok(SyncCmd::SyncFavorites(ids)) => {
                pending_fav_sync = filter_sync_favorite_ids(ids, library::is_local);
                fav_sync_total = pending_fav_sync.len();
                fav_sync_done = 0;
                fav_sync_failed = 0;
                if fav_sync_total == 0 {
                    let _ = evt.send(SyncEvent::SyncProgress("All favorites saved on Violet!".into()));
                } else {
                    if lan.is_none() {
                        mode = probe_lan(&mut lan);
                        last_probe = Instant::now();
                        let _ = evt.send(SyncEvent::Link(mode));
                    }
                    if mode == LinkMode::Offline {
                        pending_fav_sync.clear();
                        let _ = evt.send(SyncEvent::SyncProgress(
                            "Offline — connect to Mac to save favorites".into(),
                        ));
                    } else {
                        let _ = evt.send(SyncEvent::SyncProgress(format!(
                            "Saving favorites 0/{fav_sync_total}…"
                        )));
                    }
                }
            }
            Ok(SyncCmd::ToggleFavorite(id)) => {
                if library::is_builtin(&id) {
                    continue;
                }
                let key = id.trim().to_lowercase();
                if lan.is_none() {
                    let next = probe_lan(&mut lan);
                    last_probe = Instant::now();
                    if next != mode {
                        mode = next;
                        let _ = evt.send(SyncEvent::Link(mode));
                    }
                }
                if let Some((url, tok)) = lan.clone() {
                    match lan_http(&url, &tok, "POST", &format!("/v1/favorite/{key}"), 5) {
                        Ok((200, body)) => {
                            if let Ok(v) = serde_json::from_slice::<Value>(&body) {
                                if let Some(fav) = v["favorite"].as_bool() {
                                    let _ = evt.send(SyncEvent::FavoriteUpdated {
                                        id: key,
                                        favorite: fav,
                                    });
                                }
                            }
                        }
                        Err(_) => {
                            lan = None;
                            let next = probe_lan(&mut lan);
                            if next != mode {
                                mode = next;
                                let _ = evt.send(SyncEvent::Link(mode));
                            }
                        }
                        Ok(_) => {}
                    }
                }
            }
            Ok(SyncCmd::MarkPlayed(id)) => {
                if library::is_builtin(&id) {
                    continue;
                }
                let key = id.trim().to_lowercase();
                if let Some((url, tok)) = &lan {
                    let _ = lan_http(url, tok, "POST", &format!("/v1/played/{key}"), 4);
                }
            }
            Ok(SyncCmd::Generate { station, length, count, overnight }) => {
                let payload = json!({
                    "station": station,
                    "length": length,
                    "count": count,
                    "overnight": overnight,
                });
                match publish_tmp(REQUEST, payload) {
                    Ok(()) => {
                        let msg = if overnight {
                            "Arming overnight batch on Mac…".into()
                        } else {
                            format!("Requested {station} on Mac…")
                        };
                        let _ = evt.send(SyncEvent::MacStatus(msg));
                    }
                    Err(e) => {
                        let _ = evt.send(SyncEvent::MacStatus(format!(
                            "Could not send request: {e}"
                        )));
                    }
                }
            }
            Ok(SyncCmd::Control(action)) => {
                match publish_tmp(REQUEST, json!({"control": action})) {
                    Ok(()) => {
                        let msg = match action.as_str() {
                            "disarm" => "Disarming overnight batch on Mac…",
                            _ => "Stopping generation on Mac…",
                        };
                        let _ = evt.send(SyncEvent::MacStatus(msg.into()));
                    }
                    Err(e) => {
                        let _ = evt.send(SyncEvent::MacStatus(format!(
                            "Could not send control: {e}"
                        )));
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Background favorites sync (1 track per tick so user commands stay instant!)
                if let Some(id) = pending_fav_sync.first().cloned() {
                    pending_fav_sync.remove(0);
                    if library::is_local(&id) {
                        fav_sync_done += 1;
                    } else {
                        let mut ok = false;
                        let mut server_missing = false;
                        if let Some((url, tok)) = lan.clone() {
                            match lan_http(&url, &tok, "GET", &format!("/v1/audio/{id}.mp3"), 30) {
                                Ok((200, bytes)) if bytes.len() > 1024 => {
                                    ok = library::save_track_bytes(&id, &bytes).is_ok();
                                }
                                Ok((400 | 404, _)) => {
                                    server_missing = true;
                                }
                                _ => {
                                    lan = None;
                                    let next = probe_lan(&mut lan);
                                    if next != mode {
                                        mode = next;
                                        let _ = evt.send(SyncEvent::Link(mode));
                                    }
                                }
                            }
                        }
                        if !ok && !server_missing && mode == LinkMode::Relay {
                            let label = format!(
                                "Saving favorites {fav_sync_done}/{fav_sync_total} (relay)…"
                            );
                            ok = download_via_relay(&id, &mut last_relay_id, &label, &evt).is_ok();
                        }
                        if ok {
                            fav_sync_done += 1;
                            let _ = evt.send(SyncEvent::TrackCached { id, play_now: false });
                        } else {
                            fav_sync_failed += 1;
                        }
                    }
                    if pending_fav_sync.is_empty() {
                        let done_msg = if fav_sync_failed == 0 {
                            format!("Saved {fav_sync_done}/{fav_sync_total} favorites on Violet")
                        } else {
                            format!(
                                "Saved {fav_sync_done}/{fav_sync_total} favorites ({fav_sync_failed} failed)"
                            )
                        };
                        let _ = evt.send(SyncEvent::SyncProgress(done_msg));
                    } else {
                        let _ = evt.send(SyncEvent::SyncProgress(format!(
                            "Saving favorites {fav_sync_done}/{fav_sync_total}…"
                        )));
                    }
                }

                // Forward Mac status updates and detect endpoint/link changes.
                let st = read_mac_status();
                let status_changed = st != last_status;
                if status_changed && !st.is_empty() {
                    last_status = st.clone();
                    let _ = evt.send(SyncEvent::MacStatus(st));
                }
                let ep_raw = read_endpoint_raw();
                let endpoint_changed = ep_raw != last_endpoint_raw;
                if endpoint_changed {
                    last_endpoint_raw = ep_raw;
                }
                let should_reprobe = endpoint_changed
                    || status_changed
                    || (mode != LinkMode::Lan && last_probe.elapsed() >= Duration::from_secs(4));
                if should_reprobe && pending_fav_sync.is_empty() {
                    let prev_mode = mode;
                    mode = probe_lan(&mut lan);
                    last_probe = Instant::now();
                    if mode != prev_mode {
                        let _ = evt.send(SyncEvent::Link(mode));
                        if (prev_mode == LinkMode::Offline && mode.is_connected())
                            || (mode == LinkMode::Lan && !synced_via_lan)
                        {
                            fetch_and_emit_library(
                                &mut lan,
                                &mut mode,
                                &mut synced_via_lan,
                                &mut req_counter,
                                false,
                                &evt,
                            );
                        }
                    }
                }

                // Check for newly generated tracks arriving via /tmp/.locomo.track
                if let Some((hdr, audio)) = read_relay_track() {
                    if hdr.id != last_relay_id {
                        last_relay_id = hdr.id.clone();
                        let mut emitted_real = false;
                        if let Some((url, tok)) = lan.clone() {
                            if let Ok(tracks) = fetch_library_via_lan(&url, &tok) {
                                synced_via_lan = true;
                                if let Some(real) = match_generated_track(&tracks, &hdr).cloned() {
                                    let _ = library::save_track_bytes(&real.id, &audio);
                                    let _ = evt.send(SyncEvent::LibraryUpdated(tracks));
                                    let _ = evt.send(SyncEvent::GeneratedTrack(real));
                                    emitted_real = true;
                                } else {
                                    let fallback_id = hdr.id.to_lowercase();
                                    let _ = library::save_track_bytes(&fallback_id, &audio);
                                    let t = Track {
                                        id: fallback_id,
                                        title: hdr.title.clone(),
                                        station: if hdr.station.is_empty() {
                                            "Locomo Music".into()
                                        } else {
                                            hdr.station.clone()
                                        },
                                        duration_ms: hdr.duration_ms,
                                        favorite: false,
                                        played: false,
                                        remake: false,
                                        created_at: now_unix_secs(),
                                    };
                                    let _ = evt.send(SyncEvent::LibraryUpdated(tracks));
                                    let _ = evt.send(SyncEvent::GeneratedTrack(t));
                                    emitted_real = true;
                                }
                            }
                        }
                        if !emitted_real {
                            let fallback_id = hdr.id.to_lowercase();
                            let _ = library::save_track_bytes(&fallback_id, &audio);
                            let t = Track {
                                id: fallback_id,
                                title: hdr.title,
                                station: if hdr.station.is_empty() {
                                    "Locomo Music".into()
                                } else {
                                    hdr.station
                                },
                                duration_ms: hdr.duration_ms,
                                favorite: false,
                                played: false,
                                remake: false,
                                created_at: now_unix_secs(),
                            };
                            let _ = evt.send(SyncEvent::GeneratedTrack(t));
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn link_mode_labels_and_connectivity() {
        assert!(LinkMode::Lan.is_connected());
        assert!(LinkMode::Relay.is_connected());
        assert!(!LinkMode::Offline.is_connected());
        assert_eq!(LinkMode::Lan.label(), "Mac · LAN");
        assert_eq!(LinkMode::Relay.label(), "Mac · Relay");
        assert_eq!(LinkMode::Offline.label(), "Offline");
    }

    #[test]
    fn classify_non_lan_link_distinguishes_offline_and_relay() {
        assert_eq!(classify_non_lan_link("", false), LinkMode::Offline);
        assert_eq!(classify_non_lan_link("", true), LinkMode::Relay);
        assert_eq!(
            classify_non_lan_link("Waiting for Violet Agent on the Mac…", true),
            LinkMode::Offline
        );
        assert_eq!(
            classify_non_lan_link("Connect to Violet Agent on the Mac and enable Locomo there.", true),
            LinkMode::Offline
        );
        assert_eq!(
            classify_non_lan_link("Enable Locomo Music on the Mac.", true),
            LinkMode::Offline
        );
        assert_eq!(
            classify_non_lan_link("Locomo Music is connected.", false),
            LinkMode::Relay
        );
        assert_eq!(
            classify_non_lan_link("Locomo is making Cool Jazz music…", true),
            LinkMode::Relay
        );
    }

    #[test]
    fn filter_sync_favorite_ids_skips_builtin_local_and_duplicates() {
        let ids = vec![
            "faceplate-tape-0".into(),
            "locomo-house-2-december-1".into(),
            "A1B2-LOCAL".into(),
            "C3D4-REMOTE".into(),
            "c3d4-remote".into(),
            "".into(),
            "e5f6-remote".into(),
        ];
        let out = filter_sync_favorite_ids(ids, |id| id == "a1b2-local");
        assert_eq!(out, vec!["c3d4-remote", "e5f6-remote"]);
    }

    #[test]
    fn normalize_mac_tracks_deduplicates_and_filters_synth() {
        let tracks = vec![
            Track {
                id: "ABC-1".into(),
                title: "First".into(),
                station: "Cool Jazz".into(),
                duration_ms: 120_000,
                favorite: true,
                played: false,
                remake: false,
                created_at: 1_796_202_000,
            },
            Track {
                id: "abc-1".into(),
                title: "Duplicate".into(),
                station: "Cool Jazz".into(),
                duration_ms: 120_000,
                favorite: false,
                played: false,
                remake: false,
                created_at: 0,
            },
            Track {
                id: "faceplate-tape-0".into(),
                title: "Synth".into(),
                station: "Field tape".into(),
                duration_ms: 60_000,
                favorite: false,
                played: false,
                remake: false,
                created_at: 0,
            },
        ];
        let out = normalize_mac_tracks(tracks);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, "abc-1");
        assert_eq!(out[0].title, "First");
        assert!(out[0].favorite);
        assert_eq!(out[0].created_at, 1_796_202_000);
    }

    #[test]
    fn match_generated_track_finds_real_uuid() {
        let tracks = vec![
            Track {
                id: "real-uuid-2".into(),
                title: "Velvet Smoke".into(),
                station: "Cool Jazz".into(),
                duration_ms: 148_200,
                favorite: false,
                played: false,
                remake: false,
                created_at: 1_796_254_200,
            },
            Track {
                id: "real-uuid-1".into(),
                title: "Other".into(),
                station: "House".into(),
                duration_ms: 120_000,
                favorite: true,
                played: true,
                remake: false,
                created_at: 1_796_202_000,
            },
        ];
        let hdr = RelayTrackHeader {
            id: "temp-job-uuid".into(),
            title: "velvet smoke".into(),
            duration_ms: 148_000,
            station: "Cool Jazz".into(),
        };
        let found = match_generated_track(&tracks, &hdr).unwrap();
        assert_eq!(found.id, "real-uuid-2");
    }

    #[test]
    fn relay_library_page_parses_mac_library_entry_json() {
        // Matches LocomoPlugin.LibraryEntry from companion/mac/VioletAgent/LocomoPlugin.swift
        let raw = json!({
            "request": 42,
            "tracks": [{
                "id": "a1b2c3d4-0000-0000-0000-000000000001",
                "title": "Rain on Glass",
                "station": "Lo-Fi Hip-Hop",
                "duration_ms": 134500,
                "favorite": true
            }],
            "more": false
        });
        let page: RelayLibraryPage = serde_json::from_value(raw).unwrap();
        assert_eq!(page.request, 42);
        assert!(!page.more);
        assert!(page.error.is_empty());
        assert_eq!(page.tracks.len(), 1);
        let s = &page.tracks[0];
        assert_eq!(s.id, "a1b2c3d4-0000-0000-0000-000000000001");
        assert_eq!(s.station, "Lo-Fi Hip-Hop");
        assert_eq!(s.duration_ms, 134_500);
        assert!(s.favorite);
        assert!(!s.played);
        assert!(!s.remake);
        assert_eq!(s.created_at, 0);
    }

    #[test]
    fn lan_http_fetches_library_and_toggles_favorite() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://{addr}");
        let token = "secret-test-token";

        let server = std::thread::spawn(move || {
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req_line = String::new();
                reader.read_line(&mut req_line).unwrap();
                let mut auth_ok = false;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if line.trim() == "Authorization: Bearer secret-test-token" {
                        auth_ok = true;
                    }
                }
                let (status, body) = if !auth_ok {
                    ("401 Unauthorized", r#"{"error":"unauthorized"}"#.to_string())
                } else if req_line.starts_with("GET /v1/ping ") {
                    ("200 OK", r#"{"ok":true}"#.to_string())
                } else if req_line.starts_with("GET /v1/library ") {
                    (
                        "200 OK",
                        json!([{
                            "id": "01234567-89ab-cdef-0123-456789abcdef",
                            "title": "Sunset Drive",
                            "station": "Synth-Pop",
                            "duration_ms": 175000,
                            "favorite": true,
                            "played": false,
                            "remake": false,
                            "created_at": 1796202000000i64
                        }])
                        .to_string(),
                    )
                } else if req_line.starts_with("POST /v1/favorite/01234567-89ab-cdef-0123-456789abcdef ") {
                    (
                        "200 OK",
                        r#"{"id":"01234567-89ab-cdef-0123-456789abcdef","favorite":false}"#.to_string(),
                    )
                } else {
                    ("404 Not Found", "not found".to_string())
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(resp.as_bytes()).unwrap();
            }
        });

        let ep = Endpoint { urls: vec![url.clone()], token: token.into() };
        assert_eq!(find_working_lan(&ep).as_deref(), Some(url.as_str()));

        let tracks = fetch_library_via_lan(&url, token).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].id, "01234567-89ab-cdef-0123-456789abcdef");
        assert_eq!(tracks[0].station, "Synth-Pop");
        assert_eq!(tracks[0].duration_ms, 175_000);
        assert!(tracks[0].favorite);
        assert_eq!(tracks[0].created_at, 1_796_202_000_000);

        let (code, body) = lan_http(
            &url,
            token,
            "POST",
            "/v1/favorite/01234567-89ab-cdef-0123-456789abcdef",
            5,
        )
        .unwrap();
        assert_eq!(code, 200);
        let v: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["favorite"].as_bool(), Some(false));

        server.join().unwrap();
    }
}
