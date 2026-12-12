//! QEMU-only unified shared-memory (VSHM) touch ring and Display acknowledgment page.
//!
//! Security boundary: Display maps `0x4912_0000` (`H2G_TOUCH_HEADER`) and
//! `0x4912_1000` (`H2G_TOUCH_RING`) read-only (`seL4_CanRead`), and
//! `0x4912_2000` (`G2H_DISPLAY_ACK`) read-write (`seL4_AllRights`).
//! `OPEN_RT` has NO mapping of these three pages, confining lock-screen and
//! passcode touches strictly inside Display.

#[cfg(all(qemu_board, target_arch = "aarch64"))]
mod imp {
    use core::sync::atomic::{fence, Ordering};
    use crate::process::TOUCH_SLOTS;
    use crate::process::{server, trusted};

    const VSHM_MAGIC: u32 = 0x4d48_5356; // "VSHM" little-endian
    const VSHM_VERSION: u32 = 1;

    const H2G_TOUCH_HDR: usize = 0x0980_8000;
    const H2G_TOUCH_RING: usize = 0x0980_9000;
    const G2H_DISPLAY_ACK: usize = 0x0980_a000;

    const TOUCH_RING_CAP: u32 = 64;
    const FRAME_BYTES: usize = 64;
    const MAX_CONTACTS: usize = 6;

    // H2G_TOUCH_HEADER byte offsets
    const OFF_MAGIC: usize = 0x00;
    const OFF_VERSION: usize = 0x04;
    const OFF_SESSION: usize = 0x08;
    const OFF_TOUCH_HEAD: usize = 0x10;

    // G2H_DISPLAY_ACK byte offsets
    const ACK_MAGIC: usize = 0x00;
    const ACK_VERSION: usize = 0x04;
    const ACK_SESSION: usize = 0x08;
    const ACK_TAIL: usize = 0x0c;
    const ACK_LAST_SEQ: usize = 0x10;
    const ACK_UI_MODE: usize = 0x14;
    const ACK_UI_FLAGS: usize = 0x18;
    const ACK_FRAME_CNT: usize = 0x1c;
    const ACK_LAST_TOUCH_NS: usize = 0x20;
    const ACK_NOW_NS: usize = 0x28;

    #[inline(always)]
    fn ro_u32(addr: usize) -> u32 {
        unsafe { (addr as *const u32).read_volatile() }
    }

    #[inline(always)]
    fn ro_u16(addr: usize) -> u16 {
        unsafe { (addr as *const u16).read_volatile() }
    }

    #[inline(always)]
    fn ro_u8(addr: usize) -> u8 {
        unsafe { (addr as *const u8).read_volatile() }
    }

    #[inline(always)]
    fn rw_w32(addr: usize, val: u32) {
        unsafe { (addr as *mut u32).write_volatile(val) }
    }

    #[inline(always)]
    fn rw_w64(addr: usize, val: u64) {
        unsafe { (addr as *mut u64).write_volatile(val) }
    }

    #[derive(Clone, Copy)]
    struct Contact {
        x: i32,
        y: i32,
        slot_id: u8,
        state: u8, // 1 = down, 2 = move, 3 = up
    }

    struct TouchFrame {
        seq: u32,
        count: usize,
        contacts: [Contact; MAX_CONTACTS],
    }

    fn read_frame(slot_idx: u32) -> TouchFrame {
        let base = H2G_TOUCH_RING + ((slot_idx & (TOUCH_RING_CAP - 1)) as usize) * FRAME_BYTES;
        let seq = ro_u32(base);
        let count = (ro_u16(base + 0x04) as usize).min(MAX_CONTACTS);
        let mut contacts = [Contact { x: 0, y: 0, slot_id: 0, state: 3 }; MAX_CONTACTS];
        for (i, c) in contacts.iter_mut().enumerate().take(count) {
            let cb = base + 0x10 + i * 8;
            c.x = i32::from(ro_u16(cb));
            c.y = i32::from(ro_u16(cb + 2));
            c.slot_id = ro_u8(cb + 4) & 0x0f;
            c.state = ro_u8(cb + 5);
        }
        TouchFrame { seq, count, contacts }
    }

    pub struct ShmTouch {
        session: u32,
        primary_tail: u32,
        mt_tail: u32,
        last_seq: u32,
        last_touch_ns: u64,
        ack_seq: u32,
        last_primary: Option<(u8, i32, i32, bool)>,
        last_xy: (i32, i32),
        pending_primary: Option<(i32, i32, bool, u8, u64)>,
    }

