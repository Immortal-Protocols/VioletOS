//! Exercise the shipped motion and rasterizer with a deterministic clock.
#![allow(dead_code)]
#[path = "../../protocol.rs"]
mod protocol;
#[path = "../app_motion.rs"]
mod app_motion;
#[path = "../volume_hud.rs"]
mod volume_hud;
use volume_hud::{Action, Frame, Hud};
const MS: u64 = 1_000_000;

fn ready() -> Hud {
    let mut h = Hud::default();
    assert_eq!(h.observe(8, [0;8], None, 1), None);
    assert!(!h.advance(1).visible());
    h
}
fn row(f: Frame, y: u32) -> [u32;720] {
    let mut dst = [0xffe0dfd7;720];
    f.paint(&mut dst, 0, y);
    dst
}
fn tap(h: &mut Hud) {
    assert_eq!(h.key(1,2,10*MS), Some(Action::Step(1)));
    assert_eq!(h.observe(9,[0;8],Some(Action::Step(1)),10*MS), Some("tick"));
}

#[test]
fn a_cold_reveal_pulls_ink_from_the_rim_then_detaches_one_drop_at_a_time() {
    let mut h = ready();
    let start = 5000 * MS;
    h.observe(15, [0; 8], Some(Action::Set(15)), start);
    let mut connected = false;
    let mut counts = Vec::new();
    for t in (0..=650).step_by(5) {
        let f = h.advance(start + t * MS);
        if t == 0 { assert!(shapes(f, 90).is_empty()); }
        if t <= 100 {
            connected |= (389..464).any(|y| row(f, y)[712..].iter().all(|&c| c & 255 < 120));
        }
        // Only count the detached heads, away from the rightmost pixels.
        let n = shapes(f, 90).len();
        if counts.last() != Some(&n) { counts.push(n); }
    }
    assert!(connected, "missing liquid bridge during emergence");
    assert_eq!(counts, (0..=15).collect::<Vec<_>>());
    assert!(row(h.frame, 454)[710..].iter().all(|&c| c == 0xffe0dfd7));
    assert!(!h.advance(start + 2000 * MS).visible());
}
#[test]
fn virtual_hold_repeat_reversal_stale_release_and_watchdog() {
    let mut h=ready();
    assert_eq!(h.key(1,1,MS), Some(Action::Step(1)));
    assert_eq!(h.repeating(300*MS), None);
    assert_eq!(h.repeating(301*MS), Some(Action::Step(1)));
    assert_eq!(h.repeating(372*MS), None);
    assert_eq!(h.repeating(373*MS), Some(Action::Step(1)));
    assert_eq!(h.key(-1,1,400*MS),Some(Action::Step(-1)));
    h.key(1,0,410*MS);
    assert_eq!(h.repeating(700*MS), Some(Action::Step(-1)));
    assert_eq!(h.repeating(10400*MS), None);
    assert_eq!(h.repeating(10600*MS), None);
}
#[test]
fn real_key_changes_once_at_limit_and_release_keeps_the_meter_alive() {
    let mut h=ready();
    let mut tail=[1,0,0,0,1,1,0,0];
    assert_eq!(h.observe(15,tail,None,10*MS),Some("commit"));
    let f=h.advance(100*MS);
    assert!(moving_center(f) < 264., "the physical rocker should follow the level up");
    assert_ne!(row(f,394)[716],0xff000000);
    tail[0]+=1;
    assert_eq!(h.observe(15,tail,None,320*MS),None);
    assert!(h.advance(2500*MS).visible());
    tail[4]=0;
    h.observe(15,tail,None,2550*MS);
    assert!(h.advance(3500*MS).visible());
    assert!(!h.advance(4500*MS).visible());
}
#[test]
fn slider_owns_its_drag_and_clamps_both_ends() {
    let mut h=ready();
    assert_eq!(h.touch(715,282,true,false,1),(false,None));
    tap(&mut h);
    h.advance(200*MS);
    assert_eq!(h.touch(150,359,true,true,201*MS),(false,None));
    assert_eq!(h.touch(701,820,true,true,202*MS),(false,None));
    assert_eq!(h.touch(702,339,true,false,205*MS),(true,Some(Action::Set(7))));
    assert_eq!(h.touch(300,90,true,false,210*MS),(true,Some(Action::Set(15))));
    assert_eq!(h.touch(401,1500,true,false,235*MS),(true,Some(Action::Set(0))));
    assert_eq!(h.touch(0,0,false,false,265*MS),(true,None));
    assert!(!h.captured());
}
#[test]
fn agent_touches_never_start_a_volume_gesture() {
    for emulated in [false, true] {
        let mut h = ready();
        h.side_agent(true);
        tap(&mut h);
        let f = h.advance(700 * MS);
        assert!(f.visible());
        // The Agent comes out at y=595. Include its upper shoulder, hit
        // slop and the former shadow below it, with the meter still open.
        for y in 430..900 {
            assert_eq!(row(f, y), [0xffe0dfd7; 720]);
            for x in [645, 698, 714, 719] {
                assert_eq!(h.touch(x, y as i32, true, emulated, 701 * MS), (false, None));
            }
        }
        assert!(!h.captured());
        assert_eq!(h.level(), Some(9));
    }
}

