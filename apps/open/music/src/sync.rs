//! Dual-path Mac sync engine:
//! 1. Fast LAN HTTP (when on the same Wi-Fi as the Mac) — 5ms library sync, Wi-Fi speed downloads.
//! 2. Remote Chariot relay fallback (on ANY Wi-Fi anywhere in the world) via /tmp/.locomo.*.
//! All downloaded tracks are saved persistently in /data/music/tracks/<id>.mp3.
use crate::library::{self, Track};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkMode {
    Lan,
    Relay,
    Offline,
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

fn read_endpoint() -> Option<Endpoint> {
    let bytes = fs::read(ENDPOINT).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn publish_tmp(path: &str, value: Value) -> io::Result<()> {
    let staged = format!("{path}.music");
    fs::write(&staged, value.to_string())?;
    fs::rename(staged, path)
}

fn read_mac_status() -> String {
    fs::read_to_string(STATUS).unwrap_or_default()
}

/// Minimal HTTP/1.1 client over plain TCP for the local LAN Mac server.
fn lan_http(url: &str, token: &str, method: &str, path: &str, timeout_secs: u64) -> io::Result<(u16, Vec<u8>)> {
    let host_port = url.strip_prefix("http://").ok_or_else(|| io::Error::other("bad url"))?;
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
    station: String,
    duration_ms: u64,
    favorite: bool,
}

#[derive(Deserialize)]
struct RelayLibraryPage {
    request: u32,
    tracks: Vec<RelayLibrarySong>,
    more: bool,
    #[serde(default)]
    error: String,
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
    for page in 0..40usize {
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
                played: true,
                remake: false,
                created_at: 0,
            });
        }
        if !page_res.more {
            break;
        }
    }
    Some(all)
}

/// Request a track over the remote Chariot relay and save it persistently into /data/music/tracks/.
fn download_via_relay(track_id: &str, last_relay_id: &mut String, evt: &Sender<SyncEvent>) -> Result<(), String> {
    let _ = evt.send(SyncEvent::SyncProgress("Downloading via relay…".into()));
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
    }
    Err("Timed out waiting for relay download".into())
}