    impl ShmTouch {
        pub const fn new() -> Self {
            Self {
                session: 0,
                primary_tail: 0,
                mt_tail: 0,
                last_seq: 0,
                last_touch_ns: 0,
                ack_seq: 0,
                last_primary: None,
                last_xy: (0, 0),
                pending_primary: None,
            }
        }

        pub fn is_live(&mut self) -> bool {
            let magic = ro_u32(H2G_TOUCH_HDR + OFF_MAGIC);
            let version = ro_u32(H2G_TOUCH_HDR + OFF_VERSION);
            let session = ro_u32(H2G_TOUCH_HDR + OFF_SESSION);
            if magic != VSHM_MAGIC || version != VSHM_VERSION || session == 0 {
                return false;
            }
            if session != self.session {
                fence(Ordering::Acquire);
                let head = ro_u32(H2G_TOUCH_HDR + OFF_TOUCH_HEAD);
                self.session = session;
                self.primary_tail = head;
                self.mt_tail = head;
                self.last_seq = 0;
                self.last_primary = None;
                self.pending_primary = None;
                self.write_ack_header(head);
            }
            true
        }

        fn write_ack_header(&self, tail: u32) {
            rw_w32(G2H_DISPLAY_ACK + ACK_SESSION, self.session);
            rw_w32(G2H_DISPLAY_ACK + ACK_TAIL, tail);
            rw_w32(G2H_DISPLAY_ACK + ACK_LAST_SEQ, self.last_seq);
            rw_w64(G2H_DISPLAY_ACK + ACK_LAST_TOUCH_NS, self.last_touch_ns);
            rw_w32(G2H_DISPLAY_ACK + ACK_VERSION, VSHM_VERSION);
            fence(Ordering::Release);
            rw_w32(G2H_DISPLAY_ACK + ACK_MAGIC, VSHM_MAGIC);
        }

        pub fn next_primary(&mut self, now_ns: u64) -> Option<(i32, i32, bool, u8, u64)> {
            if let Some(pending) = self.pending_primary.take() {
                return Some(pending);
            }
            if !self.is_live() {
                return None;
            }
            let head = ro_u32(H2G_TOUCH_HDR + OFF_TOUCH_HEAD);
            fence(Ordering::Acquire);
            while self.primary_tail != head {
                if head.wrapping_sub(self.primary_tail) > TOUCH_RING_CAP {
                    self.primary_tail = head.wrapping_sub(TOUCH_RING_CAP);
                }
                let frame = read_frame(self.primary_tail);
                self.primary_tail = self.primary_tail.wrapping_add(1);
                if frame.seq != 0 {
                    self.last_seq = frame.seq;
                }
                self.last_touch_ns = now_ns;
                self.write_ack_header(self.primary_tail);

                // Select primary contact: keep previously tracked slot if still down,
                // else take first active contact; otherwise release.
                let prev = self.last_primary;
                let active = prev
                    .filter(|(_, _, _, down)| *down)
                    .and_then(|(pid, _, _, _)| {
                        frame.contacts[..frame.count]
                            .iter()
                            .find(|c| c.slot_id == pid && c.state != 3)
                    })
                    .or_else(|| {
                        frame.contacts[..frame.count]
                            .iter()
                            .find(|c| c.state != 3)
                    });

                let (id, x, y, down) = if let Some(c) = active {
                    (c.slot_id, c.x, c.y, true)
                } else if frame.count > 0 {
                    let c = &frame.contacts[0];
                    (c.slot_id, c.x, c.y, false)
                } else {
                    let pid = prev.map_or(0, |(id, _, _, _)| id);
                    (pid, self.last_xy.0, self.last_xy.1, false)
                };

                if prev == Some((id, x, y, down)) {
                    continue;
                }

                // If primary finger switched without an explicit release of the previous
                // finger, emit an UP for the old slot before pressing the new slot.
                if let Some((old_id, old_x, old_y, true)) = prev {
                    if down && id != old_id {
                        self.last_xy = (x, y);
                        self.last_primary = Some((id, x, y, true));
                        self.pending_primary = Some((x, y, true, 0x80 | id, now_ns));
                        return Some((old_x, old_y, false, 0x80 | old_id, now_ns));
                    }
                }

                self.last_xy = (x, y);
                self.last_primary = if down { Some((id, x, y, true)) } else { None };
                return Some((x, y, down, 0x80 | id, now_ns));
            }
            None
        }