#[test]
fn reduced_motion_and_partial_redraws() {
    let mut h=ready();
    h.reduce=true;
    tap(&mut h);
    let f=h.advance(18*MS);
    assert!(row(f,282)[719] & 255 > 180, "no black edge deformation");
    for y in [219,224,289,439,451,474] {
        let r=row(f,y);
        for x in 668..720 {
            let mut px=[0xffe0dfd7];
            f.paint(&mut px,x,y);
            assert_eq!(px[0],r[x as usize]);
        }
    }
    assert!(!h.advance(1461*MS).visible());
}

#[test]
fn each_level_has_one_separate_drop_per_step_and_guides_for_unused_steps() {
    let mut h = ready();
    h.reduce = true;
    for level in 0..=15 {
        let t = (10 + level as u64 * 16) * MS;
        h.observe(level, [0; 8], Some(Action::Set(level)), t);
        let f = h.advance(t);
        let drops = shapes(f, 90);
        let all = shapes(f, 190);
        assert_eq!(drops.len(), level as usize);
        assert_eq!(all.len(), 15);
        assert!(all.windows(2).all(|pair| pair[0].1 + 2 < pair[1].0));
        for i in 0..15 {
            let y = (454. - i as f32 * 232. / 14.) as u32;
            let mut dark = [0xff121212];
            f.paint(&mut dark, 703, y);
            assert_eq!(row(f, y)[703] == 0xff000000, i < level);
            assert_eq!(dark[0] == 0xff000000, i < level);
        }
    }
}

#[test]
fn a_step_down_retracts_only_the_last_drop_and_clipped_frames_match() {
    let mut h = ready();
    tap(&mut h);
    h.advance(700 * MS);
    h.observe(8, [0; 8], Some(Action::Set(8)), 710 * MS);
    let mut connected = false;
    for t in (710..=910).step_by(10) {
        let f = h.advance(t * MS);
        assert_eq!(row(f, 338)[703], 0xff000000);
        for y in 314..329 {
            let whole = row(f, y);
            connected |= whole[712..].iter().all(|&c| c & 255 < 120);
            let mut clip = [0xffe0dfd7; 13];
            f.paint(&mut clip, 707, y);
            assert_eq!(clip, whole[707..]);
        }
    }
    assert!(connected);
    assert_eq!(shapes(h.frame, 90).len(), 8);
}

