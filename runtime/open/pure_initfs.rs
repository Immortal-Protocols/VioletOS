//! Moto G Pure boot ramdisk, version 1. See tools/pure_initfs.py. One raw
//! LZMA1 stream, fixed lc=3, lp=0, pb=2, 64 MiB history and an end marker.
//! The output pages double as history. No stream-controlled table sizes.
//! Reference: Igor Pavlov, LZMA Specification (LZMA SDK).

extern crate alloc;
use alloc::vec;

type Result<T> = core::result::Result<T, &'static str>;

pub const MAGIC: &[u8; 4] = b"VLZ1";
const HEADER: usize = 44;
const DICTIONARY: u32 = 64 << 20;

pub struct Image<'a> {
    pub size: usize,
    pub sha256: &'a [u8],
    packed: &'a [u8],
}

impl<'a> Image<'a> {
    // The loader maps a whole window. Bytes after the declared stream do
    // not belong to it and must not be consumed, even on truncation.
    pub fn parse(window: &'a [u8]) -> Result<Self> {
        let header = window.get(..HEADER).ok_or("short VLZ1 header")?;
        if &header[..4] != MAGIC { return Err("unknown ramdisk format"); }
        let count = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
        let size = u32::from_le_bytes(header[8..12].try_into().unwrap()) as usize;
        if !(5..=(16 << 20) - HEADER).contains(&count) || !(1..=96 << 20).contains(&size) {
            return Err("invalid VLZ1 lengths");
        }
        let packed = window.get(HEADER..HEADER + count).ok_or("truncated VLZ1 payload")?;
        Ok(Self { size, sha256: &header[12..], packed })
    }

    // The caller verifies the digest against the existing base OS digest
    // calculation before publishing the uncompressed files.
    pub fn unpack(&self, output: &mut [u8]) -> Result<()> {
        if self.size != output.len() { return Err("wrong output length"); }
        decode(self.packed, output)?;
        if !output.starts_with(b"070701") { return Err("expected a newc archive"); }
        Ok(())
    }
}

struct Range<'a> {
    bytes: &'a [u8],
    span: u32,
    code: u32,
}

impl<'a> Range<'a> {
    fn new(bytes: &'a [u8]) -> Result<Self> {
        if bytes.len() < 5 || bytes[0] != 0 { return Err("bad range prefix"); }
        let code = u32::from_be_bytes(bytes[1..5].try_into().unwrap());
        if code == u32::MAX { return Err("bad range value"); }
        Ok(Self { bytes: &bytes[5..], span: u32::MAX, code })
    }

    #[inline(always)]
    fn normalize(&mut self) -> Result<()> {
        if self.span < (1 << 24) {
            let (&byte, rest) = self.bytes.split_first().ok_or("short LZMA stream")?;
            self.bytes = rest;
            self.span <<= 8;
            self.code = (self.code << 8) | u32::from(byte);
        }
        Ok(())
    }

    // Probabilities represent P(0) in 2048ths, initialized at 1/2.
    #[inline(always)]
    fn bit(&mut self, p: &mut u16) -> Result<usize> {
        let split = (self.span >> 11) * u32::from(*p);
        let one = self.code >= split;
        if one {
            self.span -= split;
            self.code -= split;
            *p -= *p >> 5;
        } else {
            self.span = split;
            *p += (2048 - *p) >> 5;
        }
        self.normalize()?;
        Ok(one as usize)
    }

    fn tree(&mut self, model: &mut [u16]) -> Result<usize> {
        let mut at = 1;
        while at < model.len() {
            at = 2 * at + self.bit(&mut model[at])?;
        }
        Ok(at - model.len())
    }

    fn reverse(&mut self, model: &mut [u16], bits: usize) -> Result<u32> {
        let (mut at, mut value) = (1, 0);
        for shift in 0..bits {
            let b = self.bit(&mut model[at])?;
            at = 2 * at + b;
            value |= (b as u32) << shift;
        }
        Ok(value)
    }