fn worker(cmd_rx: Receiver<SyncCmd>, evt: Sender<SyncEvent>) {
    let mut lan: Option<(String, String)> = None; // (base_url, token)
    let mut last_status = String::new();
    let mut last_relay_id = read_relay_track().map(|(h, _)| h.id).unwrap_or_default();
    let mut req_counter: u32 = 0;
    let mut pending_fav_sync: Vec<String> = Vec::new();
    let mut fav_sync_total: usize = 0;
    let mut fav_sync_done: usize = 0;

    let probe_lan = |current: &mut Option<(String, String)>| -> LinkMode {
        if let Some(ep) = read_endpoint() {
            if let Some((url, tok)) = current.as_ref() {
                if tok == &ep.token {
                    if let Ok((200, _)) = lan_http(url, tok, "GET", "/v1/ping", 2) {
                        return LinkMode::Lan;
                    }
                }
            }
            if let Some(url) = find_working_lan(&ep) {
                println!("music: connected to Mac LAN server at {url}");
                *current = Some((url, ep.token));
                return LinkMode::Lan;
            }
        }
        *current = None;
        let st = read_mac_status();
        if st.contains("connected") || st.contains("ready") || st.contains("Receiving") || st.contains("Opening") {
            LinkMode::Relay
        } else if read_endpoint().is_some() {
            LinkMode::Relay
        } else {
            LinkMode::Offline
        }
    };

    // Initial connect + library refresh on startup
    let mut mode = probe_lan(&mut lan);
    let _ = evt.send(SyncEvent::Link(mode.clone()));
    if let Some((url, tok)) = &lan {
        if let Ok((200, body)) = lan_http(url, tok, "GET", "/v1/library", 10) {
            if let Ok(tracks) = serde_json::from_slice::<Vec<Track>>(&body) {
                // (main.rs writes library.json as it takes these in: one writer)
                let _ = evt.send(SyncEvent::LibraryUpdated(tracks));
            }
        }
    } else if mode == LinkMode::Relay {
        if let Some(tracks) = fetch_library_via_relay(&mut req_counter, &evt) {
            // (main.rs writes library.json as it takes these in: one writer)
            let _ = evt.send(SyncEvent::LibraryUpdated(tracks));
        }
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
                let _ = evt.send(SyncEvent::Link(mode.clone()));
                if let Some((url, tok)) = &lan {
                    if let Ok((200, body)) = lan_http(url, tok, "GET", "/v1/library", 10) {
                        if let Ok(tracks) = serde_json::from_slice::<Vec<Track>>(&body) {
                            // (main.rs writes library.json as it takes these in: one writer)
                            let _ = evt.send(SyncEvent::LibraryUpdated(tracks));
                        }
                    }
                } else if let Some(tracks) = fetch_library_via_relay(&mut req_counter, &evt) {
                    // (main.rs writes library.json as it takes these in: one writer)
                    let _ = evt.send(SyncEvent::LibraryUpdated(tracks));
                }
            }
            Ok(SyncCmd::DownloadAndPlay(id)) => {
                if library::is_local(&id) {
                    let _ = evt.send(SyncEvent::TrackCached { id, play_now: true });
                    continue;
                }
                if lan.is_none() {
                    mode = probe_lan(&mut lan);
                    let _ = evt.send(SyncEvent::Link(mode.clone()));
                }
                let mut done = false;
                if let Some((url, tok)) = &lan {
                    let _ = evt.send(SyncEvent::SyncProgress("Downloading over Wi-Fi…".into()));
                    match lan_http(url, tok, "GET", &format!("/v1/audio/{id}.mp3"), 30) {
                        Ok((200, bytes)) if bytes.len() > 1024 => {
                            if library::save_track_bytes(&id, &bytes).is_ok() {
                                println!("music: cached {id} ({} B via LAN)", bytes.len());
                                let _ = evt.send(SyncEvent::SyncProgress(String::new()));
                                let _ = evt.send(SyncEvent::TrackCached { id: id.clone(), play_now: true });
                                done = true;
                            }
                        }
                        _ => {
                            lan = None;
                        }
                    }
                }
                if !done {
                    match download_via_relay(&id, &mut last_relay_id, &evt) {
                        Ok(()) => {
                            let _ = evt.send(SyncEvent::SyncProgress(String::new()));
                            let _ = evt.send(SyncEvent::TrackCached { id, play_now: true });
                        }
                        Err(e) => {
                            let _ = evt.send(SyncEvent::SyncProgress(String::new()));
                            let _ = evt.send(SyncEvent::DownloadFailed { id, error: e });
                        }
                    }
                }
            }
            Ok(SyncCmd::SyncFavorites(ids)) => {
                pending_fav_sync = ids.into_iter().filter(|id| !library::is_local(id)).collect();
                fav_sync_total = pending_fav_sync.len();
                fav_sync_done = 0;
                if fav_sync_total == 0 {
                    let _ = evt.send(SyncEvent::SyncProgress("All favorites saved on Moto!".into()));
                } else {
                    if lan.is_none() {
                        mode = probe_lan(&mut lan);
                        let _ = evt.send(SyncEvent::Link(mode.clone()));
                    }
                    let _ = evt.send(SyncEvent::SyncProgress(format!(
                        "Saving favorites 0/{fav_sync_total}…"
                    )));
                }
            }
            Ok(SyncCmd::ToggleFavorite(id)) => {
                if let Some((url, tok)) = &lan {
                    if let Ok((200, body)) = lan_http(url, tok, "POST", &format!("/v1/favorite/{id}"), 5) {
                        if let Ok(v) = serde_json::from_slice::<Value>(&body) {
                            if let Some(fav) = v["favorite"].as_bool() {
                                let _ = evt.send(SyncEvent::FavoriteUpdated { id, favorite: fav });
                            }
                        }
                    }
                }
            }
            Ok(SyncCmd::MarkPlayed(id)) => {
                if let Some((url, tok)) = &lan {
                    let _ = lan_http(url, tok, "POST", &format!("/v1/played/{id}"), 4);
                }
            }
            Ok(SyncCmd::Generate { station, length, count, overnight }) => {
                let _ = publish_tmp(
                    REQUEST,
                    json!({"station": station, "length": length, "count": count, "overnight": overnight}),
                );
                let _ = evt.send(SyncEvent::MacStatus(format!("Requested {station} on Mac…")));
            }
            Ok(SyncCmd::Control(action)) => {
                let _ = publish_tmp(REQUEST, json!({"control": action}));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Background favorites sync (1 track per tick so user commands stay instant!)
                if let Some(id) = pending_fav_sync.first().cloned() {
                    pending_fav_sync.remove(0);
                    if !library::is_local(&id) {
                        let ok = if let Some((url, tok)) = &lan {
                            if let Ok((200, bytes)) = lan_http(url, tok, "GET", &format!("/v1/audio/{id}.mp3"), 30) {
                                bytes.len() > 1024 && library::save_track_bytes(&id, &bytes).is_ok()
                            } else {
                                false
                            }
                        } else {
                            download_via_relay(&id, &mut last_relay_id, &evt).is_ok()
                        };
                        if ok {
                            fav_sync_done += 1;
                            let _ = evt.send(SyncEvent::TrackCached { id, play_now: false });
                        }
                    } else {
                        fav_sync_done += 1;
                    }
                    if pending_fav_sync.is_empty() {
                        let _ = evt.send(SyncEvent::SyncProgress(format!(
                            "Saved {fav_sync_done}/{fav_sync_total} favorites on Moto"
                        )));
                    } else {
                        let _ = evt.send(SyncEvent::SyncProgress(format!(
                            "Saving favorites {fav_sync_done}/{fav_sync_total}…"
                        )));
                    }
                }

                // Check for newly generated tracks arriving via /tmp/.locomo.track
                let st = read_mac_status();
                if st != last_status && !st.is_empty() {
                    last_status = st.clone();
                    let _ = evt.send(SyncEvent::MacStatus(st));
                }
                if let Some((hdr, audio)) = read_relay_track() {
                    if hdr.id != last_relay_id {
                        last_relay_id = hdr.id.clone();
                        let _ = library::save_track_bytes(&hdr.id, &audio);
                        let t = Track {
                            id: hdr.id.clone(),
                            title: hdr.title,
                            station: if hdr.station.is_empty() { "Locomo Music".into() } else { hdr.station },
                            duration_ms: hdr.duration_ms,
                            favorite: false,
                            played: false,
                            remake: false,
                            created_at: 0,
                        };
                        let _ = evt.send(SyncEvent::GeneratedTrack(t));
                        // Refresh library from Mac so the new track gets its real UUID/metadata
                        if let Some((url, tok)) = &lan {
                            if let Ok((200, body)) = lan_http(url, tok, "GET", "/v1/library", 10) {
                                if let Ok(tracks) = serde_json::from_slice::<Vec<Track>>(&body) {
                                    // (main.rs writes library.json as it takes these in: one writer)
                                    let _ = evt.send(SyncEvent::LibraryUpdated(tracks));
                                }
                            }
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}