#[test]
fn same_spot_tapped_twice_means_two_steps() {
    let mut h = ready();
    for (time,level) in [(10,9),(205,10)] {
        let t=time*MS;
        let (hit,cmd) = h.touch(707,282,true,true,t);
        assert!(hit);
        assert_eq!(cmd,Some(Action::Step(1)));
        h.observe(level,[0;8],cmd,t);
        h.advance(t+65*MS);
        h.touch(0,0,false,true,t+80*MS);
    }
    assert_eq!(h.level(),Some(10));
}

#[test]
fn both_ends_remain_long_and_thin_until_the_button_is_released() {
    for (dir, from, limit) in [(1, 14, 15), (-1, 1, 0)] {
        let mut h = Hud::default();
        h.observe(from, [0; 8], None, 1);
        h.advance(1);
        let cmd = h.key(dir, 1, 10 * MS);
        assert_eq!(h.observe(limit, [0; 8], cmd, 10 * MS), Some("commit"));
        let mut length = Vec::new();
        for t in (20..=2150).step_by(10) {
            if t == 1500 { h.key(dir, 0, t * MS); }
            assert_eq!(h.repeating(t * MS), None);
            let f = h.advance(t * MS);
            if t < 520 { continue; }
            let (height, width) = dimensions(f);
            match t {
                800..=1490 => {
                    assert!(height.abs_diff(if dir > 0 { 280 } else { 273 }) <= 2, "t={t} h={height}");
                    assert!(width.abs_diff(if dir > 0 { 10 } else { 3 }) <= 1, "t={t} w={width}");
                }
                1550 => assert!((259..280).contains(&height), "h={height}"),
                2050.. => {
                    assert!(height.abs_diff(if dir > 0 { 245 } else { 235 }) <= 1, "h={height}");
                    assert!(width.abs_diff(if dir > 0 { 13 } else { 3 }) <= 1);
                }
                _ => {}
            }
            length.push(height);
            // The stretched droplets must stay inside the damage rectangle.
            assert_eq!(row(f, volume_hud::METER[3]), [0xffe0dfd7; 720]);
        }
        assert!(length.windows(2).all(|a| a[0].abs_diff(a[1]) <= 4));
        assert!(length.iter().rev().take(50).any(|&h| h < *length.last().unwrap()), "missing rebound");
        assert_eq!(h.level(), Some(limit));
    }
}

// Connected rows of ink, excluding the separate right-hand rocker.
fn shapes(f: Frame, threshold: u32) -> Vec<(usize, usize, usize)> {
    let mut runs: Vec<(usize, usize, usize)> = Vec::new();
    for y in 72..560 {
        let mut strip = [0xffe0dfd7; 26];
        f.paint(&mut strip, 684, y);
        let width = strip.iter().filter(|&&c| c & 255 < threshold).count();
        if width == 0 { continue; }
        if let Some(last) = runs.last_mut() {
            if last.1 == y as usize {
                last.1 += 1;
                last.2 = last.2.max(width);
                continue;
            }
        }
        runs.push((y as usize, y as usize + 1, width));
    }
    runs
}

fn dimensions(f: Frame) -> (usize, usize) {
    let all = shapes(f, 190);
    assert_eq!(all.len(), 15);
    (all[14].1 - all[0].0, all[7].2)
}

#[test]
fn a_stationary_press_on_the_droplets_ramps_and_ticks_once_per_level() {
    let mut h = Hud::default();
    h.observe(0, [0; 8], None, 1);
    h.advance(1);
    for (start, y, dir, target) in [(10, 282, 1, 15), (2100, 394, -1, 0)] {
        let (hit, mut cmd) = h.touch(705, y, true, true, start * MS);
        assert!(hit);
        let mut ticks = Vec::new();
        for dt in 0..1750 {
            let now = (start + dt) * MS;
            if let Some(action) = cmd.take().or_else(|| h.repeating(now)) {
                assert_eq!(action, Action::Step(dir));
                let level = (h.level().unwrap() as i32 + dir as i32) as u32;
                let expected = if level == target { "commit" } else { "tick" };
                assert_eq!(h.observe(level, [0; 8], Some(action), now), Some(expected));
                ticks.push(dt);
            }
            if dt % 16 == 0 { h.advance(now); }
        }
        assert_eq!(ticks.len(), 15);
        assert_eq!(&ticks[..6], &[0, 300, 372, 436, 494, 548]);
        assert_eq!(ticks[14], 1016);
        assert_eq!(h.level(), Some(target));
        h.touch(705, y, false, true, (start + 1750) * MS);
        assert_eq!(h.repeating((start + 1850) * MS), None);
    }
}

