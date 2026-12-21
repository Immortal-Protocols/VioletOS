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
            connected |= (550..625).any(|y| row(f, y)[712..].iter().all(|&c| c & 255 < 120));
        }
        // Only count the detached heads, away from the rightmost pixels.
        let n = shapes(f, 90).len();
        if counts.last() != Some(&n) { counts.push(n); }
    }
    assert!(connected, "missing liquid bridge during emergence");
    assert_eq!(counts, (0..=15).collect::<Vec<_>>());
    assert!(row(h.frame, 615)[710..].iter().all(|&c| c == 0xffe0dfd7));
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
    assert_eq!(row(f,427)[716],0xff000000);
    assert_ne!(row(f,572)[716],0xff000000);
    tail[0]+=1;
    assert_eq!(h.observe(15,tail,None,320*MS),None);
    assert!(h.advance(2500*MS).meter());
    tail[4]=0;
    h.observe(15,tail,None,2550*MS);
    assert!(h.advance(3500*MS).meter());
    assert!(!h.advance(4500*MS).visible());
}
#[test]
fn slider_owns_its_drag_and_clamps_both_ends() {
    let mut h=ready();
    assert_eq!(h.touch(715,430,true,false,1),(false,None));
    tap(&mut h);
    h.advance(200*MS);
    assert_eq!(h.touch(150,520,true,true,201*MS),(false,None));
    assert_eq!(h.touch(701,820,true,true,202*MS),(false,None));
    assert_eq!(h.touch(702,500,true,false,205*MS),(true,Some(Action::Set(7))));
    assert_eq!(h.touch(300,90,true,false,210*MS),(true,Some(Action::Set(15))));
    assert_eq!(h.touch(401,1500,true,false,235*MS),(true,Some(Action::Set(0))));
    assert_eq!(h.touch(0,0,false,false,265*MS),(true,None));
    assert!(!h.captured());
}
#[test]
fn power_on_the_same_edge_is_not_a_volume_change() {
    let mut h=ready();
    h.power(true);
    let f=h.advance(120*MS);
    assert!(f.power() && !f.meter());
    assert_eq!(row(f,790)[717],0xff000000);
    assert_eq!(row(f,790)[702],0xffe0dfd7);
    h.power(false);
    assert!(!h.advance(700*MS).visible());
    assert_eq!(h.level(),Some(8));
}
#[test]
fn reduced_motion_and_partial_redraws() {
    let mut h=ready();
    h.reduce=true;
    tap(&mut h);
    let f=h.advance(18*MS);
    assert!(row(f,427)[719] & 255 > 180, "no black edge deformation");
    for y in [380,385,450,600,612,635] {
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
            let y = (615. - i as f32 * 232. / 14.) as u32;
            let mut dark = [0xff121212];
            f.paint(&mut dark, 703, y);
            assert_eq!(row(f, y)[703] == 0xff000000, i < level);
            assert_eq!(dark[0] == 0xffffffff, i < level);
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
        assert_eq!(row(f, 499)[703], 0xff000000);
        for y in 475..490 {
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
        let (hit,cmd) = h.touch(707,420,true,true,t);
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
            // Even the stretched lower droplet must clear the power key.
            assert_eq!(row(f, volume_hud::POWER[1]), [0xffe0dfd7; 720]);
        }
        assert!(length.windows(2).all(|a| a[0].abs_diff(a[1]) <= 4));
        assert!(length.iter().rev().take(50).any(|&h| h < *length.last().unwrap()), "missing rebound");
        assert_eq!(h.level(), Some(limit));
    }
}

// Connected rows of ink, excluding the separate right-hand rocker.
fn shapes(f: Frame, threshold: u32) -> Vec<(usize, usize, usize)> {
    let mut runs: Vec<(usize, usize, usize)> = Vec::new();
    for y in 310..680 {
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
    for (start, y, dir, target) in [(10, 427, 1, 15), (2100, 572, -1, 0)] {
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
    for (dir, y, new_level) in [(1, 427, 9), (-1, 572, 7)] {
        let mut h = ready();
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
        assert_eq!(h.touch(x, 427, true, true, 10 * MS), (false, None));
    }
    assert_eq!(h.touch(719, 572, true, true, 20 * MS), (true, Some(Action::Step(-1))));
    assert_eq!(h.touch(696, 407, true, true, 50 * MS), (true, Some(Action::Set(13))));
    assert_eq!(h.touch(696, 392, true, true, 60 * MS), (true, Some(Action::Set(14))));
    assert_eq!(h.touch(696, 376, true, true, 70 * MS), (true, Some(Action::Set(15))));
    assert_eq!(h.touch(696, 622, true, true, 80 * MS), (true, Some(Action::Set(0))));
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
        assert_eq!(h.touch(705, 588, true, true, 310 * MS), (true, None));
        assert_eq!(h.repeating(439 * MS), None);
        if drag {
            assert_eq!(h.touch(705, 568, true, true, 450 * MS), (true, Some(Action::Set(3))));
            assert_eq!(h.repeating(610 * MS), None);
        } else {
            assert_eq!(h.repeating(480 * MS), Some(Action::Step(-1)));
            assert_eq!(h.repeating(610 * MS), Some(Action::Step(-1)));
        }
        assert_eq!(h.touch(705, 588, false, true, 660 * MS), (true, None));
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
    for (dir, key, start) in [(1, 427, 0), (-1, 572, 15)] {
        let mut h = Hud::default();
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
        assert!(rest.meter());
        assert!((290..680).all(|y| row(rest, y)[719] == 0xffe0dfd7));
    }
}

#[test]
fn short_physical_press_leans_the_rim_without_moving_the_power_key() {
    for (dir, key, level) in [(1, 427, 9), (2, 572, 7)] {
        let mut h = ready();
        h.power(true);
        h.observe(level, [1, 0, 0, 0, dir, dir, 0, 0], None, 10 * MS);
        let f = h.advance(100 * MS);
        let delta = (rim_center(f, key) - key as f32).abs();
        assert!((9.0..15.0).contains(&delta));
        assert!((rim_center(f, 790) - 790.).abs() <= 0.5);
        h.reduce = true;
        let reduced = h.advance(110 * MS);
        assert!((290..900).all(|y| row(reduced, y)[719] == 0xffe0dfd7));
    }
}