    fn distance(&mut self, slot: usize, low: &mut [[u16; 32]], align: &mut [u16; 16]) -> Result<u32> {
        if slot < 4 { return Ok(slot as u32); }
        let bits = slot / 2 - 1;
        let mut value = 2 + (slot as u32 & 1);
        if slot < 14 {
            return Ok((value << bits) | self.reverse(&mut low[slot - 4], bits)?);
        }
        for _ in 4..bits {
            self.span >>= 1;
            let one = self.code >= self.span;
            if one { self.code -= self.span; }
            if self.code >= self.span { return Err("bad direct bit"); }
            value = (value << 1) | one as u32;
            self.normalize()?;
        }
        Ok((value << 4) | self.reverse(align, 4)?)
    }

    fn length(&mut self, table: &mut [u16; 322], pos: usize) -> Result<usize> {
        if self.bit(&mut table[0])? == 0 {
            let i = 2 + 8 * pos;
            Ok(2 + self.tree(&mut table[i..i + 8])?)
        } else if self.bit(&mut table[1])? == 0 {
            let i = 34 + 8 * pos;
            Ok(10 + self.tree(&mut table[i..i + 8])?)
        } else {
            Ok(18 + self.tree(&mut table[66..])?)
        }
    }

    // After a match, use the last match distance as a predictor until the
    // first bit that differs. The rest use the ordinary literal tree.
    fn literal(&mut self, table: &mut [u16], mut prediction: Option<u8>) -> Result<u8> {
        let mut node = 1;
        for shift in (0..8).rev() {
            let expected = prediction.map(|b| usize::from((b >> shift) & 1));
            let base = expected.map_or(0, |b| (b + 1) * 256);
            let bit = self.bit(&mut table[base + node])?;
            if expected != Some(bit) { prediction = None; }
            node = node * 2 + bit;
        }
        Ok(node as u8)
    }
}