#[test]
fn consecutive_physical_steps_and_steady_limit_do_not_drop_or_duplicate_cues() {
    let mut h = ready();
    let mut tail = [0, 0, 0, 0, 1, 1, 0, 0];
    for n in 1..=12 {
        tail[0] = n;
        let level = (8 + n as u32).min(15);
        let t = (10 + n as u64 * 52) * MS;
        let expected = match n { 1..=6 => Some("tick"), 7 => Some("commit"), _ => None };
        assert_eq!(h.observe(level, tail, None, t), expected);
        assert_eq!(h.observe(level, tail, None, t + MS), None);
        h.advance(t);
    }
    tail[4] = 0;
    assert_eq!(h.observe(15, tail, None, 660 * MS), None);
    let f = h.advance(1100 * MS);
    assert_eq!(shapes(f, 90).len(), 15);
    assert!((244..=246).contains(&dimensions(f).0));
}

#[test]
fn release_mid_ramp_stops_the_level_and_regrab_keeps_the_tip_continuous() {
    let mut h = ready();
    h.key(1, 1, MS);
    h.observe(9, [0; 8], Some(Action::Step(1)), MS);
    h.key(1, 0, 155 * MS);
    assert_eq!(h.repeating(500 * MS), None);
    assert_eq!(h.level(), Some(9));
    h.key(1, 1, 600 * MS);
    h.observe(15, [0; 8], Some(Action::Step(1)), 610 * MS);
    for i in (620..=1500).step_by(10) { h.advance(i * MS); }
    h.key(1, 0, 1501 * MS);
    let before = dimensions(h.advance(1550 * MS)).0;
    h.key(1, 1, 1551 * MS);
    let after = dimensions(h.advance(1552 * MS)).0;
    assert!(after.abs_diff(before) <= 2);
}

#[test]
fn the_right_bezel_occludes_the_entering_meter_on_both_buttons() {
    for (dir, y, new_level) in [(1, 282, 9), (-1, 394, 7)] {
        let mut h = ready();
        h.at_keys = true;
        let press = h.key(dir, 1, 10 * MS);
        h.observe(new_level, [0; 8], press, 10 * MS);
        for t in (16..180).step_by(4) {
            let strip = row(h.advance(t * MS), y);
            assert!(strip[..668].iter().all(|&px| px == 0xffe0dfd7));
            assert_eq!(strip[719], 0xff000000, "direction {dir} at {t} ms");
        }
        assert_eq!(row(h.frame, 790)[719], 0xffe0dfd7);
    }
}

#[test]
fn idle_glass_and_the_opposite_edge_pass_through_to_the_app() {
    let mut h = ready();
    for x in [0, 3, 14, 640, 699] {
        assert_eq!(h.touch(x, 282, true, true, 10 * MS), (false, None));
    }
    assert_eq!(h.touch(719, 394, true, true, 20 * MS), (true, Some(Action::Step(-1))));
    assert_eq!(h.touch(696, 246, true, true, 50 * MS), (true, Some(Action::Set(13))));
    assert_eq!(h.touch(696, 231, true, true, 60 * MS), (true, Some(Action::Set(14))));
    assert_eq!(h.touch(696, 215, true, true, 70 * MS), (true, Some(Action::Set(15))));
    assert_eq!(h.touch(696, 461, true, true, 80 * MS), (true, Some(Action::Set(0))));
    assert_eq!(h.repeating(460 * MS), None);
    h.touch(0, 0, false, true, 500 * MS);
    assert!(!h.captured());
}

