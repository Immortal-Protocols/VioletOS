//! Exercise the shipped clipboard at its kernel boundary. No clipboard data
//! is printed, included in a failure message or written to the fake disk.
use crate::open::{
    abi::{EVENT_KEY_DOWN as DOWN, EVENT_KEY_UP as UP},
    clipboard::{Clipboard, MAX},
};

fn write(c: &mut Clipboard, front: Option<u32>, bytes: &[u8], now: u64) -> bool {
    c.begin_write(front, now, true, bytes.len()).is_some_and(|permit| c.commit(permit, bytes))
}

#[test]
fn volume_notifications_and_edit_actions_have_distinct_wire_ids() {
    use crate::open::abi::{EVENT_EDIT, EVENT_VOLUME_CHANGED};
    // Keep 13 for installed apps that already handle clipboard actions.
    assert_eq!((EVENT_EDIT, EVENT_VOLUME_CHANGED), (13, 14));
}

#[test]
fn foreground_user_intent_is_one_shot_and_not_inherited_on_exit() {
    let mut c = Clipboard::default();
    let bytes = "  https://example.org/café?q=🌷\nÉté e\u{301} 👩‍🚀\n".as_bytes();
    assert!(!write(&mut c, Some(1), bytes, 1));
    assert!(c.read(Some(1), MAX, 1, true).is_none());
    c.issue(1, 2, 1);
    assert!(!write(&mut c, None, bytes, 2));
    assert!(write(&mut c, Some(1), bytes, 2));
    c.blur();
    assert!(c.read(Some(2), MAX, 3, true).is_none());
    c.issue(2, 5, 4);
    assert!(c.read(None, MAX, 5, true).is_none());
    assert!(c.read(Some(1), MAX, 5, true).is_none());
    assert!(c.read(Some(2), MAX, 5, true) == Some(bytes));
    assert!(c.read(Some(2), MAX, 6, true).is_none());
    c.issue(2, 5, 7);
    c.blur();
    assert!(c.read(Some(2), MAX, 8, true).is_none());
    c.issue(2, 5, 9);
    assert!(c.read(Some(2), MAX, 1_000_000_009, true).is_none());
    c.issue(2, 5, 10);
    assert!(c.read(Some(2), 4, 11, true).is_none());
    assert!(c.read(Some(2), MAX, 11, true).is_none());
    c.issue(2, 4, 12);
    assert!(c.read(Some(2), MAX, 13, true).is_none());
}

#[test]
fn invalid_copies_leave_the_previous_value_whole() {
    let mut c = Clipboard::default();
    let fill = vec![b'x'; MAX];
    c.issue(1, 3, 1);
    assert!(write(&mut c, Some(1), &fill, 2));
    for bytes in [&[][..], &[0xff], &vec![b'x'; MAX + 1]] {
        c.issue(1, 4, 3);
        assert!(!write(&mut c, Some(1), bytes, 4));
        assert!(!write(&mut c, Some(1), b"retry", 4));
        c.issue(1, 5, 5);
        assert!(c.read(Some(1), MAX, 6, true) == Some(&fill[..]));
    }
}

#[test]
fn hid_chords_have_the_same_actions_as_menu_releases() {
    for modifier in [0xe0, 0xe3, 0xe4, 0xe7] {
        let mut c = Clipboard::default();
        c.key(DOWN, 0x100 | modifier);
        for (usage, action) in [(4, 1), (6, 2), (27, 4), (25, 5), (29, 6)] {
            assert_eq!(c.key(DOWN, 0x100 | usage), Some(action));
            assert_eq!(c.key(UP, 0x100 | usage), None);
        }
        c.key(DOWN, 0x1e1);
        assert_eq!(c.key(DOWN, 0x106), Some(3));
        c.blur();
        assert_eq!(c.key(DOWN, 0x119), None);
    }
}

#[test]
fn paste_requires_visible_button_and_matching_release() {
    let mut c = Clipboard::default();
    c.issue(1, 2, 0);
    assert!(write(&mut c, Some(1), b"sample", 0));
    assert!(c.open(1 << 5, [280, 500, 440, 540], true, 0));
    assert_eq!(c.touch(360, 410, true, None, false, 1), Some(0));
    assert_eq!(c.touch(360, 410, false, None, false, 2), Some(0));
    let b = c.tick(3).unwrap();
    assert!(b[3] < 500 && c.deadline().is_none());
    c.draw(b, 3, |_, _, _, _| {});
    let t = 100_000_000;
    assert_eq!(c.touch(360, 410, true, None, false, t), Some(0));
    assert!(!c.open(1 << 2, [280, 500, 440, 540], false, t));
    assert_eq!(c.touch(50, 410, false, None, false, t), Some(0));
    c.touch(360, 410, true, None, false, t);
    c.cancel_contact();
    assert_eq!(c.touch(360, 410, false, None, false, t), None);
    c.touch(360, 410, true, None, false, t);
    assert_eq!(c.touch(360, 410, false, None, false, t), Some(5));
    c.issue(1, 5, t);
    assert_eq!(c.read(Some(1), MAX, t, true), Some(&b"sample"[..]));
    assert!(c.open(126, [1, 50, 120, 152], false, t));
    let b = c.tick(t).unwrap();
    assert!(b[1] > 152 && b[2] <= 712);
    assert!(c.deadline().is_some());
    c.close(t + 32_000_000);
    c.tick(t + 220_000_000);
    assert!(c.deadline().is_none());
    assert!(!c.open(1 << 5, [-2, 0, 0, 0], false, t));
}