        pub fn next_mt(&mut self, now_ns: u64) -> Option<server::TouchSample> {
            if !self.is_live() {
                return None;
            }
            let head = ro_u32(H2G_TOUCH_HDR + OFF_TOUCH_HEAD);
            fence(Ordering::Acquire);
            if self.mt_tail == head {
                return None;
            }
            if head.wrapping_sub(self.mt_tail) > TOUCH_RING_CAP {
                self.mt_tail = head.wrapping_sub(TOUCH_RING_CAP);
            }
            let frame = read_frame(self.mt_tail);
            self.mt_tail = self.mt_tail.wrapping_add(1);
            if frame.seq != 0 {
                self.last_seq = frame.seq;
            }
            self.last_touch_ns = now_ns;
            if self.mt_tail.wrapping_sub(self.primary_tail) < 0x8000_0000 {
                self.write_ack_header(self.mt_tail);
            } else {
                self.write_ack_header(self.primary_tail);
            }

            let mut slots = [server::TouchSlot::default(); TOUCH_SLOTS];
            let mut primary_idx: Option<usize> = None;
            let mut any_down = false;
            for i in 0..frame.count {
                let c = &frame.contacts[i];
                let down = c.state != 3;
                let ev = match c.state {
                    1 => 1,
                    3 => 3,
                    _ => 2,
                };
                if down {
                    any_down = true;
                    if primary_idx.is_none() {
                        primary_idx = Some(i);
                    }
                }
                slots[i] = server::TouchSlot {
                    id: c.slot_id,
                    x: c.x,
                    y: c.y,
                    ev,
                    p: u8::from(down),
                    down,
                };
            }
            let (px, py, pdown, pid) = if let Some(idx) = primary_idx {
                let c = &frame.contacts[idx];
                (c.x, c.y, true, c.slot_id)
            } else if frame.count > 0 {
                let c = &frame.contacts[0];
                (c.x, c.y, false, c.slot_id)
            } else {
                (self.last_xy.0, self.last_xy.1, false, 0)
            };

            Some(server::TouchSample {
                x: px,
                y: py,
                down: pdown,
                any_down,
                primary_id: pid,
                count: frame.count,
                slots,
            })
        }

        pub fn publish(&mut self, d: &server::Display, now_ns: u64) {
            if !self.is_live() {
                return;
            }
            let mode = d.ui.mode() as u32;
            let locked = u32::from(d.ui.pass.locked);
            let opened = u32::from(d.ui.pass.opened);
            let pin_set = u32::from(d.ui.pass.is_set());
            let covers = u32::from(d.ui.mode() != trusted::Mode::App);
            let asleep = u32::from(!d.comp.scene.is_on());
            let kb_vis = u32::from(d.ui.pass.keyboard);
            let flags = locked
                | (opened << 1)
                | (pin_set << 2)
                | (covers << 3)
                | (asleep << 4)
                | (kb_vis << 5);

            self.ack_seq = self.ack_seq.wrapping_add(1);
            rw_w32(G2H_DISPLAY_ACK + ACK_UI_MODE, mode);
            rw_w32(G2H_DISPLAY_ACK + ACK_UI_FLAGS, flags);
            rw_w32(G2H_DISPLAY_ACK + ACK_FRAME_CNT, self.ack_seq);
            rw_w64(G2H_DISPLAY_ACK + ACK_NOW_NS, now_ns);
            self.write_ack_header(self.primary_tail);
        }
    }
}

#[cfg(not(all(qemu_board, target_arch = "aarch64")))]
mod imp {
    use crate::process::server;
    pub struct ShmTouch;
    impl ShmTouch {
        pub const fn new() -> Self { Self }
        #[inline(always)]
        pub fn is_live(&mut self) -> bool { false }
        #[inline(always)]
        pub fn next_primary(&mut self, _now_ns: u64) -> Option<(i32, i32, bool, u8, u64)> { None }
        #[inline(always)]
        pub fn next_mt(&mut self, _now_ns: u64) -> Option<server::TouchSample> { None }
        #[inline(always)]
        pub fn publish(&mut self, _d: &server::Display, _now_ns: u64) {}
    }
}

pub use imp::ShmTouch;