#[test]
fn picking_up_the_last_droplet_does_not_mute_first_and_a_stationary_grab_repeats() {
    for drag in [true, false] {
        let mut h = ready();
        h.observe(1, [0; 8], None, 5 * MS);
        h.advance(300 * MS);
        assert_eq!(h.touch(705, 427, true, true, 310 * MS), (true, None));
        assert_eq!(h.repeating(439 * MS), None);
        if drag {
            assert_eq!(h.touch(705, 407, true, true, 450 * MS), (true, Some(Action::Set(3))));
            assert_eq!(h.repeating(610 * MS), None);
        } else {
            assert_eq!(h.repeating(480 * MS), Some(Action::Step(-1)));
            assert_eq!(h.repeating(610 * MS), Some(Action::Step(-1)));
        }
        assert_eq!(h.touch(705, 427, false, true, 660 * MS), (true, None));
    }
}

// Follow the connected patch at the rim, excluding any emerging beads.
fn rim_center(f: Frame, key: u32) -> f32 {
    let dark = |y| row(f, y)[716] & 255 < 90;
    assert!(dark(key));
    let (mut top, mut bottom) = (key, key);
    while dark(top - 1) { top -= 1; }
    while dark(bottom + 1) { bottom += 1; }
    (top + bottom + 1) as f32 * 0.5
}

#[test]
fn rocker_follows_confirmed_repeats_and_the_endpoint_pull_in_both_directions() {
    for (dir, key, start) in [(1, 282, 0), (-1, 394, 15)] {
        let mut h = Hud::default();
        h.at_keys = true;
        h.observe(start, [0; 8], None, 1);
        h.advance(1);
        let mut level = start as i32;
        for t in (10..=1650).step_by(5) {
            let now = t * MS;
            let action = if t == 10 { h.key(dir, 1, now) } else { h.repeating(now) };
            if let Some(command) = action {
                level += dir as i32;
                h.observe(level as u32, [0; 8], Some(command), now);
            }
            let f = h.advance(now);
            if matches!(t, 265 | 795 | 1600) {
                let advance = (key as f32 - rim_center(f, key)) * dir as f32;
                let expected = match t { 265 => 13.0..=15.0, 795 => 22.0..=29.0, _ => 38.0..=40.0 };
                assert!(expected.contains(&advance), "dir={dir} t={t} shift={advance}");
            }
            assert_eq!(row(f, 680), [0xffe0dfd7; 720]);
        }
        h.key(dir, 0, 1660 * MS);
        let released = h.advance(1700 * MS);
        let shift = (key as f32 - rim_center(released, key)) * dir as f32;
        assert!((16.0..36.0).contains(&shift), "release shift={shift}");
        let rest = h.advance(2100 * MS);
        assert!(rest.visible());
        assert!((72..560).all(|y| row(rest, y)[719] == 0xffe0dfd7));
    }
}

#[test]
fn short_physical_press_leans_the_rim_without_moving_the_power_key() {
    for (dir, key, level) in [(1, 282, 9), (2, 394, 7)] {
        let mut h = ready();
        h.at_keys = true;
        h.observe(level, [1, 0, 0, 0, dir, dir, 0, 0], None, 10 * MS);
        let f = h.advance(100 * MS);
        let delta = (rim_center(f, key) - key as f32).abs();
        assert!((9.0..15.0).contains(&delta));
        assert_eq!(row(f, 790), [0xffe0dfd7; 720]);
        h.reduce = true;
        let reduced = h.advance(110 * MS);
        assert!((72..900).all(|y| row(reduced, y)[719] == 0xffe0dfd7));
    }
}

