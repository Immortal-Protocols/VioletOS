//! Exercise the shipped clipboard at its kernel boundary. No clipboard data
//! is printed, included in a failure message or written to the fake disk.
use crate::open::{
    abi::{EVENT_KEY_DOWN as DOWN, EVENT_KEY_UP as UP},
    clipboard::{Clipboard, MAX},
};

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
    assert!(!c.write(Some(1), bytes, 1));
    assert!(c.read(Some(1), MAX, 1).is_none());
    c.issue(1, 2, 1);
    assert!(!c.write(None, bytes, 2));
    assert!(c.write(Some(1), bytes, 2));
    c.blur();
    assert!(c.read(Some(2), MAX, 3).is_none());
    c.issue(2, 5, 4);
    assert!(c.read(None, MAX, 5).is_none());
    assert!(c.read(Some(1), MAX, 5).is_none());
    assert!(c.read(Some(2), MAX, 5) == Some(bytes));
    assert!(c.read(Some(2), MAX, 6).is_none());
    c.issue(2, 5, 7);
    c.blur();
    assert!(c.read(Some(2), MAX, 8).is_none());
    c.issue(2, 5, 9);
    assert!(c.read(Some(2), MAX, 1_000_000_009).is_none());
    c.issue(2, 5, 10);
    assert!(c.read(Some(2), 4, 11).is_none());
    assert!(c.read(Some(2), MAX, 11).is_none());
    c.issue(2, 4, 12);
    assert!(c.read(Some(2), MAX, 13).is_none());
}

#[test]
fn invalid_copies_leave_the_previous_value_whole() {
    let mut c = Clipboard::default();
    let fill = vec![b'x'; MAX];
    c.issue(1, 3, 1);
    assert!(c.write(Some(1), &fill, 2));
    for bytes in [&[][..], &[0xff], &vec![b'x'; MAX + 1]] {
        c.issue(1, 4, 3);
        assert!(!c.write(Some(1), bytes, 4));
        c.issue(1, 5, 5);
        assert!(c.read(Some(1), MAX, 6) == Some(&fill[..]));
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
    assert!(c.write(Some(1), b"sample", 0));
    assert!(c.open(1 << 5, [280, 500, 440, 540], true, 0));
    assert_eq!(c.touch(360, 410, true, false, 1), Some(0));
    assert_eq!(c.touch(360, 410, false, false, 2), Some(0));
    let b = c.tick(3).unwrap();
    assert!(b[3] < 500 && c.deadline().is_none());
    c.draw(b, 3, |_, _, _, _| {});
    let t = 100_000_000;
    assert_eq!(c.touch(360, 410, true, false, t), Some(0));
    assert!(!c.open(1 << 2, [280, 500, 440, 540], false, t));
    assert_eq!(c.touch(50, 410, false, false, t), Some(0));
    c.touch(360, 410, true, false, t);
    c.cancel_contact();
    assert_eq!(c.touch(360, 410, false, false, t), None);
    c.touch(360, 410, true, false, t);
    assert_eq!(c.touch(360, 410, false, false, t), Some(5));
    c.issue(1, 5, t);
    assert_eq!(c.read(Some(1), MAX, t), Some(&b"sample"[..]));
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
        assert_eq!(c.touch(360, 410, true, false, 2), None);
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
        assert_eq!(c.touch(x, 410, true, false, at), Some(0));
        let code = c.touch(x, 410, false, false, at + 1).unwrap();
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
    assert!(c.write(Some(4), b"sample", 5));
    c.blur();
    assert_eq!(menu_actions(&mut c, 1 << paste), [paste]);
    assert_eq!(menu_actions(&mut c, caret), [paste, select]);
    assert_eq!(menu_actions(&mut c, range), [paste, copy, select, cut]);
    assert_eq!(menu_actions(&mut c, range & !(1 << select)), [paste, copy, cut]);
    // A read-only range and an older app asking for every shortcut.
    assert_eq!(menu_actions(&mut c, 14), [copy, select]);
    assert_eq!(menu_actions(&mut c, 126), [paste, copy, select, cut]);
    assert!(c.read(Some(4), MAX, 6).is_none());
    assert!(c.read(Some(8), MAX, 7).is_none());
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
        assert!(c.write(Some(1), b"sample", 0));
        assert!(c.open(mask, anchor, true, 0));
        let b = c.tick(1).unwrap();
        assert!(b[0] >= 16 && b[2] <= 704 && b[3] - b[1] == 120 && b[3] <= 1120);
        if above {
            assert!(b[3] as i32 + 16 <= anchor[1])
        } else {
            assert!(b[1] as i32 >= anchor[3] + 16)
        }
        let half = (b[2] - b[0]) as i32 / 2 - 8;
        let centre = ((anchor[0] + anchor[2]) / 2).clamp(24 + half, 696 - half);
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