// Walk the rendered row like a finger. A new button starts where the
// release action changes, independent of text advances or total width.
fn menu_actions(c: &mut Clipboard, mask: u16) -> Vec<u16> {
    let mut actions = Vec::new();
    assert!(c.open(mask, [280, 500, 440, 540], true, 1));
    if !c.showing() {
        assert_eq!(c.touch(360, 410, true, None, false, 2), None);
        return actions;
    }
    let bounds = c.tick(2).unwrap();
    // Damage can also cover the previous, wider menu.
    let mut row = Vec::new();
    c.draw(bounds, 2, |x, y, _, alpha| {
        if y == 424 && alpha > 0 {
            row.push(x as i32);
        }
    });
    for x in row {
        let at = 100_000_000 + x as u64 * 2;
        assert_eq!(c.touch(x, 410, true, None, false, at), Some(0));
        let code = c.touch(x, 410, false, None, false, at + 1).unwrap();
        if actions.last() != Some(&code) {
            actions.push(code);
        }
    }
    actions
}

#[test]
fn paste_moves_to_the_front_only_after_a_copy_and_never_reads_on_open() {
    let mut c = Clipboard::default();
    let (select, copy, cut, paste) = (1, 2, 4, 5);
    let range = (1 << select) | (1 << copy) | (1 << cut) | (1 << paste);
    let caret = (1 << select) | (1 << paste);
    assert_eq!(menu_actions(&mut c, range), [copy, select, cut]);
    assert_eq!(menu_actions(&mut c, caret), [select]);
    assert!(menu_actions(&mut c, 1 << paste).is_empty());

    c.issue(4, copy, 4);
    assert!(write(&mut c, Some(4), b"sample", 5));
    c.blur();
    assert_eq!(menu_actions(&mut c, 1 << paste), [paste]);
    assert_eq!(menu_actions(&mut c, caret), [paste, select]);
    assert_eq!(menu_actions(&mut c, range), [paste, copy, select, cut]);
    assert_eq!(menu_actions(&mut c, range & !(1 << select)), [paste, copy, cut]);
    // A read-only range and an older app asking for every shortcut.
    assert_eq!(menu_actions(&mut c, 14), [copy, select]);
    assert_eq!(menu_actions(&mut c, 126), [paste, copy, select, cut]);
    assert!(c.read(Some(4), MAX, 6, true).is_none());
    assert!(c.read(Some(8), MAX, 7, true).is_none());
}

#[test]
fn studio_menu_reserves_the_header_and_the_keyboard_and_balances_the_caps() {
    for (mask, anchor, above) in [
        (62, [48, 256, 670, 376], false),  // first lines of a Studio note
        (126, [48, 296, 128, 336], false), // legacy request near the left edge
        (14, [278, 296, 368, 336], false), // read-only
        (32, [72, 1042, 78, 1082], true),  // composer above the keyboard
        (62, [510, 1010, 680, 1050], true),
    ] {
        let mut c = Clipboard::default();
        c.issue(1, 2, 0);
        assert!(write(&mut c, Some(1), b"sample", 0));
        assert!(c.open(mask, anchor, true, 0));
        let b = c.tick(1).unwrap();
        assert!(b[0] >= 16 && b[2] <= 704 && b[3] - b[1] == 120 && b[3] <= 1120);
        if above {
            assert!(b[3] as i32 + 16 <= anchor[1])
        } else {
            assert!(b[1] as i32 >= anchor[3] + 16)
        }
        let half = (b[2] - b[0]) as i32 / 2 - 8;
        let right = if b[1] < 511 && b[3] > 165 { 634 } else { 696 };
        let centre = ((anchor[0] + anchor[2]) / 2).clamp(24 + half, right - half);
        assert_eq!((b[0] + b[2]) as i32 / 2, centre);
        let mut rect = [720, 1600, 0, 0];
        let mut dark = 0;
        c.draw(b, 1, |x, y, tone, alpha| {
            if alpha == 256 {
                rect = [
                    rect[0].min(x),
                    rect[1].min(y),
                    rect[2].max(x),
                    rect[3].max(y),
                ];
                if tone < 80 {
                    dark += 1
                }
            }
        });
        assert_eq!(rect[3] - rect[1] + 1, 88);
        assert!(dark > 40);
    }
}