fn moving_center(f: Frame) -> f32 {
    // The thin outer contour stays connected even as drops detach.
    let mut widest = (0, 0);
    let mut start = 0;
    for y in 48..560 {
        let black = row(f, y)[716] & 255 < 90;
        if black && start == 0 { start = y; }
        if !black && start != 0 {
            if y - start > widest.1 - widest.0 { widest = (start, y); }
            start = 0;
        }
        if y < volume_hud::METER[1] || y >= volume_hud::METER[3] {
            assert_eq!(row(f, y), [0xffe0dfd7; 720], "outside damage at y={y}");
        }
    }
    assert!(widest.1 - widest.0 > 50, "missing rim");
    (widest.0 + widest.1) as f32 * 0.5
}

#[test]
fn follow_volume_travels_the_entire_meter_and_reverses_without_a_jump() {
    let mut ends = Vec::new();
    for dir in [1i8, -1] {
        let mut h = Hud::default();
        let mut level = if dir > 0 { 0 } else { 15 };
        h.observe(level, [0;8], None, 1);
        h.advance(1);
        let mut samples = Vec::new();
        for t in (10..=1650).step_by(10) {
            let now = t * MS;
            let command = if t == 10 { h.key(dir, 1, now) } else { h.repeating(now) };
            if let Some(cmd) = command {
                level = (level as i32 + dir as i32) as u32;
                h.observe(level, [0;8], Some(cmd), now);
            }
            let f = h.advance(now);
            if t >= 200 { samples.push(moving_center(f)); }
        }
        // The first sample already includes one step. Cover the remaining
        // fourteen and stretch past the final guide before reversing.
        let travel = (samples[0] - samples.last().unwrap()) * dir as f32;
        assert!(travel > 246. * 14. / 15., "travel {travel}");
        assert!(samples.windows(2).all(|w| (w[1] - w[0]).abs() < 10.));
        let end = *samples.last().unwrap();
        ends.push(end);
        assert!((end - (338. - 136. * dir as f32)).abs() < 2., "endpoint {end}");
        let reverse = h.key(-dir, 1, 1651 * MS);
        h.observe((level as i32 - dir as i32) as u32, [0;8], reverse, 1651 * MS);
        assert!((moving_center(h.advance(1652 * MS)) - end).abs() < 2.);
        h.key(-dir, 0, 1760 * MS);
        let f = h.advance(2200 * MS);
        assert!(f.visible());
        assert!((72..560).all(|y| row(f, y)[719] == 0xffe0dfd7));
    }
    assert!(ends[1] - ends[0] > 246., "rim should travel the entire meter");
}

#[test]
fn each_following_tap_starts_near_the_last_level_and_reduce_motion_wins() {
    let mut h = ready();
    let mut prior = 338.;
    for step in 1..=5 {
        let now = (3000 + step * 190) * MS;
        let cmd = h.key(1, 2, now);
        h.observe(8 + step as u32, [0;8], cmd, now);
        h.advance(now);
        let center = moving_center(h.advance(now + 90 * MS));
        assert!(center < prior - 9. && center > prior - 40., "tap {step}: {prior} to {center}");
        prior = center;
    }
    h.reduce = true;
    let f = h.advance(4060 * MS);
    assert_eq!(shapes(f, 90).len(), 13);
    assert!((72..560).all(|y| row(f, y)[719] == 0xffe0dfd7));
}

