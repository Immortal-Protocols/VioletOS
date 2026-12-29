#[path = "gpu_world_layout.rs"]
mod world;
// Address plan for one foreground mesh context. Only signed ranges can
// receive data. Executables and all addresses in the command list are fixed.
pub const BASE: u32 = 0xf2c0_0000;
pub const MAX: u32 = 16 << 20;
// Opt-in VKM5 world profile only; ends at 0xfcc00000.
pub const MAX_WORLD: u32 = 160 << 20;
pub const STRIDE: u32 = 0xac000;
pub const MAX_RANGES: usize = 16;
pub const MAX_IB: usize = 8;
#[derive(Clone, Copy, Default)]
pub struct Span {
    pub start: u32,
    pub len: u32,
}
impl Span {
    pub const ZERO: Self = Self { start: 0, len: 0 };
    pub fn contains(self, start: u32, len: u32) -> bool {
        len != 0 && start >= self.start && len <= self.len && start - self.start <= self.len - len
    }
    fn intersects(self, other: Self) -> bool {
        self.start < other.start + other.len && other.start < self.start + self.len
    }
}
pub fn word(data: &[u8]) -> u32 {
    u32::from_le_bytes(data[..4].try_into().unwrap())
}
#[derive(Clone, Copy)]
pub struct Layout {
    pub size: u32,
    pub out: u32,
    pub tag: u32,
    pub pitch: u32,
    indirect: bool,
    world: bool,
    pub paired: bool,
    pub ib: [Span; MAX_IB],
    pub uploads: [Span; MAX_RANGES],
}
impl Layout {
    pub const EMPTY: Self = Self {
        size: 0,
        out: 0,
        tag: 0,
        pitch: 0,
        indirect: false,
        world: false,
        paired: false,
        ib: [Span::ZERO; MAX_IB],
        uploads: [Span::ZERO; MAX_RANGES],
    };
    pub fn decode(bytes: &[u8], width: u32, height: u32) -> Option<(Self, &[u8])> {
        if bytes.len() < 80
            || bytes.len() % 8 != 0
            || !matches!(&bytes[..8], b"VKM2A610" | b"VKM3A610" | b"VKM4A610" | b"VKM5A610" | b"VKM6A610")
            || word(&bytes[8..]) != width
            || word(&bytes[12..]) != height
            || width < 16
            || width % 16 != 0
            || width > 720
            || !(16..=1600).contains(&height)
        {
            return None;
        }
        let mut m = Self {
            indirect: bytes[3] != b'2',
            world: bytes[3] >= b'5',
            paired: bytes[3] == b'6',
            pitch: if bytes[3] >= b'4' {
                (width * 4 + 255) & !255
            } else {
                width * 4
            },
            size: word(&bytes[16..]),
            out: word(&bytes[20..]),
            tag: u32::from_be_bytes(bytes[32..36].try_into().ok()?),
            ..Self::EMPTY
        };
        let (ni, nu) = (word(&bytes[24..]) as usize, word(&bytes[28..]) as usize);
        let arena = Span {
            start: BASE,
            len: m.size,
        };
        let output = Span {
            start: m.out,
            len: (m.pitch * height + 4095) & !4095,
        };
        if m.size > if m.world { MAX_WORLD } else { MAX }
            || m.size % 4096 != 0
            || m.out % 4096 != 0
            || !arena.contains(m.out, output.len)
            || !(1..=MAX_IB).contains(&ni)
            || (m.paired && ni != 2)
            || !(1..=MAX_RANGES).contains(&nu)
        {
            return None;
        }
        let end = 64 + 8 * (ni + nu);
        let spans = bytes.get(64..end)?;
        for (i, p) in spans.chunks_exact(8).enumerate() {
            let s = Span {
                start: word(p),
                len: word(&p[4..]),
            };
            if (s.start | s.len) & 3 != 0
                || !arena.contains(s.start, s.len)
                || s.intersects(output)
                || m.ib
                    .iter()
                    .chain(m.uploads.iter())
                    .any(|o| o.len != 0 && o.intersects(s))
            {
                return None;
            }
            if i < ni {
                m.ib[i] = s
            } else {
                m.uploads[i - ni] = s
            }
        }
        // The indirect profile has three packed vertex arrays followed by
        // four other inputs and one dedicated array of VkDrawIndirectCommand.
        if m.indirect && !m.world
            && (nu != 8 || m.uploads[7].len != 48 || m.uploads[..3].iter().any(|s| s.len % 16 != 0))
        {
            return None;
        }
        // VKM6 reserves two distinct read-only primary command allocations.
        // Both are installed by the trusted compiler. No app chooses addresses.
        if m.paired {
            for ib in &m.ib[..2] {
                if ib.start % 4096 != 0 || ib.len > 4096
                    || m.uploads.iter().any(|u| u.len != 0 &&
                       (Span{start:ib.start,len:4096}).intersects(*u)) {return None;}
            }
        }
        if m.world {
            let kinds = [world::Kind::Vertices, world::Kind::Indices, world::Kind::Instances,
                world::Kind::Uniforms, world::Kind::Atlas, world::Kind::Draws];
            if nu != kinds.len()
                || (u64::from(m.uploads[0].len) == world::LARGE_VB)
                    != (u64::from(m.uploads[1].len) == world::LARGE_IB)
                || m.uploads.iter().zip(kinds).any(|(r,k)|
                !world::valid_span(k,u64::from(r.len)) || r.start & 4095 != 0) {
                return None;
            }
        }
        let mut prev = 0;
        let mut code = false;
        let mut cmds = 0u32;
        for p in bytes[end..].chunks_exact(8) {
            let a = word(p);
            if a <= prev || a % 4 != 0 || word(&p[4..]) == 0 {
                return None;
            }
            if (0xf110_0000..(if m.world {0xf114_0000} else {0xf112_0000})).contains(&a) {
                code = true
            } else if !arena.contains(a, 4) || m.writable(a, 4) || output.contains(a, 4) {
                return None;
            }
            for (i, s) in m.ib.iter().enumerate() {
                if s.start == a {
                    cmds |= 1 << i
                }
            }
            prev = a;
        }
        if !code || cmds != (1 << ni) - 1 {
            return None;
        }
        Some((m, &bytes[end..]))
    }
    // Readback pages directly alias the caller's own BGRA display target.
    // The rest of the allocation is compacted around that hole.
    pub fn backing(&self, addr: u32, target: Span, lease: Lease, pool: u32) -> (u32, u32) {
        if addr >= self.out {
            let delta = addr - self.out;
            if delta < target.len {
                return (target.start + delta, target.len - delta);
            }
            lease.translate(addr - BASE - target.len, pool)
        } else {
            let (pa, n) = lease.translate(addr - BASE, pool);
            (pa, n.min(self.out - addr))
        }
    }
    pub fn accepts(&self, address: u32, bytes: &[u8]) -> bool {
        if !self.writable(address, bytes.len() as u32) {
            return false;
        }
        if self.world {
            let kinds = [world::Kind::Vertices, world::Kind::Indices, world::Kind::Instances,
                world::Kind::Uniforms, world::Kind::Atlas, world::Kind::Draws];
            return self.uploads.iter().zip(kinds).find(|(r,_)| r.contains(address, bytes.len() as u32))
                .is_some_and(|(r,k)| world::payload_for_geometry(k,u64::from(r.len),(address-r.start) as usize,bytes,
                    u64::from(self.uploads[2].len),u64::from(self.uploads[0].len)==world::LARGE_VB).is_ok());
        }
        if !self.indirect || !self.uploads[7].contains(address, 1) {
            return true;
        }
        // No partial updates. Bound every draw to its signed vertex span,
        // one instance and no vertex/instance base offsets.
        address == self.uploads[7].start
            && bytes.len() == 48
            && bytes.chunks_exact(16).enumerate().all(|(i, cmd)| {
                let n = word(cmd);
                n % 3 == 0
                    && n <= self.uploads[i].len / 16
                    && word(&cmd[4..]) == 1
                    && word(&cmd[8..]) == 0
                    && word(&cmd[12..]) == 0
            })
    }
    pub fn is_world(&self) -> bool { self.world }
    pub fn writable(&self, a: u32, n: u32) -> bool {
        (a | n) & 3 == 0 && self.uploads.iter().any(|r| r.contains(a, n))
    }
}
// A free private slot contributes its scratch pages only. It never lends
// its page table, executable memory or a frozen game's live scratch.
#[derive(Clone, Copy)]
pub struct Lease {
    pub slots: u32,
    pub borrowed: u32,
    pub pool: u32,
}
impl Lease {
    pub fn plan(size: u32, live: &[u32; 8], available: u32) -> Option<Self> {
        if size == 0 || size > MAX || size & 4095 != 0 {
            return None;
        }
        let mut free = 0;
        let mut slots = 0;
        for (i, id) in live.iter().enumerate() {
            if *id == 0 && size - free > available {
                slots |= 1 << i;
                free += STRIDE.min(size - free);
            }
        }
        (size - free <= available).then_some(Self {
            slots,
            borrowed: free,
            pool: size - free,
        })
    }
    pub fn translate(&self, mut offset: u32, pool_pa: u32) -> (u32, u32) {
        if offset >= self.borrowed {
            return (
                pool_pa + (offset - self.borrowed),
                self.pool - (offset - self.borrowed),
            );
        }
        let mut slots = self.slots;
        while offset >= STRIDE {
            slots &= slots - 1;
            offset -= STRIDE;
        }
        (
            BASE + slots.trailing_zeros() * STRIDE + offset,
            STRIDE - offset,
        )
    }
}

pub fn slot_mask(pa: u32, size: u32) -> u32 {
    if pa < BASE || size == 0 || pa >= BASE + 8 * STRIDE || size > BASE + 8 * STRIDE - pa {
        return 0xff;
    }
    let first = (pa - BASE) / STRIDE;
    let end = (pa - BASE + size - 1) / STRIDE + 1;
    (1 << end) - (1 << first)
}
