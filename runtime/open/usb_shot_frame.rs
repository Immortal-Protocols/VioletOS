//! Developer USB screenshots retain one frame across the strip transfer.
//! The caller owns USB access/protected-screen checks on every request.
use alloc::vec::Vec;
const MAX_PIXELS: usize = 720 * 1600;
const TTL_NS: u64 = 60_000_000_000;
#[derive(Default)]
pub struct Frame {
    pixels: Vec<u16>,
    scale: usize,
    width: usize,
    height: usize,
    captured: u64,
}
impl Frame {
    /// Called synchronously while Runtime owns presentation/flip scheduling.
    pub fn capture(&mut self, width: usize, height: usize, scale: usize, now: u64, mut pixel: impl FnMut(usize, usize) -> u32) -> bool {
        let Some(count) = width.checked_mul(height).filter(|n| *n > 0 && *n <= MAX_PIXELS) else { self.clear(); return false };
        if !(1..=8).contains(&scale) { self.clear(); return false }
        self.pixels.clear();
        if self.pixels.try_reserve_exact(count).is_err() { self.clear(); return false }
        for y in 0..height {
            for x in 0..width {
                let p = pixel(x * scale, y * scale);
                self.pixels.push(((((p >> 19) & 0x1f) << 11) | (((p >> 10) & 0x3f) << 5) | ((p >> 3) & 0x1f)) as u16);
            }
        }
        self.width = width; self.height = height; self.scale = scale; self.captured = now;
        true
    }
    pub fn rows(&self, width: usize, height: usize, scale: usize, first: usize, last: usize, now: u64) -> Option<&[u16]> {
        if self.scale != scale || self.width != width || self.height != height || first > last || last > height || now.saturating_sub(self.captured) > TTL_NS { return None }
        self.pixels.get(first.checked_mul(width)?..last.checked_mul(width)?)
    }
    pub fn clear(&mut self) { self.pixels.clear(); self.scale = 0; }
}
#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    #[test]
    fn strips_share_one_frame_even_when_source_changes() {
        let mut f=Frame::default(); let mut reads=0;
        assert!(f.capture(4,4,2,1,|x,y|{ reads+=1; if x<4 && y<4 { 0xffff0000 } else { 0xff00ff00 } }));
        assert_eq!(reads,16);
        assert_eq!(f.rows(4,4,2,0,2,2).unwrap(), &[0xf800,0xf800,0x07e0,0x07e0,0xf800,0xf800,0x07e0,0x07e0]);
        assert_eq!(f.rows(4,4,2,2,4,3).unwrap(), &[0x07e0;8]);
        assert!(f.capture(4,4,2,4,|_,_|0xff0000ff));
        assert_eq!(f.rows(4,4,2,0,4,5).unwrap(), &[0x001f;16]);
    }
    #[test]
    fn rejects_expired_mismatched_or_unbounded_transfers() {
        let mut f=Frame::default();
        assert!(f.capture(4,4,2,1,|_,_|0));
        assert!(f.rows(4,4,3,0,1,2).is_none());
        assert!(f.rows(4,4,2,0,5,2).is_none());
        assert!(f.rows(4,4,2,0,1,TTL_NS+2).is_none());
        assert!(!f.capture(usize::MAX,2,2,3,|_,_|panic!("bounded")));
        assert!(f.rows(4,4,2,0,1,4).is_none());
    }
}