#[test]
fn volume_stays_above_replaced_app_rows_and_restores_latest_pixels() {
    let mut h = ready();
    h.reduce = true;
    tap(&mut h);
    let f = h.advance(20 * MS);
    let mut layer = volume_hud::Layer::new();
    let full = [0, 0, 720, 1600];
    let mut scene = vec![0xfffafafa; 720 * 1600];
    let mut screen = scene.clone();
    layer.compose(&mut screen, full, Some(f), |r| assert_eq!(r, volume_hud::METER));
    // A transition, a direct GPU band, then menu and single-pixel writes.
    for (i, rect) in [full, [0, 320, 720, 462], [660, 219, 707, 469], [703, 338, 704, 339],
                      [0, 0, 80, 1600]].into_iter().enumerate() {
        let [l, t, r, b] = rect;
        for y in t..b {
            for x in l..r {
                let at = (y * 720 + x) as usize;
                let color = if (x + y + i as u32) % 2 == 0 { 0xff121212 } else { 0xfffcfbfa };
                screen[at] = color;
                scene[at] = color;
            }
        }
        layer.compose(&mut screen, rect, None, |_| {});
        let mut expected = scene.clone();
        for (y, row) in expected.chunks_exact_mut(720).enumerate() {
            f.paint(row, 0, y as u32);
        }
        assert_eq!(screen[338 * 720 + 703], 0xff000000);
        assert!(screen == expected, "compositing changed outside {rect:?} or left a gap");
    }
    for t in [40, 57, 95, 115] {
        h.reduce = false;
        layer.compose(&mut screen, full, Some(h.advance(t * MS)), |_| {});
    }
    layer.compose(&mut screen, full, Some(Frame::default()), |_| {});
    assert!(screen == scene, "old scene or volume trails on release");
    assert!(!layer.visible());
}

#[test]
fn default_physical_rocker_tracks_confirmed_steps_up_and_down() {
    for (dir, sign) in [(1u8, 1.), (2, -1.)] {
        let mut h = ready();
        let mut last = 330.;
        for n in 1..=6u8 {
            let now = (10 + (n - 1) as u64 * 100) * MS;
            let level = (8. + n as f32 * sign) as u32;
            h.observe(level, [n, 0, 0, 0, dir, dir, 0, 0], None, now);
            h.advance(now);
            let center = moving_center(h.advance(now + 90 * MS));
            assert!((last - center) * sign > 9., "dir={dir} step={n}: {last} to {center}");
            last = center;
        }
    }
}

#[test]
fn rail_stays_centered_between_keys_with_or_without_the_side_agent() {
    for active in [false, true] {
        let mut h = ready();
        h.side_agent(active);
        h.reduce = true;
        for level in 0..=15 {
            let now = (10 + level as u64 * 20) * MS;
            h.observe(level, [0; 8], Some(Action::Set(level)), now);
            let f = h.advance(now);
            let all = shapes(f, 190);
            assert_eq!(all.len(), 15);
            assert_eq!(shapes(f, 90).len(), level as usize);
            let mid = (all[7].0 + all[7].1) / 2;
            assert_eq!(mid, (282 + 394) / 2);
        }
        let (top, bottom) = if active { (259, 417) } else { (215, 461) };
        assert_eq!(h.touch(670, 339, true, false, 400 * MS).1, Some(Action::Set(7)));
        assert_eq!(h.touch(670, bottom, true, false, 410 * MS).1, Some(Action::Set(0)));
        h.observe(0, [0; 8], Some(Action::Set(0)), 410 * MS);
        assert_eq!(h.touch(670, top, true, false, 420 * MS).1, Some(Action::Set(15)));
    }
}

#[test]
fn side_agent_clears_both_rocker_modes_during_a_hold_and_rebound() {
    for at_keys in [false, true] {
        let mut h = ready();
        h.at_keys = at_keys;
        h.side_agent(true);
        let cmd = h.key(-1, 1, 10 * MS);
        h.observe(0, [0; 8], cmd, 10 * MS);
        for t in (10..=1600).step_by(5) {
            if t == 900 { h.key(-1, 0, t * MS); }
            let f = h.advance(t * MS);
            for y in 430..520 {
                let mut strip = [0xffe0dfd7; 52];
                f.paint(&mut strip, 668, y);
                assert_eq!(strip, [0xffe0dfd7; 52], "overlap at {t} ms, y={y}");
            }
        }
    }
}
