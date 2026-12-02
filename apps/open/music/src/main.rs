//! Locomo Music for VioletOS — built from scratch in Rust.
//! Smooth momentum-scrolling Stations & Playlists, persistent local MP3 storage in
//! /data/music/tracks/, dual-path Mac sync (fast LAN Wi-Fi + remote Chariot relay),
//! and Mac-powered song generation.
mod library;
mod player;
mod synth;
mod style;
mod sync;
mod ui;
mod faceplate;

use library::{Track, STATIONS};
use std::collections::HashSet;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use sync::{LinkMode, SyncCmd, SyncEvent};
use ui::{Picker, PlaylistKind, UiState, View};
use violet::{
    device::{FOCUS_LOST, LIFECYCLE, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    keyboard::{Key, Keyboard},
    Fonts, Screen,
};

fn read_volume() -> u32 {
    violet::device::fields(&violet::device::sys("audio"))
        .get("volume")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(12)
        .min(15)
}

fn set_volume(cmd: &str) -> Option<u32> {
    violet::device::fields(&violet::device::sys(cmd))
        .get("volume")
        .and_then(|v| v.parse::<u32>().ok())
        .map(|v| v.min(15))
}

fn compute_filtered(tracks: &[Track], view: &View, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    tracks
        .iter()
        .enumerate()
        .filter_map(|(i, tr)| {
            let matches_view = match view {
                View::Playlist(PlaylistKind::Tape(name)) => tr.station == *name,
                View::Playlist(PlaylistKind::Favorites) => tr.favorite,
                View::Playlist(PlaylistKind::AllSongs) => true,
                View::Playlist(PlaylistKind::Station(si)) => {
                    STATIONS.get(*si).is_some_and(|&name| tr.station == name)
                }
                _ => false,
            };
            if !matches_view {
                return None;
            }
            if !q.is_empty()
                && !tr.title.to_lowercase().contains(&q)
                && !tr.station.to_lowercase().contains(&q)
            {
                return None;
            }
            Some(i)
        })
        .collect()
}

fn max_scroll_for(view: &View, filtered_len: usize, gen_picker: Option<Picker>, has_mini: bool, has_kb: bool) -> f32 {
    let bottom = ui::list_bottom(has_mini, has_kb);
    match view {
        View::Stations => {
            let avail = (bottom - ui::CONTENT_TOP).max(1);
            (ui::stations_content_height() - avail).max(0) as f32
        }
        View::Playlist(_) => {
            let avail = (bottom - ui::PL_LIST_TOP).max(1);
            let total = (filtered_len as i32) * ui::PL_ROW_H + 24;
            (total - avail).max(0) as f32
        }
        View::Generate if gen_picker.is_some() => {
            let count = if gen_picker == Some(Picker::Station) { STATIONS.len() } else { ui::LENGTHS.len() };
            let avail = (bottom - ui::CONTENT_TOP).max(1);
            ((count as i32) * 98 + 32 - avail).max(0) as f32
        }
        _ => 0.0,
    }
}

fn main() {
    println!("music: Locomo Music starting");
    library::ensure_dirs();

    let mut screen = Screen::open().expect("no screen");
    let events = violet::events().expect("no events");
    let fonts = Fonts::load();
    let mut frame = screen.canvas();

    let mut prefs = library::load_prefs();
    let mut tracks = library::load_index();
    let mut local_ids: HashSet<String> = library::scan_local_ids();
    synth::include(&mut tracks,&mut local_ids);
    println!("music: loaded {} indexed tracks ({} local on Moto)", tracks.len(), local_ids.len());

    let (sync_tx, sync_rx) = sync::spawn();
    let mut player = player::Player::new().ok();

    let mut face = faceplate::Music::new();
    let mut view = View::Stations;
    let mut prev_view = View::Stations;
    let mut scroll = 0.0f32;
    let mut velocity = 0.0f32;
    let mut picker_scroll = 0.0f32;

    // Touch drag tracking
    let mut dragging = false;
    let mut drag_moved = false;
    let mut tape_start = 0u64;
    let mut touch_start = (0i32, 0i32);
    let mut last_y = 0i32;
    let mut last_move = Instant::now();
    let mut vol_dragging = false;

    // Playback queue
    let mut queue: Vec<String> = Vec::new();
    let mut current_id: Option<String> = None;
    let mut downloading_id: Option<String> = None;
    let mut link = LinkMode::Offline;
    let mut sync_msg = String::new();
    let mut mac_status = String::new();
    let mut auto_synced_favs = false;

    // Search & Generate state
    let mut search_active = false;
    let mut query = String::new();
    let mut keyboard: Option<Keyboard> = None;
    let mut gen_mode: usize = 0;
    let mut gen_station: usize = 10; // Cool Jazz
    let mut gen_length: usize = 0;
    let mut gen_count: u32 = 5;
    let mut gen_picker: Option<Picker> = None;

    let mut volume = read_volume();
    let mut vinyl_angle = 0.0f32;
    let mut eq_phase = 0u32;
    let mut focused = true;
    let mut dirty = true;
    let mut last_draw = Instant::now() - Duration::from_secs(1);

    let mut filtered = compute_filtered(&tracks, &view, &query);

    let play_track = |id: String,
                      tracks: &mut [Track],
                      local_ids: &HashSet<String>,
                      player: &mut Option<player::Player>,
                      current_id: &mut Option<String>,
                      downloading_id: &mut Option<String>,
                      sync_tx: &mpsc::Sender<SyncCmd>,
                      sync_msg: &mut String| {
        *current_id = Some(id.clone());
        if let Some(tr) = tracks.iter_mut().find(|t| t.id == id) {
            tr.played = true;
        }
        if synth::song(&id).is_none(){let _ = sync_tx.send(SyncCmd::MarkPlayed(id.clone()));}
        if local_ids.contains(&id) {
            *downloading_id = None;
            sync_msg.clear();
            if let Some(p) = player.as_mut() {
                p.play_file(id.clone(), library::track_path(&id));
            }
            println!("music: playing local {id}");
        } else {
            *downloading_id = Some(id.clone());
            *sync_msg = "Downloading to Moto…".into();
            if let Some(p) = player.as_mut() {
                p.stop();
            }
            let _ = sync_tx.send(SyncCmd::DownloadAndPlay(id));
        }
    };

    let pick_next = |queue: &[String], current_id: &Option<String>, shuffle: bool, repeat: u8, dir: isize| -> Option<String> {
        if queue.is_empty() {
            return None;
        }
        if repeat == 2 && dir > 0 {
            if let Some(cur) = current_id {
                return Some(cur.clone());
            }
        }
        if shuffle && queue.len() > 1 {
            let seed = Instant::now().elapsed().subsec_nanos() as usize
                ^ (std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .subsec_nanos() as usize);
            let mut idx = seed % queue.len();
            if Some(&queue[idx]) == current_id.as_ref() {
                idx = (idx + 1) % queue.len();
            }
            return Some(queue[idx].clone());
        }
        let cur_idx = current_id
            .as_ref()
            .and_then(|c| queue.iter().position(|q| q == c))
            .unwrap_or(0) as isize;
        let next_idx = cur_idx + dir;
        if next_idx < 0 {
            Some(queue[queue.len() - 1].clone())
        } else if next_idx >= queue.len() as isize {
            if repeat >= 1 || dir > 0 {
                Some(queue[0].clone())
            } else {
                None
            }
        } else {
            Some(queue[next_idx as usize].clone())
        }
    };

    loop {
        // 1. Drain sync events from background worker
        while let Ok(ev) = sync_rx.try_recv() {
            match ev {
                SyncEvent::Link(m) => {
                    link = m;
                    dirty = true;
                }
                SyncEvent::LibraryUpdated(new_tracks) => {
                    println!("music: synced {} tracks from Mac", new_tracks.len());
                    tracks = new_tracks;
                    local_ids = library::scan_local_ids();
                    synth::include(&mut tracks,&mut local_ids);
                    filtered = compute_filtered(&tracks, &view, &query);
                    // Automatically sync Favorites over fast LAN on first connect!
                    if !auto_synced_favs && link == LinkMode::Lan {
                        let fav_ids: Vec<String> = tracks
                            .iter()
                            .filter(|t| t.favorite && !local_ids.contains(&t.id))
                            .map(|t| t.id.clone())
                            .collect();
                        if !fav_ids.is_empty() {
                            auto_synced_favs = true;
                            let _ = sync_tx.send(SyncCmd::SyncFavorites(fav_ids));
                        }
                    }
                    dirty = true;
                }
                SyncEvent::TrackCached { id, play_now } => {
                    local_ids.insert(id.clone());
                    if play_now && downloading_id.as_deref() == Some(id.as_str()) {
                        downloading_id = None;
                        sync_msg.clear();
                        if let Some(p) = player.as_mut() {
                            p.play_file(id.clone(), library::track_path(&id));
                        }
                        println!("music: playing newly cached {id}");
                    }
                    dirty = true;
                }
                SyncEvent::DownloadFailed { id, error } => {
                    if downloading_id.as_deref() == Some(id.as_str()) {
                        downloading_id = None;
                        sync_msg = error;
                    }
                    dirty = true;
                }
                SyncEvent::SyncProgress(msg) => {
                    sync_msg = msg;
                    dirty = true;
                }
                SyncEvent::MacStatus(msg) => {
                    mac_status = msg;
                    dirty = true;
                }
                SyncEvent::FavoriteUpdated { id, favorite } => {
                    if let Some(tr) = tracks.iter_mut().find(|t| t.id == id) {
                        tr.favorite = favorite;
                        library::save_index(&tracks);
                        filtered = compute_filtered(&tracks, &view, &query);
                    }
                    dirty = true;
                }
                SyncEvent::GeneratedTrack(tr) => {
                    local_ids.insert(tr.id.clone());
                    if !tracks.iter().any(|t| t.id == tr.id) {
                        tracks.insert(0, tr.clone());
                        library::save_index(&tracks);
                        filtered = compute_filtered(&tracks, &view, &query);
                    }
                    queue = vec![tr.id.clone()];
                    play_track(
                        tr.id,
                        &mut tracks,
                        &local_ids,
                        &mut player,
                        &mut current_id,
                        &mut downloading_id,
                        &sync_tx,
                        &mut sync_msg,
                    );
                    dirty = true;
                }
            }
        }

        // 2. Check if current track finished -> auto-advance queue!
        if let Some(p) = player.as_mut() {
            while let Ok(done_id) = p.finished.try_recv() {
                if current_id.as_deref() == Some(done_id.as_str()) {
                    if let Some(next_id) = pick_next(&queue, &current_id, prefs.shuffle, prefs.repeat, 1) {
                        play_track(
                            next_id,
                            &mut tracks,
                            &local_ids,
                            &mut player,
                            &mut current_id,
                            &mut downloading_id,
                            &sync_tx,
                            &mut sync_msg,
                        );
                    } else if let Some(p2) = player.as_mut() {
                        p2.stop();
                    }
                    dirty = true;
                    break;
                }
            }
        }

        // 3. Scroll momentum physics
        let has_mini = view != View::NowPlaying
            && keyboard.is_none()
            && (current_id.is_some() || downloading_id.is_some());
        let max_sc = if face.native && view == View::Stations {
            (faceplate::tapes(&tracks).len() as f32 * 296. - if has_mini {1044.} else {1158.}).max(0.)
        } else if face.native && matches!(view,View::Playlist(_)){(filtered.len() as f32*136. - if has_mini{976.}else{1112.}).max(0.)}
        else {max_scroll_for(&view, filtered.len(), gen_picker, has_mini, keyboard.is_some())};
        if !dragging && velocity.abs() > 0.4 {
            let target = if view == View::Generate && gen_picker.is_some() {
                &mut picker_scroll
            } else {
                &mut scroll
            };
            *target = (*target + velocity).clamp(0.0, max_sc);
            velocity *= 0.88;
            if *target <= 0.0 || *target >= max_sc {
                velocity = 0.0;
            }
            dirty = true;
        } else if !dragging {
            velocity = 0.0;
        }

        // 4. Event wait (16ms when animating/scrolling, 80ms when playing, 250ms idle)
        let is_playing = player.as_ref().is_some_and(|p| p.is_playing());
        let wait = if !focused {
            Duration::from_millis(500)
        } else if dragging || velocity.abs() > 0.4 || (face.native && is_playing && view==View::NowPlaying) {
            Duration::from_millis(16)
        } else if is_playing && (view == View::NowPlaying || matches!(view, View::Playlist(_))) {
            Duration::from_millis(75)
        } else {
            Duration::from_millis(200)
        };

        // Process all pending events so touch moves stay silky smooth
        let mut first_ev = match events.recv_timeout(wait) {
            Ok(e) => Some(e),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(_) => return,
        };
        while let Some(e) = first_ev.take().or_else(|| events.try_recv().ok()) {
            if e.focus_gained() {
                focused = true;
                volume = read_volume();
                dirty = true;
                continue;
            }
            if e.kind == LIFECYCLE && e.value == FOCUS_LOST {
                focused = false;
                continue;
            }

            if e.kind == TOUCH_DOWN {
                touch_start = (e.x, e.y);
                tape_start=player.as_ref().map_or(0,|p|p.position_ms());
                last_y = e.y;
                last_move = Instant::now();
                drag_moved = false;
                velocity = 0.0;
                let volume_bar = if face.native {violet::Rect::new(24,1480,696,1576)} else {ui::NP_VOL_BAR};
                vol_dragging = view == View::NowPlaying && volume_bar.contains(e.x, e.y);
                if vol_dragging {
                    let frac = ((e.x - if face.native {24}else{ui::NP_VOL_BAR.x0}) as f32 / if face.native {672.}else{ui::NP_VOL_BAR.width() as f32}).clamp(0.0, 1.0);
                    let lvl = (frac * 15.0).round() as u32;
                    if let Some(v) = set_volume(&format!("volume {lvl}")) {
                        volume = v;
                        dirty = true;
                    }
                } else {
                    let scrollable = matches!(view, View::Stations | View::Playlist(_))
                        || (view == View::Generate && gen_picker.is_some());
                    let in_list = match view {
                        View::Stations => e.y >= ui::CONTENT_TOP && e.y < ui::list_bottom(has_mini, false),
                        View::Playlist(_) => e.y >= ui::PL_LIST_TOP && e.y < ui::list_bottom(has_mini, keyboard.is_some()),
                        View::Generate if gen_picker.is_some() => e.y >= ui::CONTENT_TOP && e.y < ui::list_bottom(has_mini, false),
                        _ => false,
                    };
                    dragging = scrollable && in_list;
                }
            } else if e.kind == TOUCH_MOVE {
                if vol_dragging {
                    let frac = ((e.x - if face.native {24}else{ui::NP_VOL_BAR.x0}) as f32 / if face.native {672.}else{ui::NP_VOL_BAR.width() as f32}).clamp(0.0, 1.0);
                    let lvl = (frac * 15.0).round() as u32;
                    if lvl != volume {
                        if let Some(v) = set_volume(&format!("volume {lvl}")) {
                            volume = v;
                            dirty = true;
                        }
                    }
                } else if dragging {
                    let dy = last_y - e.y;
                    let total_dist = (e.x - touch_start.0).abs() + (e.y - touch_start.1).abs();
                    if total_dist > 14 {
                        drag_moved = true;
                    }
                    if drag_moved && dy != 0 {
                        let target = if view == View::Generate && gen_picker.is_some() {
                            &mut picker_scroll
                        } else {
                            &mut scroll
                        };
                        *target = (*target + dy as f32).clamp(0.0, max_sc);
                        let dt = last_move.elapsed().as_secs_f32().max(0.008);
                        velocity = (dy as f32 / (dt * 60.0)).clamp(-85.0, 85.0);
                        last_y = e.y;
                        last_move = Instant::now();
                        dirty = true;
                    }
                }
            } else if e.kind == TOUCH_UP {
                if face.native && view==View::NowPlaying {
                    let dx=e.x-touch_start.0;let dy=e.y-touch_start.1;
                    if (1206..1302).contains(&touch_start.1) && dx.abs()>=4 {
                        let duration=current_id.as_ref().and_then(|id|tracks.iter().find(|t|&t.id==id)).map_or(0,|t|t.duration_ms);
                        let at=(tape_start as i64 - dx as i64*1000/16).clamp(0,duration as i64) as u64;
                        if let Some(p)=&player{p.seek(at)}dirty=true;continue
                    }
                    if touch_start.1<1060 && dy>80 && dy.abs()>dx.abs(){view=prev_view.clone();dirty=true;continue}
                    if (200..1020).contains(&touch_start.1) && dx.abs()>60 && dx.abs()>dy.abs(){
                        if let Some(id)=pick_next(&queue,&current_id,prefs.shuffle,prefs.repeat,if dx<0{1}else{-1}){
                            play_track(id,&mut tracks,&local_ids,&mut player,&mut current_id,&mut downloading_id,&sync_tx,&mut sync_msg)
                        }dirty=true;continue;
                    }
                }
                let was_tap = !drag_moved && !vol_dragging;
                dragging = false;
                vol_dragging = false;
                if !was_tap {
                    continue;
                }
                let (mut x, mut y) = touch_start;
                if face.native && view != View::Generate {
                    if (632..696).contains(&x) && (88..152).contains(&y) {face.native=false;dirty=true;continue}
                    match &view {
                        View::Stations => {
                            if (1414..1576).contains(&y){let _=violet::faceplate::ask_agent("Generate a mixtape");continue}
                            if has_mini && (1292..1404).contains(&y){
                                if x>=584{if let Some(p)=player.as_mut(){p.paused.fetch_xor(true,Relaxed);}}
                                else{prev_view=view.clone();view=View::NowPlaying}dirty=true;continue;
                            }
                            if y>=232 && y<1390 {
                                let row=((y-232)as f32+scroll)as usize/296;
                                if let Some((name,_))=faceplate::tapes(&tracks).get(row){
                                    view=View::Playlist(PlaylistKind::Tape((*name).to_owned()));query.clear();filtered=compute_filtered(&tracks,&view,&query);scroll=0.;dirty=true
                                }
                            }continue
                        }
                        View::Playlist(_) => {
                            if (88..152).contains(&y)&&x<100{view=View::Stations;scroll=0.;dirty=true;continue}
                            if (1448..1576).contains(&y){let _=violet::faceplate::ask_agent(&format!("Generate a track for {}",if let View::Playlist(kind)=&view{kind.title()}else{""}));continue}
                            if has_mini&&(1312..1440).contains(&y){if x>=584{if let Some(p)=player.as_mut(){p.paused.fetch_xor(true,Relaxed);}}else{prev_view=view.clone();view=View::NowPlaying}dirty=true;continue}
                            if y>=328&&y<if has_mini{1304}else{1440}{if let Some(&i)=filtered.get(((y-328)as f32+scroll)as usize/136){
                                queue=filtered.iter().map(|&j|tracks[j].id.clone()).collect();let id=tracks[i].id.clone();
                                play_track(id,&mut tracks,&local_ids,&mut player,&mut current_id,&mut downloading_id,&sync_tx,&mut sync_msg);
                                prev_view=view.clone();view=View::NowPlaying;dirty=true;
                            }}continue
                        }
                        View::NowPlaying => {
                            let key=if (88..152).contains(&y)&&x<100 {Some(ui::NP_COLLAPSE)}else if (1310..1472).contains(&y){
                                Some(if x<186{ui::NP_PREV}else if x>=534{ui::NP_NEXT}else{ui::NP_PLAY})
                            }else{None};
                            if let Some(r)=key{x=(r.x0+r.x1)/2;y=(r.y0+r.y1)/2}else{continue}
                        }
                        _=>{}
                    }
                }
                if !face.native && view == View::Stations && ui::HOME_BTN.contains(x,y){face.native=true;dirty=true;continue}

                // Keyboard intercepts taps first
                if let Some(kb) = keyboard.as_mut() {
                    if ui::SEARCH_DONE.contains(x, y) || kb.key_at(x, y) == Some(Key::Go) {
                        keyboard = None;
                        dirty = true;
                        continue;
                    } else if let Some(key) = kb.key_at(x, y) {
                        kb.press(key, &mut query, 60);
                        filtered = compute_filtered(&tracks, &view, &query);
                        scroll = 0.0;
                        dirty = true;
                        continue;
                    }
                }

                // Bottom navigation bar (when not in Now Playing and no keyboard)
                if view != View::NowPlaying && keyboard.is_none() {
                    if let Some(tab) = ui::NAV_TABS.iter().position(|r| r.contains(x, y)) {
                        match tab {
                            0 => {
                                view = View::Stations;
                                search_active = false;
                                query.clear();
                                scroll = 0.0;
                            }
                            1 => {
                                view = View::Generate;
                                gen_picker = None;
                            }
                            2 => {
                                prev_view = view.clone();
                                view = View::NowPlaying;
                            }
                            _ => {}
                        }
                        dirty = true;
                        continue;
                    }
                }

                // Persistent Mini-Player bar
                if has_mini && ui::MINI_BAR.contains(x, y) {
                    if ui::MINI_HEART.contains(x, y) {
                        if let Some(cid) = current_id.clone() {
                            if let Some(tr) = tracks.iter_mut().find(|t| t.id == cid) {
                                tr.favorite = !tr.favorite;
                                library::save_index(&tracks);
                                filtered = compute_filtered(&tracks, &view, &query);
                            }
                            let _ = sync_tx.send(SyncCmd::ToggleFavorite(cid));
                        }
                    } else if ui::MINI_PLAY.contains(x, y) {
                        if let Some(p) = player.as_mut() {
                            if p.playing_id.is_some() {
                                p.paused.store(!p.paused.load(Relaxed), Relaxed);
                            } else if let Some(cid) = current_id.clone() {
                                play_track(cid, &mut tracks, &local_ids, &mut player, &mut current_id, &mut downloading_id, &sync_tx, &mut sync_msg);
                            }
                        }
                    } else if ui::MINI_NEXT.contains(x, y) {
                        if let Some(nid) = pick_next(&queue, &current_id, prefs.shuffle, prefs.repeat, 1) {
                            play_track(nid, &mut tracks, &local_ids, &mut player, &mut current_id, &mut downloading_id, &sync_tx, &mut sync_msg);
                        }
                    } else {
                        prev_view = view.clone();
                        view = View::NowPlaying;
                    }
                    dirty = true;
                    continue;
                }

                // Theme toggle (top right across all views)
                if ui::THEME_BTN.contains(x, y) {
                    prefs.dark = !prefs.dark;
                    library::save_prefs(&prefs);
                    dirty = true;
                    continue;
                }

                // Per-view taps
                match view.clone() {
                    View::Stations => {
                        let sc = scroll.round() as i32;
                        if ui::HOME_BTN.contains(x, y) {
                            violet::home();
                        } else if ui::SEARCH_BTN.contains(x, y) {
                            view = View::Playlist(PlaylistKind::AllSongs);
                            search_active = true;
                            query.clear();
                            keyboard = Some(Keyboard::address());
                            filtered = compute_filtered(&tracks, &view, &query);
                            scroll = 0.0;
                        } else if ui::fav_hero_play_rect(sc).contains(x, y) {
                            let favs: Vec<String> = tracks.iter().filter(|t| t.favorite).map(|t| t.id.clone()).collect();
                            if let Some(first) = favs.first().cloned() {
                                queue = favs;
                                play_track(first, &mut tracks, &local_ids, &mut player, &mut current_id, &mut downloading_id, &sync_tx, &mut sync_msg);
                            }
                        } else if ui::fav_hero_sync_rect(sc).contains(x, y) {
                            let favs: Vec<String> = tracks.iter().filter(|t| t.favorite).map(|t| t.id.clone()).collect();
                            let _ = sync_tx.send(SyncCmd::SyncFavorites(favs));
                        } else if ui::fav_hero_rect(sc).contains(x, y) {
                            view = View::Playlist(PlaylistKind::Favorites);
                            search_active = false;
                            query.clear();
                            filtered = compute_filtered(&tracks, &view, &query);
                            scroll = 0.0;
                        } else if ui::all_songs_rect(sc).contains(x, y) {
                            view = View::Playlist(PlaylistKind::AllSongs);
                            search_active = false;
                            query.clear();
                            filtered = compute_filtered(&tracks, &view, &query);
                            scroll = 0.0;
                        } else {
                            for i in 0..STATIONS.len() {
                                if ui::station_card_rect(i, sc).contains(x, y) {
                                    view = View::Playlist(PlaylistKind::Station(i));
                                    search_active = false;
                                    query.clear();
                                    filtered = compute_filtered(&tracks, &view, &query);
                                    scroll = 0.0;
                                    break;
                                }
                            }
                        }
                    }
                    View::Playlist(kind) => {
                        let sc = scroll.round() as i32;
                        if ui::HOME_BTN.contains(x, y) {
                            view = View::Stations;
                            search_active = false;
                            query.clear();
                            keyboard = None;
                            scroll = 0.0;
                        } else if ui::SEARCH_BTN.contains(x, y) {
                            search_active = !search_active;
                            if search_active {
                                keyboard = Some(Keyboard::address());
                            } else {
                                keyboard = None;
                                query.clear();
                                filtered = compute_filtered(&tracks, &view, &query);
                            }
                        } else if search_active && ui::SEARCH_BAR.contains(x, y) {
                            keyboard = Some(Keyboard::address());
                        } else if !search_active && ui::PL_PLAY_BTN.contains(x, y) {
                            let ids: Vec<String> = filtered.iter().map(|&i| tracks[i].id.clone()).collect();
                            if let Some(first) = ids.first().cloned() {
                                queue = ids;
                                play_track(first, &mut tracks, &local_ids, &mut player, &mut current_id, &mut downloading_id, &sync_tx, &mut sync_msg);
                            }
                        } else if !search_active && ui::PL_SHUFFLE_BTN.contains(x, y) {
                            prefs.shuffle = !prefs.shuffle;
                            library::save_prefs(&prefs);
                            if prefs.shuffle && !filtered.is_empty() {
                                let ids: Vec<String> = filtered.iter().map(|&i| tracks[i].id.clone()).collect();
                                queue = ids;
                                if let Some(nid) = pick_next(&queue, &current_id, true, prefs.repeat, 1) {
                                    play_track(nid, &mut tracks, &local_ids, &mut player, &mut current_id, &mut downloading_id, &sync_tx, &mut sync_msg);
                                }
                            }
                        } else if !search_active && ui::PL_ACTION_BTN.contains(x, y) {
                            match kind {
                                PlaylistKind::Favorites => {
                                    let favs: Vec<String> = tracks.iter().filter(|t| t.favorite).map(|t| t.id.clone()).collect();
                                    let _ = sync_tx.send(SyncCmd::SyncFavorites(favs));
                                }
                                PlaylistKind::Station(si) => {
                                    gen_station = si;
                                    gen_picker = None;
                                    view = View::Generate;
                                }
                                PlaylistKind::Tape(_) | PlaylistKind::AllSongs => {
                                    sync_msg = "Refreshing library…".into();
                                    let _ = sync_tx.send(SyncCmd::RefreshLibrary);
                                }
                            }
                        } else if y >= ui::PL_LIST_TOP && y < ui::list_bottom(has_mini, keyboard.is_some()) {
                            let idx = ((y - ui::PL_LIST_TOP + sc) / ui::PL_ROW_H) as usize;
                            if idx < filtered.len() {
                                let r = ui::playlist_row_rect(idx, sc);
                                let ti = filtered[idx];
                                let tid = tracks[ti].id.clone();
                                if ui::playlist_heart_rect(r).contains(x, y) {
                                    tracks[ti].favorite = !tracks[ti].favorite;
                                    library::save_index(&tracks);
                                    filtered = compute_filtered(&tracks, &view, &query);
                                    let _ = sync_tx.send(SyncCmd::ToggleFavorite(tid));
                                } else {
                                    queue = filtered.iter().map(|&i| tracks[i].id.clone()).collect();
                                    play_track(tid, &mut tracks, &local_ids, &mut player, &mut current_id, &mut downloading_id, &sync_tx, &mut sync_msg);
                                }
                            }
                        }
                    }
                    View::Generate => {
                        if let Some(picker) = gen_picker {
                            if ui::HOME_BTN.contains(x, y) {
                                gen_picker = None;
                            } else if y >= ui::CONTENT_TOP && y < ui::list_bottom(has_mini, false) {
                                let idx = ((y - ui::CONTENT_TOP - 16 + picker_scroll.round() as i32) / 98) as usize;
                                if picker == Picker::Station && idx < STATIONS.len() {
                                    gen_station = idx;
                                    gen_picker = None;
                                } else if picker == Picker::Length && idx < ui::LENGTHS.len() {
                                    gen_length = idx;
                                    gen_picker = None;
                                }
                            }
                        } else if ui::HOME_BTN.contains(x, y) {
                            violet::home();
                        } else if let Some(m) = ui::GEN_MODES.iter().position(|r| r.contains(x, y)) {
                            gen_mode = m;
                        } else if gen_mode != 2 && ui::GEN_STATION.contains(x, y) {
                            gen_picker = Some(Picker::Station);
                            picker_scroll = (gen_station as f32 * 98.0 - 200.0).max(0.0);
                        } else if gen_mode != 2 && ui::GEN_LENGTH.contains(x, y) {
                            gen_picker = Some(Picker::Length);
                            picker_scroll = 0.0;
                        } else if gen_mode == 1 && ui::GEN_COUNT.iter().any(|r| r.contains(x, y)) {
                            if let Some(ci) = ui::GEN_COUNT.iter().position(|r| r.contains(x, y)) {
                                gen_count = (gen_count as i32 + [-10, -1, 1, 10][ci]).clamp(1, 100) as u32;
                            }
                        } else if ui::GEN_SUBMIT.contains(x, y) {
                            let count = if gen_mode == 1 { gen_count } else { 1 };
                            let _ = sync_tx.send(SyncCmd::Generate {
                                station: STATIONS[gen_station].into(),
                                length: ui::LENGTHS[gen_length],
                                count,
                                overnight: gen_mode == 2,
                            });
                        } else if gen_mode != 0 && ui::GEN_STOP.contains(x, y) {
                            let action = if gen_mode == 1 { "stop" } else { "disarm" };
                            let _ = sync_tx.send(SyncCmd::Control(action.into()));
                        }
                    }
                    View::NowPlaying => {
                        if ui::NP_COLLAPSE.contains(x, y) {
                            view = prev_view.clone();
                        } else if ui::NP_HEART.contains(x, y) {
                            if let Some(cid) = current_id.clone() {
                                if let Some(tr) = tracks.iter_mut().find(|t| t.id == cid) {
                                    tr.favorite = !tr.favorite;
                                    library::save_index(&tracks);
                                    filtered = compute_filtered(&tracks, &view, &query);
                                }
                                let _ = sync_tx.send(SyncCmd::ToggleFavorite(cid));
                            }
                        } else if ui::NP_PLAY.contains(x, y) {
                            if let Some(p) = player.as_mut() {
                                if p.playing_id.is_some() {
                                    p.paused.store(!p.paused.load(Relaxed), Relaxed);
                                } else if let Some(cid) = current_id.clone() {
                                    play_track(cid, &mut tracks, &local_ids, &mut player, &mut current_id, &mut downloading_id, &sync_tx, &mut sync_msg);
                                }
                            }
                        } else if ui::NP_PREV.contains(x, y) {
                            let pos = player.as_ref().map(|p| p.position_ms()).unwrap_or(0);
                            if pos > 3000 {
                                if let Some(cid) = current_id.clone() {
                                    play_track(cid, &mut tracks, &local_ids, &mut player, &mut current_id, &mut downloading_id, &sync_tx, &mut sync_msg);
                                }
                            } else if let Some(pid) = pick_next(&queue, &current_id, prefs.shuffle, prefs.repeat, -1) {
                                play_track(pid, &mut tracks, &local_ids, &mut player, &mut current_id, &mut downloading_id, &sync_tx, &mut sync_msg);
                            }
                        } else if ui::NP_NEXT.contains(x, y) {
                            if let Some(nid) = pick_next(&queue, &current_id, prefs.shuffle, prefs.repeat, 1) {
                                play_track(nid, &mut tracks, &local_ids, &mut player, &mut current_id, &mut downloading_id, &sync_tx, &mut sync_msg);
                            }
                        } else if ui::NP_SHUFFLE.contains(x, y) {
                            prefs.shuffle = !prefs.shuffle;
                            library::save_prefs(&prefs);
                        } else if ui::NP_REPEAT.contains(x, y) {
                            prefs.repeat = (prefs.repeat + 1) % 3;
                            library::save_prefs(&prefs);
                        } else if ui::NP_VOL_MINUS.contains(x, y) {
                            if let Some(v) = set_volume("volume down") {
                                volume = v;
                            }
                        } else if ui::NP_VOL_PLUS.contains(x, y) {
                            if let Some(v) = set_volume("volume up") {
                                volume = v;
                            }
                        }
                    }
                }
                dirty = true;
            }
        }

        if !focused {
            continue;
        }

        let is_playing = player.as_ref().is_some_and(|p| p.is_playing());
        let player_interval=if face.native && view==View::NowPlaying{16}else{80};
        let animate_only=!dirty && face.native && view==View::NowPlaying && is_playing;
        if is_playing && last_draw.elapsed() >= Duration::from_millis(player_interval) {
            vinyl_angle = (vinyl_angle + 0.08) % std::f32::consts::TAU;
            eq_phase = eq_phase.wrapping_add(1);
            if view == View::NowPlaying || matches!(view, View::Playlist(_)) || current_id.is_some() {
                dirty = true;
            }
        }

        if dirty && (dragging || velocity.abs() > 0.4 || last_draw.elapsed() >= Duration::from_millis(if face.native{16}else{33})) {
            let cur_track = current_id
                .as_ref()
                .and_then(|cid| tracks.iter().find(|t| &t.id == cid));
            let pos_ms = player.as_ref().map(|p| p.position_ms()).unwrap_or(0);
            let bands = player.as_ref().map(|p| p.bands()).unwrap_or([0.0; player::BANDS]);
            let state = UiState {
                view: &view,
                theme: style::Theme::get(prefs.dark),
                tracks: &tracks,
                local_ids: &local_ids,
                filtered: &filtered,
                scroll,
                max_scroll: max_sc,
                link: &link,
                sync_msg: &sync_msg,
                mac_status: &mac_status,
                current_track: cur_track,
                downloading_id: downloading_id.as_deref(),
                is_playing,
                pos_ms,
                bands,
                level: player.as_ref().map_or(0., player::Player::level),
                vinyl_angle,
                eq_phase,
                shuffle: prefs.shuffle,
                repeat: prefs.repeat,
                volume,
                search_active,
                query: &query,
                keyboard: keyboard.as_ref(),
                gen_mode,
                gen_station,
                gen_length,
                gen_count,
                gen_picker,
                picker_scroll,
            };
            if animate_only{face.playback_frame(&mut frame,&state,&mut screen)}else{
                if face.native && view != View::Generate {face.draw(&mut frame, &state)}else{ui::draw(&mut frame, &fonts, &state);}
                screen.show_all(&frame);
            }
            dirty = false;
            last_draw = Instant::now();
        }
    }
}
