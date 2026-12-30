//! Developer A610 full-screen pipeline. The local offline compiler signs a
//! specific replay layout, not an app identity. A valid program is portable
//! between clients; the client slot always determines the physical addresses.
use super::map;
extern "C" {
    fn package_sha256(data: *const u8, len: usize, digest: *mut u8);
    fn package_p256_verify(key: *const u8, digest: *const u8, signature: *const u8) -> i32;
}
fn word(p: &[u8]) -> u32 {
    u32::from_le_bytes([p[0], p[1], p[2], p[3]])
}

pub struct Program<'a> {
    pub tag: u32,
    data: &'a [u8],
}

impl<'a> Program<'a> {
    pub fn parse(blob: &'a [u8], key: &[u8; 65]) -> Option<Self> {
        if !(136..=65536).contains(&blob.len())
            || blob.len() % 8 != 0
            || &blob[..8] != b"VKS1A610"
            || word(&blob[8..]) != 1
            || word(&blob[12..]) as usize != blob.len() - 128
            || word(&blob[16..]) != 192
            || word(&blob[20..]) != 384
            || word(&blob[24..]) != 992
            || word(&blob[28..]) != map::PUSH
        {
            return None;
        }
        let (payload, signature) = blob.split_at(blob.len() - 64);
        let mut digest = [0u8; 32];
        unsafe {
            package_sha256(payload.as_ptr(), payload.len(), digest.as_mut_ptr());
            if package_p256_verify(key.as_ptr(), digest.as_ptr(), signature.as_ptr()) != 1 {
                return None;
            }
        }
        Self::layout(
            &payload[64..],
            u32::from_be_bytes(blob[32..36].try_into().ok()?),
        )
    }

    pub fn layout(data: &'a [u8], tag: u32) -> Option<Self> {
        let mut previous = 0;
        let mut parts = 0;
        let mut prefix = [0u32; 4];
        if data.len() % 8 != 0 {
            return None;
        }
        for pair in data.chunks_exact(8) {
            let (va, value) = (word(pair), word(&pair[4..]));
            if va <= previous || va & 3 != 0 || value == 0 {
                return None;
            }
            previous = va;
            match va {
                0xf110_0000..=0xf111_ffff => parts |= 1,
                0xf2c0_0000..=0xf2c0_bfff => parts |= 2,
                0xf2ca_0000 => parts |= 4,
                0xf2ca_0004..=0xf2ca_bfff => {
                    if (map::PUSH..map::PUSH + 64).contains(&va) {
                        return None;
                    }
                    if (map::PUSH - 16..map::PUSH).contains(&va) {
                        prefix[((va - (map::PUSH - 16)) / 4) as usize] = value;
                    }
                }
                _ => return None,
            }
        }
        if parts != 7 || prefix != [0x70b60013, 0x04384000, 0, 0] {
            return None;
        }
        Some(Self { tag, data })
    }

    pub fn install(&self, q: usize) {
        for pair in self.data.chunks_exact(8) {
            let va = word(pair);
            let pa = if va < map::DATA {
                map::code(q) + (va - 0xf110_0000)
            } else {
                va + map::data_offset(q)
            };
            super::dram_w32_raw(pa, word(&pair[4..]));
        }
        super::dsb_sy();
    }
}