#[test]
fn denied_access_and_bad_user_pages_also_spend_the_action() {
    let mut c = Clipboard::default();
    let front = Some(1);
    c.issue(1, 2, 0);
    assert!(write(&mut c, front, b"original", 0));
    c.issue(1, 5, 1);
    assert!(c.read(front, MAX, 2, false).is_none());
    assert!(c.read(front, MAX, 3, true).is_none());
    c.issue(1, 2, 4);
    assert!(c.begin_write(front, 5, false, 1).is_none());
    assert!(!write(&mut c, front, b"retry", 6));
    c.issue(1, 4, 7);
    // A failed copy from app memory never reaches commit.
    let _ = c.begin_write(front, 8, true, 1).unwrap();
    assert!(!write(&mut c, front, b"retry", 9));
    c.issue(1, 5, 10);
    c.reject_transfer(Some(2));
    c.reject_transfer(front);
    assert!(c.read(front, MAX, 11, true).is_none());
    c.issue(1, 5, 12);
    assert!(c.read(front, MAX, 13, true) == Some(&b"original"[..]));
}

#[test]
fn menu_captures_primary_and_slot_until_lift_even_if_dismissed_mid_drag() {
    let mut c = Clipboard::default();
    let t = 100_000_000;
    for slot in [Some(7), None] {
        assert!(c.open(1 << 2, [280, 500, 440, 540], true, 0));
        let b = c.tick(1).unwrap();
        c.draw(b, 1, |_, _, _, _| {});
        assert_eq!(c.touch(360, 410, true, slot, false, t), Some(0));
        let slots = [(7, 360, 410, false), (2, 360, 410, true)];
        assert_eq!(c.filter_slots(slots.into_iter()), 1 << 7);
        c.close(t + 1);
        assert_eq!(c.touch(55, 900, true, slot, false, t+2), Some(0));
        assert_eq!(c.filter_slots([(7, 55, 900, false)].into_iter()), 1 << 7);
        c.blur();
        assert_eq!(c.touch(55, 900, false, slot, false, t+3), Some(0));
        // A stale snapshot after release cannot start an app gesture.
        assert_eq!(c.filter_slots([(7, 55, 900, false)].into_iter()), 1 << 7);
        assert_eq!(c.filter_slots(core::iter::empty()), 0);
        assert_eq!(c.touch(55, 900, true, slot, false, t+4), None);
        assert_eq!(c.filter_slots([(7, 55, 900, false)].into_iter()), 0);
    }
}

#[test]
fn cancelling_a_menu_contact_does_not_fire_or_block_the_next_press() {
    let mut c = Clipboard::default();
    assert!(c.open(1 << 2, [280, 500, 440, 540], true, 0));
    let b = c.tick(1).unwrap();
    c.draw(b, 1, |_, _, _, _| {});
    let t = 100_000_000;
    assert_eq!(c.touch(360, 410, true, Some(4), false, t), Some(0));
    // A second tap on the menu stays private, unrelated contacts still pass.
    let slots = [(4, 360, 410, false), (2, 360, 410, false), (9, 200, 700, false)];
    assert_eq!(c.filter_slots(slots.into_iter()), (1 << 4) | (1 << 2));
    c.cancel_contact();
    assert_eq!(c.touch(360, 410, false, Some(4), false, t+1), None);
    assert_eq!(c.touch(200, 700, true, Some(4), false, t+2), None);
    let slots = [(4, 200, 700, false), (2, 100, 900, false)];
    assert_eq!(c.filter_slots(slots.into_iter()), 1 << 2);
}

#[test]
fn a_right_aligned_edit_menu_never_covers_the_slider_or_its_drag_target() {
    use crate::open::volume_hud::TOUCH_LEFT;
    let mut c = Clipboard::default();
    c.issue(1, 2, 0);
    assert!(write(&mut c, Some(1), b"sample", 0));
    for mask in (2..=254).step_by(2) {
        assert!(c.open(mask, [680, 500, 720, 550], true, 0));
        if !c.showing() { continue; }
        let b = c.tick(1).unwrap();
        assert!(b[2] <= TOUCH_LEFT as u32);
        c.draw(b, 1, |x, _, _, _| assert!(x < TOUCH_LEFT as usize));
        assert_eq!(c.touch(TOUCH_LEFT, 410, true, Some(1), false, 100_000_000), None);
    }
}