fn decode(bytes: &[u8], out: &mut [u8]) -> Result<()> {
    let mut r = Range::new(bytes)?;
    let mut literal = vec![1024u16; 8 * 768];
    let mut matched = [[1024; 4]; 12];
    let mut repeat = [[1024; 4]; 12];
    let mut long = [[1024; 4]; 12];
    let mut lengths = [[1024; 322]; 2];
    let mut slots = [[1024; 64]; 4];
    let mut low = [[1024; 32]; 10];
    let mut align = [1024; 16];
    let mut history = [1usize; 4]; // one-based copy distances
    let (mut state, mut end) = (0usize, 0usize);
    loop {
        let pos = end & 3;
        if r.bit(&mut matched[state][pos])? == 0 {
            if end == out.len() { return Err("unexpected literal"); }
            let prev = if end == 0 { 0 } else { out[end - 1] };
            let context = usize::from(prev >> 5) * 768;
            let predicted = if state < 7 { None } else { Some(out[end - history[0]]) };
            out[end] = r.literal(&mut literal[context..context + 768], predicted)?;
            state = match state { 0..=3 => 0, 4..=9 => state - 3, _ => state - 6 };
            end += 1;
            continue;
        }

        let rep = &mut repeat[state];
        let len;
        if r.bit(&mut rep[0])? == 0 {
            len = r.length(&mut lengths[0], pos)?;
            let slot = r.tree(&mut slots[(len - 2).min(3)])?;
            let offset = r.distance(slot, &mut low, &mut align)?;
            if offset == u32::MAX {
                return if end == out.len() && r.code == 0 && r.bytes.is_empty() {
                    Ok(())
                } else { Err("invalid LZMA end") };
            }
            if offset >= DICTIONARY { return Err("distance exceeds dictionary"); }
            history.rotate_right(1);
            history[0] = offset as usize + 1;
            state = if state < 7 { 7 } else { 10 };
        } else {
            let index = if r.bit(&mut rep[1])? == 0 { 0 }
                else if r.bit(&mut rep[2])? == 0 { 1 }
                else { 2 + r.bit(&mut rep[3])? };
            if index == 0 && r.bit(&mut long[state][pos])? == 0 {
                len = 1;
                state = if state < 7 { 9 } else { 11 };
            } else {
                history[..=index].rotate_right(1);
                len = r.length(&mut lengths[1], pos)?;
                state = if state < 7 { 8 } else { 11 };
            }
        }
        let distance = history[0];
        if distance > end || len > out.len() - end { return Err("invalid LZMA copy"); }
        // Matches can overlap. A distance of one repeats a single byte.
        for _ in 0..len {
            out[end] = out[end - distance];
            end += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // tools/pure_initfs.py pack(b"070701" + b"violet-boot " * 2500 + b"violet-boat")
    const SAMPLE: &[u8] = &[
        86, 76, 90, 49, 91, 0, 0, 0, 65, 117, 0, 0, 234, 74,
        53, 160, 70, 160, 197, 197, 193, 183, 184, 116, 51, 196, 101, 129,
        54, 15, 216, 86, 16, 252, 124, 129, 111, 112, 1, 244, 4, 8,
        91, 52, 0, 24, 13, 221, 4, 98, 122, 55, 16, 69, 13, 246,
        137, 22, 40, 139, 112, 54, 175, 252, 244, 17, 216, 200, 66, 254,
        236, 29, 76, 212, 90, 24, 173, 93, 126, 183, 218, 191, 50, 113,
        0, 140, 229, 139, 236, 170, 20, 46, 235, 159, 168, 197, 98, 14,
        130, 17, 109, 197, 62, 177, 153, 155, 244, 154, 228, 50, 50, 152,
        193, 191, 8, 191, 249, 115, 56, 93, 131, 101, 177, 210, 67, 199,
        127, 182, 175, 41, 255, 254, 171, 88, 0,
    ];

    #[test]
    fn decompress_python_vector_with_boot_padding() {
        let mut window = SAMPLE.to_vec();
        window.resize(4096, 0);
        let image = Image::parse(&window).unwrap();
        assert_eq!(image.sha256, &SAMPLE[12..44]);
        let mut dst = vec![0; image.size];
        image.unpack(&mut dst).unwrap();
        assert_eq!(&dst[..6], b"070701");
        assert_eq!(&dst[6..30006], b"violet-boot ".repeat(2500));
        assert_eq!(&dst[30006..], b"violet-boat");
    }

    #[test]
    fn header_limits_precede_allocation() {
        for n in 0..SAMPLE.len() {
            assert!(Image::parse(&SAMPLE[..n]).is_err());
        }
        for (offset, value) in [(0, 0u32), (4, 0), (4, u32::MAX), (8, 0), (8, (96 << 20) + 1)] {
            let mut data = SAMPLE.to_vec();
            data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert!(Image::parse(&data).is_err());
        }
    }

    #[test]
    fn require_exact_stream_and_output_size() {
        let image = Image::parse(SAMPLE).unwrap();
        let mut dst = vec![0; image.size];
        for n in 0..image.packed.len() {
            assert!(decode(&image.packed[..n], &mut dst).is_err());
        }
        let mut stream = image.packed.to_vec();
        stream.push(0);
        assert!(decode(&stream, &mut dst).is_err());
        assert!(decode(image.packed, &mut dst[..image.size - 1]).is_err());
        dst.push(0);
        assert!(decode(image.packed, &mut dst).is_err());
        assert!(image.unpack(&mut dst).is_err());
    }

    #[test]
    fn invalid_range_prefix_and_history_are_rejected() {
        let mut out = [0; 32];
        assert!(decode(&[1, 0, 0, 0, 0], &mut out).is_err());
        assert!(decode(&[0, 255, 255, 255, 255], &mut out).is_err());
        // An initial short repetition has no previous byte to copy.
        let mut stream = [0; 12];
        stream[1] = 0xc0;
        assert_eq!(decode(&stream, &mut out), Err("invalid LZMA copy"));
    }
}
