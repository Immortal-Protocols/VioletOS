//! Lightweight, zero-dependency pure-Rust image decoding (PNG, baseline &
//! progressive JPEG, GIF first frame, BMP) with strict pre-allocation security
//! caps, area downscaling for 720px mobile screens, clipped alpha-blending
//! Canvas blit, and a bounded 8 MiB LRU decoded-image cache.
use std::rc::Rc;

use violet::canvas::mix_w;
use violet::{Canvas, Rect};

/// Hard security & memory bounds checked BEFORE any pixel allocation.
pub const MAX_IMAGE_DIM: u32 = 2048;
pub const MAX_IMAGE_PIXELS: u64 = 4_000_000;
pub const MAX_INPUT_BYTES: usize = 4 << 20;
pub const MAX_DISPLAY_WIDTH: u32 = 720;
pub const MAX_CACHE_BYTES: usize = 8 << 20;

#[derive(Clone, Debug)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    /// `0xAARRGGBB` pixels matching `violet::Canvas::px`.
    pub pixels: Vec<u32>,
}

impl DecodedImage {
    pub fn byte_size(&self) -> usize {
        self.pixels.len() * 4
    }
}

/// Bounded LRU cache of decoded images (default 8 MiB budget).
pub struct ImageCache {
    entries: Vec<(String, Rc<DecodedImage>)>,
    total_bytes: usize,
    max_bytes: usize,
}

impl ImageCache {
    pub fn new(max_bytes: usize) -> Self {
        Self { entries: Vec::new(), total_bytes: 0, max_bytes }
    }

    #[allow(dead_code)]
    pub fn get(&mut self, key: &str) -> Option<Rc<DecodedImage>> {
        let idx = self.entries.iter().position(|(k, _)| k == key)?;
        let entry = self.entries.remove(idx);
        let img = entry.1.clone();
        self.entries.push(entry);
        Some(img)
    }

    pub fn peek(&self, key: &str) -> Option<&DecodedImage> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, img)| img.as_ref())
    }

    pub fn insert(&mut self, key: String, img: Rc<DecodedImage>) {
        let bytes = img.byte_size();
        if bytes > self.max_bytes {
            return;
        }
        if let Some(idx) = self.entries.iter().position(|(k, _)| k == &key) {
            let old = self.entries.remove(idx);
            self.total_bytes = self.total_bytes.saturating_sub(old.1.byte_size());
        }
        while self.total_bytes + bytes > self.max_bytes && !self.entries.is_empty() {
            let old = self.entries.remove(0);
            self.total_bytes = self.total_bytes.saturating_sub(old.1.byte_size());
        }
        self.total_bytes += bytes;
        self.entries.push((key, img));
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.total_bytes = 0;
    }

    #[allow(dead_code)]
    pub fn bytes(&self) -> usize {
        self.total_bytes
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

impl Default for ImageCache {
    fn default() -> Self {
        Self::new(MAX_CACHE_BYTES)
    }
}

fn check_dims(w: u32, h: u32) -> Option<(usize, usize)> {
    if w == 0 || h == 0 || w > MAX_IMAGE_DIM || h > MAX_IMAGE_DIM {
        return None;
    }
    if (w as u64) * (h as u64) > MAX_IMAGE_PIXELS {
        return None;
    }
    Some((w as usize, h as usize))
}

/// Decode a PNG, JPEG, GIF, or BMP byte slice into `0xAARRGGBB` pixels,
/// rejecting oversized dimensions before allocating and downscaling to `max_w.min(720)`.
pub fn decode(bytes: &[u8], max_w: u32) -> Option<DecodedImage> {
    if bytes.len() < 8 || bytes.len() > MAX_INPUT_BYTES {
        return None;
    }
    let img = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        decode_png(bytes)?
    } else if bytes.len() >= 2 && bytes[0] == 0xff && bytes[1] == 0xd8 {
        decode_jpeg(bytes)?
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        decode_gif(bytes)?
    } else if bytes.starts_with(b"BM") {
        decode_bmp(bytes)?
    } else {
        return None;
    };
    let cap_w = max_w.clamp(1, MAX_DISPLAY_WIDTH);
    if img.width > cap_w {
        Some(downscale_area(&img, cap_w))
    } else {
        Some(img)
    }
}

/// Box-filter area downscale preserving aspect ratio and alpha.
fn downscale_area(src: &DecodedImage, new_w: u32) -> DecodedImage {
    let sw = src.width as usize;
    let sh = src.height as usize;
    let dw = new_w.max(1) as usize;
    let dh = ((src.height as u64 * new_w as u64) / src.width.max(1) as u64).max(1) as usize;
    let mut out = vec![0u32; dw * dh];
    for dy in 0..dh {
        let sy0 = dy * sh / dh;
        let sy1 = ((dy + 1) * sh / dh).max(sy0 + 1).min(sh);
        for dx in 0..dw {
            let sx0 = dx * sw / dw;
            let sx1 = ((dx + 1) * sw / dw).max(sx0 + 1).min(sw);
            let mut sa = 0u32;
            let mut sr = 0u32;
            let mut sg = 0u32;
            let mut sb = 0u32;
            let mut count = 0u32;
            for sy in sy0..sy1 {
                let row = sy * sw;
                for sx in sx0..sx1 {
                    let px = src.pixels[row + sx];
                    sa += px >> 24;
                    sr += (px >> 16) & 0xff;
                    sg += (px >> 8) & 0xff;
                    sb += px & 0xff;
                    count += 1;
                }
            }
            let c = count.max(1);
            out[dy * dw + dx] = ((sa / c) << 24) | ((sr / c) << 16) | ((sg / c) << 8) | (sb / c);
        }
    }
    DecodedImage { width: dw as u32, height: dh as u32, pixels: out }
}

/// Fast clipped alpha-blending blit of `img` into `dst` on `c`.
pub fn blit(c: &mut Canvas, img: &DecodedImage, dst: Rect) {
    if img.width == 0 || img.height == 0 || dst.is_empty() {
        return;
    }
    let vis = dst.intersect(c.clip());
    if vis.is_empty() {
        return;
    }
    let dw = dst.width() as u64;
    let dh = dst.height() as u64;
    let sw = img.width as usize;
    let sh = img.height as usize;
    let cw = c.w;
    for y in vis.y0..vis.y1 {
        let sy = (((y - dst.y0) as u64 * sh as u64) / dh).min(sh as u64 - 1) as usize;
        let src_row = &img.pixels[sy * sw..(sy + 1) * sw];
        let dst_row_start = y as usize * cw;
        for x in vis.x0..vis.x1 {
            let sx = (((x - dst.x0) as u64 * sw as u64) / dw).min(sw as u64 - 1) as usize;
            let sp = src_row[sx];
            let a = sp >> 24;
            let di = dst_row_start + x as usize;
            match a {
                0 => {}
                255 => c.px[di] = sp,
                a => {
                    let w = (a * 256) / 255;
                    c.px[di] = mix_w(c.px[di], sp | 0xff00_0000, w);
                }
            }
        }
    }
}

/// Fast opaque blit with a zero-divide 2× exact integer upscale path (for 360×636 -> 720×1272 JPEG frames).
pub fn blit_opaque(c: &mut Canvas, img: &DecodedImage, dst: Rect) {
    if img.width == 0 || img.height == 0 || dst.is_empty() {
        return;
    }
    let vis = dst.intersect(c.clip());
    if vis.is_empty() {
        return;
    }
    let sw = img.width as usize;
    let sh = img.height as usize;
    let cw = c.w;
    if dst.width() == (sw * 2) as i32
        && dst.height() == (sh * 2) as i32
        && vis.x0 == dst.x0
        && vis.x1 == dst.x1
    {
        for y in vis.y0..vis.y1 {
            let sy = ((y - dst.y0) as usize >> 1).min(sh - 1);
            let src_row = &img.pixels[sy * sw..(sy + 1) * sw];
            let dst_row = &mut c.px[y as usize * cw + vis.x0 as usize..y as usize * cw + vis.x1 as usize];
            for (i, &sp) in src_row.iter().enumerate() {
                let dx = i * 2;
                dst_row[dx] = sp;
                dst_row[dx + 1] = sp;
            }
        }
        return;
    }
    blit(c, img, dst);
}

// ---------------------------------------------------------------------------
// PNG Decoder (using violet::http::inflate_zlib_with_limit)
// ---------------------------------------------------------------------------

fn read_be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a, b, c) = (a as i32, b as i32, c as i32);
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

fn decode_png(bytes: &[u8]) -> Option<DecodedImage> {
    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut got_ihdr = false;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();

    while pos + 12 <= bytes.len() {
        let len = read_be32(&bytes[pos..pos + 4]) as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start.checked_add(len)?;
        let next_pos = data_end.checked_add(4)?;
        if next_pos > bytes.len() {
            break;
        }
        let data = &bytes[data_start..data_end];
        match kind {
            b"IHDR" => {
                if data.len() != 13 {
                    return None;
                }
                width = read_be32(&data[0..4]);
                height = read_be32(&data[4..8]);
                check_dims(width, height)?;
                bit_depth = data[8];
                color_type = data[9];
                if data[10] != 0 || data[11] != 0 || data[12] > 1 {
                    return None;
                }
                interlace = data[12];
                got_ihdr = true;
            }
            b"PLTE" => {
                if data.len() % 3 != 0 || data.len() > 768 {
                    return None;
                }
                palette = data.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            }
            b"tRNS" => {
                trns = data.to_vec();
            }
            b"IDAT" => {
                if idat.len().saturating_add(data.len()) > MAX_INPUT_BYTES {
                    return None;
                }
                idat.extend_from_slice(data);
            }
            b"IEND" => break,
            _ => {}
        }
        pos = next_pos;
    }
    if !got_ihdr || idat.is_empty() {
        return None;
    }

    let channels: usize = match color_type {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    let valid_depth = match color_type {
        0 => matches!(bit_depth, 1 | 2 | 4 | 8 | 16),
        2 | 4 | 6 => matches!(bit_depth, 8 | 16),
        3 => matches!(bit_depth, 1 | 2 | 4 | 8),
        _ => false,
    };
    if !valid_depth {
        return None;
    }

    let (w, h) = check_dims(width, height)?;
    let bpp = (channels * bit_depth as usize).div_ceil(8).max(1);
    let max_raw = (w * h).saturating_mul(bpp).saturating_add(h * 8).saturating_add(1024).min(36 << 20);
    let raw = violet::http::inflate_zlib_with_limit(&idat, max_raw).ok()?;

    let mut pixels = vec![0u32; w * h];
    let decode_pass = |raw: &[u8], offset: &mut usize, pw: usize, ph: usize, x0: usize, y0: usize, xstep: usize, ystep: usize, pixels: &mut [u32]| -> Option<()> {
        if pw == 0 || ph == 0 {
            return Some(());
        }
        let row_bytes = (pw * channels * bit_depth as usize).div_ceil(8);
        let mut prev = vec![0u8; row_bytes];
        let mut curr = vec![0u8; row_bytes];
        for py in 0..ph {
            if *offset + 1 + row_bytes > raw.len() {
                return None;
            }
            let filter = raw[*offset];
            *offset += 1;
            curr.copy_from_slice(&raw[*offset..*offset + row_bytes]);
            *offset += row_bytes;
            match filter {
                0 => {}
                1 => {
                    for i in bpp..row_bytes {
                        curr[i] = curr[i].wrapping_add(curr[i - bpp]);
                    }
                }
                2 => {
                    for i in 0..row_bytes {
                        curr[i] = curr[i].wrapping_add(prev[i]);
                    }
                }
                3 => {
                    for i in 0..row_bytes {
                        let a = if i >= bpp { curr[i - bpp] as u16 } else { 0 };
                        let b = prev[i] as u16;
                        curr[i] = curr[i].wrapping_add(((a + b) >> 1) as u8);
                    }
                }
                4 => {
                    for i in 0..row_bytes {
                        let a = if i >= bpp { curr[i - bpp] } else { 0 };
                        let b = prev[i];
                        let c = if i >= bpp { prev[i - bpp] } else { 0 };
                        curr[i] = curr[i].wrapping_add(paeth(a, b, c));
                    }
                }
                _ => return None,
            }
            let dy = y0 + py * ystep;
            let row_off = dy * w;
            for px in 0..pw {
                let dx = x0 + px * xstep;
                let argb = png_sample_to_argb(&curr, px, bit_depth, color_type, &palette, &trns)?;
                pixels[row_off + dx] = argb;
            }
            std::mem::swap(&mut prev, &mut curr);
        }
        Some(())
    };

    let mut offset = 0usize;
    if interlace == 0 {
        decode_pass(&raw, &mut offset, w, h, 0, 0, 1, 1, &mut pixels)?;
    } else {
        const PASSES: [(usize, usize, usize, usize); 7] = [
            (0, 0, 8, 8),
            (4, 0, 8, 8),
            (0, 4, 4, 8),
            (2, 0, 4, 4),
            (0, 2, 2, 4),
            (1, 0, 2, 2),
            (0, 1, 1, 2),
        ];
        for (x0, y0, xs, ys) in PASSES {
            let pw = if w > x0 { (w - x0).div_ceil(xs) } else { 0 };
            let ph = if h > y0 { (h - y0).div_ceil(ys) } else { 0 };
            decode_pass(&raw, &mut offset, pw, ph, x0, y0, xs, ys, &mut pixels)?;
        }
    }

    Some(DecodedImage { width, height, pixels })
}

#[inline]
fn png_sub_byte(row: &[u8], px: usize, bit_depth: u8) -> u8 {
    let shift = 8 - bit_depth as usize;
    let bit_pos = px * bit_depth as usize;
    let byte = row[bit_pos / 8];
    let in_byte = bit_pos % 8;
    let mask = (1u16 << bit_depth) as u8 - 1;
    (byte >> (shift - in_byte)) & mask
}

#[inline]
fn png_sample_to_argb(row: &[u8], px: usize, bit_depth: u8, color_type: u8, palette: &[[u8; 3]], trns: &[u8]) -> Option<u32> {
    let argb = |a: u8, r: u8, g: u8, b: u8| ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
    match color_type {
        0 => {
            let (raw_v, g) = match bit_depth {
                1 => {
                    let v = png_sub_byte(row, px, 1);
                    (v as u16, v * 255)
                }
                2 => {
                    let v = png_sub_byte(row, px, 2);
                    (v as u16, v * 85)
                }
                4 => {
                    let v = png_sub_byte(row, px, 4);
                    (v as u16, v * 17)
                }
                8 => (row[px] as u16, row[px]),
                16 => {
                    let v = u16::from_be_bytes([row[px * 2], row[px * 2 + 1]]);
                    (v, (v >> 8) as u8)
                }
                _ => return None,
            };
            let a = if trns.len() >= 2 && u16::from_be_bytes([trns[0], trns[1]]) == raw_v { 0 } else { 255 };
            Some(argb(a, g, g, g))
        }
        2 => {
            if bit_depth == 8 {
                let i = px * 3;
                let (r, g, b) = (row[i], row[i + 1], row[i + 2]);
                let a = if trns.len() >= 6 && trns[1] == r && trns[3] == g && trns[5] == b { 0 } else { 255 };
                Some(argb(a, r, g, b))
            } else {
                let i = px * 6;
                let (r, g, b) = (row[i], row[i + 2], row[i + 4]);
                let a = if trns.len() >= 6 && row[i..i + 6] == trns[0..6] { 0 } else { 255 };
                Some(argb(a, r, g, b))
            }
        }
        3 => {
            let idx = if bit_depth == 8 { row[px] as usize } else { png_sub_byte(row, px, bit_depth) as usize };
            let [r, g, b] = *palette.get(idx)?;
            let a = trns.get(idx).copied().unwrap_or(255);
            Some(argb(a, r, g, b))
        }
        4 => {
            if bit_depth == 8 {
                let (g, a) = (row[px * 2], row[px * 2 + 1]);
                Some(argb(a, g, g, g))
            } else {
                let (g, a) = (row[px * 4], row[px * 4 + 2]);
                Some(argb(a, g, g, g))
            }
        }
        6 => {
            if bit_depth == 8 {
                let i = px * 4;
                Some(argb(row[i + 3], row[i], row[i + 1], row[i + 2]))
            } else {
                let i = px * 8;
                Some(argb(row[i + 6], row[i], row[i + 2], row[i + 4]))
            }
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// GIF Decoder (GIF87a / GIF89a first frame, LZW + transparency + interlace)
// ---------------------------------------------------------------------------

fn decode_gif(bytes: &[u8]) -> Option<DecodedImage> {
    if bytes.len() < 14 {
        return None;
    }
    let width = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
    let height = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
    let (w, h) = check_dims(width, height)?;
    let packed = bytes[10];
    let mut pos = 13usize;

    let gct = if packed & 0x80 != 0 {
        let size = 1usize << ((packed & 0x07) + 1);
        if pos + size * 3 > bytes.len() {
            return None;
        }
        let tbl: Vec<[u8; 3]> = bytes[pos..pos + size * 3].chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
        pos += size * 3;
        tbl
    } else {
        Vec::new()
    };

    let mut transparent_idx: Option<u8> = None;

    while pos < bytes.len() {
        match bytes[pos] {
            0x21 => {
                // Extension block
                if pos + 2 >= bytes.len() {
                    return None;
                }
                let label = bytes[pos + 1];
                pos += 2;
                if label == 0xf9 && pos + 5 < bytes.len() && bytes[pos] == 4 {
                    let flags = bytes[pos + 1];
                    transparent_idx = if flags & 1 != 0 { Some(bytes[pos + 4]) } else { None };
                }
                while pos < bytes.len() {
                    let sub = bytes[pos] as usize;
                    pos += 1;
                    if sub == 0 {
                        break;
                    }
                    pos = pos.checked_add(sub)?;
                }
            }
            0x2c => {
                // Image descriptor (first frame)
                if pos + 10 > bytes.len() {
                    return None;
                }
                let left = u16::from_le_bytes([bytes[pos + 1], bytes[pos + 2]]) as usize;
                let top = u16::from_le_bytes([bytes[pos + 3], bytes[pos + 4]]) as usize;
                let iw = u16::from_le_bytes([bytes[pos + 5], bytes[pos + 6]]) as usize;
                let ih = u16::from_le_bytes([bytes[pos + 7], bytes[pos + 8]]) as usize;
                let ipacked = bytes[pos + 9];
                let interlaced = ipacked & 0x40 != 0;
                pos += 10;
                let lct = if ipacked & 0x80 != 0 {
                    let size = 1usize << ((ipacked & 0x07) + 1);
                    if pos + size * 3 > bytes.len() {
                        return None;
                    }
                    let tbl: Vec<[u8; 3]> = bytes[pos..pos + size * 3].chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
                    pos += size * 3;
                    Some(tbl)
                } else {
                    None
                };
                let pal = lct.as_deref().unwrap_or(&gct);
                if pal.is_empty() || pos >= bytes.len() {
                    return None;
                }
                let min_code_size = bytes[pos];
                pos += 1;
                if min_code_size < 2 || min_code_size > 11 {
                    return None;
                }
                let mut lzw_data = Vec::new();
                while pos < bytes.len() {
                    let sub = bytes[pos] as usize;
                    pos += 1;
                    if sub == 0 {
                        break;
                    }
                    if pos + sub > bytes.len() || lzw_data.len() + sub > MAX_INPUT_BYTES {
                        return None;
                    }
                    lzw_data.extend_from_slice(&bytes[pos..pos + sub]);
                    pos += sub;
                }
                let need = iw.checked_mul(ih)?;
                if need as u64 > MAX_IMAGE_PIXELS {
                    return None;
                }
                let indices = gif_lzw_decode(&lzw_data, min_code_size, need)?;
                let mut pixels = vec![0u32; w * h];
                let mut src_row = 0usize;
                let write_row = |src_row: usize, iy: usize, indices: &[u8], pixels: &mut [u32]| {
                    let dy = top + iy;
                    if dy >= h {
                        return;
                    }
                    for ix in 0..iw {
                        let dx = left + ix;
                        if dx >= w {
                            continue;
                        }
                        let idx = indices[src_row * iw + ix];
                        if Some(idx) == transparent_idx {
                            continue;
                        }
                        if let Some(&[r, g, b]) = pal.get(idx as usize) {
                            pixels[dy * w + dx] = 0xff00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
                        }
                    }
                };
                if !interlaced {
                    for iy in 0..ih {
                        if src_row * iw + iw > indices.len() {
                            break;
                        }
                        write_row(src_row, iy, &indices, &mut pixels);
                        src_row += 1;
                    }
                } else {
                    for (start, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
                        let mut iy = start;
                        while iy < ih && src_row * iw + iw <= indices.len() {
                            write_row(src_row, iy, &indices, &mut pixels);
                            src_row += 1;
                            iy += step;
                        }
                    }
                }
                return Some(DecodedImage { width, height, pixels });
            }
            0x3b => break,
            _ => return None,
        }
    }
    None
}

fn gif_lzw_decode(data: &[u8], min_code_size: u8, max_pixels: usize) -> Option<Vec<u8>> {
    let clear = 1u16 << min_code_size;
    let eoi = clear + 1;
    let mut code_size = (min_code_size + 1) as u32;
    let mut next_code = eoi + 1;

    let mut prefix = [0u16; 4096];
    let mut suffix = [0u8; 4096];
    for i in 0..clear as usize {
        suffix[i] = i as u8;
    }

    let mut out = Vec::with_capacity(max_pixels.min(65536));
    let mut bit_buf = 0u32;
    let mut bit_count = 0u32;
    let mut byte_idx = 0usize;
    let mut prev_code: Option<u16> = None;
    let mut stack = Vec::with_capacity(64);

    while out.len() < max_pixels {
        while bit_count < code_size && byte_idx < data.len() {
            bit_buf |= (data[byte_idx] as u32) << bit_count;
            bit_count += 8;
            byte_idx += 1;
        }
        if bit_count < code_size {
            break;
        }
        let code = (bit_buf & ((1u32 << code_size) - 1)) as u16;
        bit_buf >>= code_size;
        bit_count -= code_size;

        if code == clear {
            code_size = (min_code_size + 1) as u32;
            next_code = eoi + 1;
            prev_code = None;
            continue;
        }
        if code == eoi {
            break;
        }
        let first_byte = if code < next_code {
            stack.clear();
            let mut c = code;
            let mut guard = 0usize;
            while c >= clear {
                stack.push(suffix[c as usize]);
                c = prefix[c as usize];
                guard += 1;
                if guard > 4096 {
                    return None;
                }
            }
            let first = c as u8;
            stack.push(first);
            for &b in stack.iter().rev() {
                if out.len() < max_pixels {
                    out.push(b);
                }
            }
            first
        } else if code == next_code
            && let Some(prev) = prev_code
        {
            stack.clear();
            let mut c = prev;
            let mut guard = 0usize;
            while c >= clear {
                stack.push(suffix[c as usize]);
                c = prefix[c as usize];
                guard += 1;
                if guard > 4096 {
                    return None;
                }
            }
            let first = c as u8;
            stack.push(first);
            for &b in stack.iter().rev() {
                if out.len() < max_pixels {
                    out.push(b);
                }
            }
            if out.len() < max_pixels {
                out.push(first);
            }
            first
        } else {
            return None;
        };

        if let Some(prev) = prev_code
            && (next_code as usize) < 4096
        {
            prefix[next_code as usize] = prev;
            suffix[next_code as usize] = first_byte;
            next_code += 1;
            if next_code == (1u16 << code_size) && code_size < 12 {
                code_size += 1;
            }
        }
        prev_code = Some(code);
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// BMP Decoder (24-bit and 32-bit uncompressed DIB)
// ---------------------------------------------------------------------------

fn decode_bmp(bytes: &[u8]) -> Option<DecodedImage> {
    if bytes.len() < 54 {
        return None;
    }
    let data_off = u32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]) as usize;
    let width = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]);
    let raw_h = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]);
    let bpp = u16::from_le_bytes([bytes[28], bytes[29]]);
    let comp = u32::from_le_bytes([bytes[30], bytes[31], bytes[32], bytes[33]]);
    if width <= 0 || raw_h == 0 || (bpp != 24 && bpp != 32) || comp != 0 {
        return None;
    }
    let top_down = raw_h < 0;
    let height = raw_h.unsigned_abs();
    let (w, h) = check_dims(width as u32, height)?;
    let bytes_pp = (bpp / 8) as usize;
    let stride = (w * bytes_pp).div_ceil(4) * 4;
    if data_off + stride * h > bytes.len() {
        return None;
    }
    let mut pixels = vec![0u32; w * h];
    for y in 0..h {
        let sy = if top_down { y } else { h - 1 - y };
        let row = &bytes[data_off + sy * stride..data_off + (sy + 1) * stride];
        for x in 0..w {
            let b = row[x * bytes_pp];
            let g = row[x * bytes_pp + 1];
            let r = row[x * bytes_pp + 2];
            let a = if bytes_pp == 4 { row[x * bytes_pp + 3] } else { 255 };
            pixels[y * w + x] = ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
        }
    }
    Some(DecodedImage { width: width as u32, height, pixels })
}

// ---------------------------------------------------------------------------
// JPEG Decoder (Baseline SOF0/SOF1 + Progressive SOF2, Huffman + IDCT + YCbCr)
// ---------------------------------------------------------------------------

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54,
    47, 55, 62, 63,
];

const HUFF_FAST_BITS: u8 = 9;
const HUFF_FAST_SIZE: usize = 1 << HUFF_FAST_BITS;

#[derive(Clone)]
struct HuffTable {
    fast: [(u8, u8); HUFF_FAST_SIZE], // (symbol, bit_len); bit_len == 0 => slow path (>9 bits)
    min_code: [i32; 17],
    max_code: [i32; 17],
    val_ptr: [usize; 17],
    symbols: Vec<u8>,
}

impl HuffTable {
    fn build(counts: &[u8; 16], symbols: Vec<u8>) -> Option<Self> {
        let mut t = HuffTable {
            fast: [(0, 0); HUFF_FAST_SIZE],
            min_code: [0; 17],
            max_code: [-1; 17],
            val_ptr: [0; 17],
            symbols,
        };
        let mut code = 0i32;
        let mut idx = 0usize;
        for bits in 1..=16 {
            let c = counts[bits - 1] as usize;
            t.min_code[bits] = code;
            t.val_ptr[bits] = idx;
            if c > 0 {
                t.max_code[bits] = code + c as i32 - 1;
                if bits <= HUFF_FAST_BITS as usize {
                    let shift = HUFF_FAST_BITS as usize - bits;
                    let span = 1usize << shift;
                    for k in 0..c {
                        let sym = *t.symbols.get(idx + k)?;
                        let base = ((code + k as i32) as usize) << shift;
                        if base.saturating_add(span) > HUFF_FAST_SIZE {
                            return None;
                        }
                        for entry in &mut t.fast[base..base + span] {
                            *entry = (sym, bits as u8);
                        }
                    }
                }
                code += c as i32;
                idx += c;
            }
            code <<= 1;
        }
        if idx > t.symbols.len() {
            return None;
        }
        Some(t)
    }
}

#[derive(Clone, Default)]
struct JpegComp {
    id: u8,
    h_samp: usize,
    v_samp: usize,
    qt_id: usize,
    dc_id: usize,
    ac_id: usize,
    dc_pred: i32,
    blocks_w: usize,
    blocks_h: usize,
    coeffs: Vec<[i16; 64]>,
}

struct JpegBits<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u64,
    bits: u8,
    eof: bool,
}

impl<'a> JpegBits<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        Self { data, pos, buf: 0, bits: 0, eof: false }
    }

    #[inline(always)]
    fn fill(&mut self) {
        while self.bits <= 56 {
            if self.pos >= self.data.len() {
                self.eof = true;
                self.buf <<= 8;
                self.bits += 8;
                continue;
            }
            let b = self.data[self.pos];
            self.pos += 1;
            if b == 0xff {
                if self.pos < self.data.len() {
                    let next = self.data[self.pos];
                    if next == 0x00 {
                        self.pos += 1;
                    } else {
                        self.pos -= 1;
                        self.eof = true;
                        self.buf <<= 8;
                        self.bits += 8;
                        continue;
                    }
                }
            }
            self.buf = (self.buf << 8) | b as u64;
            self.bits += 8;
        }
    }

    #[inline(always)]
    fn get_bit(&mut self) -> u32 {
        if self.bits == 0 {
            self.fill();
        }
        self.bits -= 1;
        ((self.buf >> self.bits) & 1) as u32
    }

    #[inline(always)]
    fn get_bits(&mut self, n: u8) -> u32 {
        if n == 0 || n > 16 {
            return 0;
        }
        if self.bits < n {
            self.fill();
        }
        self.bits -= n;
        ((self.buf >> self.bits) & ((1u64 << n) - 1)) as u32
    }

    #[inline(always)]
    fn decode_huff(&mut self, tbl: &HuffTable) -> Option<u8> {
        if self.bits < 16 {
            self.fill();
        }
        let peek = ((self.buf >> (self.bits - HUFF_FAST_BITS)) & ((HUFF_FAST_SIZE - 1) as u64)) as usize;
        let (sym, len) = tbl.fast[peek];
        if len != 0 {
            self.bits -= len;
            return Some(sym);
        }
        // Slow path for 10..=16 bit codes.
        let mut code = peek as i32;
        self.bits -= HUFF_FAST_BITS;
        for bit_len in (HUFF_FAST_BITS as usize + 1)..=16 {
            code = (code << 1) | self.get_bit() as i32;
            if code <= tbl.max_code[bit_len] {
                let idx = tbl.val_ptr[bit_len] + (code - tbl.min_code[bit_len]) as usize;
                return tbl.symbols.get(idx).copied();
            }
        }
        None
    }

    #[inline(always)]
    fn receive_extend(&mut self, n: u8) -> i32 {
        if n == 0 || n > 16 {
            return 0;
        }
        let v = self.get_bits(n) as i32;
        let vt = 1i32 << (n - 1);
        if v < vt { v - ((1 << n) - 1) } else { v }
    }

    fn align_restart(&mut self) {
        self.buf = 0;
        self.bits = 0;
        self.eof = false;
        while self.pos + 1 < self.data.len() {
            if self.data[self.pos] == 0xff {
                let m = self.data[self.pos + 1];
                if (0xd0..=0xd7).contains(&m) {
                    self.pos += 2;
                    return;
                } else if m == 0xff {
                    self.pos += 1;
                    continue;
                } else {
                    return;
                }
            }
            self.pos += 1;
        }
    }

    fn finish_scan(&mut self) -> usize {
        // Advance to next 0xFF non-0x00 marker.
        while self.pos + 1 < self.data.len() {
            if self.data[self.pos] == 0xff && self.data[self.pos + 1] != 0x00 && self.data[self.pos + 1] != 0xff {
                return self.pos;
            }
            self.pos += 1;
        }
        self.data.len()
    }
}

fn decode_jpeg(bytes: &[u8]) -> Option<DecodedImage> {
    let mut pos = 2usize;
    let mut qtables = [[16u16; 64]; 4];
    let mut dc_tables: [Option<HuffTable>; 4] = [None, None, None, None];
    let mut ac_tables: [Option<HuffTable>; 4] = [None, None, None, None];
    let mut comps: Vec<JpegComp> = Vec::new();
    let mut width = 0u32;
    let mut height = 0u32;
    let mut progressive = false;
    let mut restart_interval = 0usize;
    let mut max_h = 1usize;
    let mut max_v = 1usize;
    let mut mcu_w = 0usize;
    let mut mcu_h = 0usize;

    while pos + 2 <= bytes.len() {
        while pos < bytes.len() && bytes[pos] != 0xff {
            pos += 1;
        }
        while pos < bytes.len() && bytes[pos] == 0xff {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let marker = bytes[pos];
        pos += 1;
        if marker == 0xd9 {
            break; // EOI
        }
        if marker == 0x00 || (0xd0..=0xd8).contains(&marker) || marker == 0x01 {
            continue;
        }
        if pos + 2 > bytes.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > bytes.len() {
            return None;
        }
        let seg = &bytes[pos + 2..pos + seg_len];
        pos += seg_len;

        match marker {
            0xdb => {
                // DQT
                let mut i = 0;
                while i < seg.len() {
                    let pq_tq = seg[i];
                    i += 1;
                    let precision = (pq_tq >> 4) as usize;
                    let tid = (pq_tq & 0x0f) as usize;
                    if tid >= 4 {
                        return None;
                    }
                    if precision == 0 {
                        if i + 64 > seg.len() {
                            return None;
                        }
                        for k in 0..64 {
                            qtables[tid][ZIGZAG[k]] = seg[i + k] as u16;
                        }
                        i += 64;
                    } else if precision == 1 {
                        if i + 128 > seg.len() {
                            return None;
                        }
                        for k in 0..64 {
                            qtables[tid][ZIGZAG[k]] = u16::from_be_bytes([seg[i + k * 2], seg[i + k * 2 + 1]]);
                        }
                        i += 128;
                    } else {
                        return None;
                    }
                }
            }
            0xc4 => {
                // DHT
                let mut i = 0;
                while i + 17 <= seg.len() {
                    let tc_th = seg[i];
                    let tc = tc_th >> 4;
                    let th = (tc_th & 0x0f) as usize;
                    if th >= 4 {
                        return None;
                    }
                    let mut counts = [0u8; 16];
                    counts.copy_from_slice(&seg[i + 1..i + 17]);
                    let total: usize = counts.iter().map(|&c| c as usize).sum();
                    i += 17;
                    if i + total > seg.len() {
                        return None;
                    }
                    let tbl = HuffTable::build(&counts, seg[i..i + total].to_vec())?;
                    i += total;
                    if tc == 0 {
                        dc_tables[th] = Some(tbl);
                    } else {
                        ac_tables[th] = Some(tbl);
                    }
                }
            }
            0xdd => {
                // DRI
                if seg.len() >= 2 {
                    restart_interval = u16::from_be_bytes([seg[0], seg[1]]) as usize;
                }
            }
            0xc0 | 0xc1 | 0xc2 => {
                // SOF0 / SOF1 (baseline/extended) or SOF2 (progressive)
                if seg.len() < 6 || seg[0] != 8 {
                    return None;
                }
                progressive = marker == 0xc2;
                height = u16::from_be_bytes([seg[1], seg[2]]) as u32;
                width = u16::from_be_bytes([seg[3], seg[4]]) as u32;
                let (w, h) = check_dims(width, height)?;
                let nf = seg[5] as usize;
                if (nf != 1 && nf != 3) || seg.len() < 6 + nf * 3 {
                    return None;
                }
                comps.clear();
                max_h = 1;
                max_v = 1;
                for c in 0..nf {
                    let id = seg[6 + c * 3];
                    let hv = seg[7 + c * 3];
                    let qt_id = seg[8 + c * 3] as usize;
                    let hs = ((hv >> 4) as usize).clamp(1, 4);
                    let vs = ((hv & 0x0f) as usize).clamp(1, 4);
                    if qt_id >= 4 {
                        return None;
                    }
                    max_h = max_h.max(hs);
                    max_v = max_v.max(vs);
                    comps.push(JpegComp { id, h_samp: hs, v_samp: vs, qt_id, ..Default::default() });
                }
                mcu_w = w.div_ceil(max_h * 8);
                mcu_h = h.div_ceil(max_v * 8);
                for comp in &mut comps {
                    comp.blocks_w = mcu_w * comp.h_samp;
                    comp.blocks_h = mcu_h * comp.v_samp;
                    let nblocks = comp.blocks_w.checked_mul(comp.blocks_h)?;
                    if nblocks > 100_000 {
                        return None;
                    }
                    // Defer coefficient array allocation for baseline SOF0/SOF1 so the
                    // fused MCU fast path avoids a multi-megabyte transient allocation.
                    if progressive {
                        comp.coeffs = vec![[0i16; 64]; nblocks];
                    }
                }
            }
            0xda => {
                // SOS
                if comps.is_empty() || seg.is_empty() {
                    return None;
                }
                let ns = seg[0] as usize;
                if ns == 0 || seg.len() < 1 + ns * 2 + 3 {
                    return None;
                }
                let mut scan_comps = Vec::with_capacity(ns);
                for s in 0..ns {
                    let cid = seg[1 + s * 2];
                    let td_ta = seg[2 + s * 2];
                    let ci = comps.iter().position(|c| c.id == cid)?;
                    comps[ci].dc_id = ((td_ta >> 4) as usize).min(3);
                    comps[ci].ac_id = ((td_ta & 0x0f) as usize).min(3);
                    comps[ci].dc_pred = 0;
                    scan_comps.push(ci);
                }
                let ss = seg[1 + ns * 2] as usize;
                let se = seg[2 + ns * 2] as usize;
                let ah_al = seg[3 + ns * 2];
                let ah = (ah_al >> 4) as u8;
                let al = (ah_al & 0x0f) as u8;
                if ss > 63 || se > 63 || ss > se {
                    return None;
                }

                let mut bits = JpegBits::new(bytes, pos);
                let mut eob_run = 0usize;
                let mut mcus_done = 0usize;

                if !progressive {
                    // Ultra-fast fused baseline path: decode MCU -> integer IDCT -> YCbCr->BGRA
                    // directly into the output pixel buffer with zero intermediate coeff/plane buffers!
                    let fused_ok = scan_comps.len() == comps.len()
                        && (comps.len() == 1
                            || (comps.len() == 3
                                && scan_comps == [0, 1, 2]
                                && comps[1].h_samp == 1
                                && comps[1].v_samp == 1
                                && comps[2].h_samp == 1
                                && comps[2].v_samp == 1
                                && ((comps[0].h_samp == 2 && comps[0].v_samp == 2)
                                    || (comps[0].h_samp == 1 && comps[0].v_samp == 1)
                                    || (comps[0].h_samp == 2 && comps[0].v_samp == 1))));
                    if fused_ok {
                        let (w, h) = (width as usize, height as usize);
                        let mut pixels = vec![0u32; w * h];
                        let decode_block = |bits: &mut JpegBits<'_>,
                                            dc_pred: &mut i32,
                                            dc_t: &HuffTable,
                                            ac_t: &HuffTable,
                                            qt: &[u16; 64]|
                         -> Option<[u8; 64]> {
                            let mut blk = [0i16; 64];
                            let diff_cat = bits.decode_huff(dc_t)?;
                            if diff_cat > 15 {
                                return None;
                            }
                            *dc_pred += bits.receive_extend(diff_cat);
                            blk[0] = *dc_pred as i16;
                            let mut k = 1usize;
                            let mut has_ac = false;
                            while k < 64 {
                                let rs = bits.decode_huff(ac_t)?;
                                if rs == 0 {
                                    break;
                                }
                                let r = (rs >> 4) as usize;
                                let s = rs & 0x0f;
                                k += r;
                                if k >= 64 {
                                    break;
                                }
                                if s != 0 {
                                    blk[ZIGZAG[k]] = bits.receive_extend(s) as i16;
                                    has_ac = true;
                                }
                                k += 1;
                            }
                            if !has_ac {
                                let v = (((blk[0] as i32 * qt[0] as i32) >> 3) + 128).clamp(0, 255) as u8;
                                Some([v; 64])
                            } else {
                                Some(idct_8x8(&blk, qt))
                            }
                        };

                        if comps.len() == 1 {
                            let dc_t = dc_tables[comps[0].dc_id].as_ref()?;
                            let ac_t = ac_tables[comps[0].ac_id].as_ref()?;
                            let qt = &qtables[comps[0].qt_id];
                            let mut dc_pred = 0i32;
                            for my in 0..mcu_h {
                                let py0 = my * 8;
                                let rows = (h - py0).min(8);
                                for mx in 0..mcu_w {
                                    if restart_interval > 0 && mcus_done > 0 && mcus_done % restart_interval == 0 {
                                        bits.align_restart();
                                        dc_pred = 0;
                                    }
                                    let out = decode_block(&mut bits, &mut dc_pred, dc_t, ac_t, qt)?;
                                    let px0 = mx * 8;
                                    let cols = (w - px0).min(8);
                                    for r in 0..rows {
                                        let dst_row = (py0 + r) * w + px0;
                                        let src_row = r * 8;
                                        for c in 0..cols {
                                            let g = out[src_row + c] as u32;
                                            pixels[dst_row + c] = 0xff00_0000 | (g << 16) | (g << 8) | g;
                                        }
                                    }
                                    mcus_done += 1;
                                }
                            }
                        } else {
                            let y_dc = dc_tables[comps[0].dc_id].as_ref()?;
                            let y_ac = ac_tables[comps[0].ac_id].as_ref()?;
                            let cb_dc = dc_tables[comps[1].dc_id].as_ref()?;
                            let cb_ac = ac_tables[comps[1].ac_id].as_ref()?;
                            let cr_dc = dc_tables[comps[2].dc_id].as_ref()?;
                            let cr_ac = ac_tables[comps[2].ac_id].as_ref()?;
                            let y_qt = &qtables[comps[0].qt_id];
                            let cb_qt = &qtables[comps[1].qt_id];
                            let cr_qt = &qtables[comps[2].qt_id];
                            let (yh, yv) = (comps[0].h_samp, comps[0].v_samp);
                            let (mut p0, mut p1, mut p2) = (0i32, 0i32, 0i32);

                            if yh == 2 && yv == 2 {
                                // 4:2:0 (16x16 MCU — standard JPEG / ImageIO output)
                                for my in 0..mcu_h {
                                    let py0 = my * 16;
                                    let rows = (h - py0).min(16);
                                    for mx in 0..mcu_w {
                                        if restart_interval > 0 && mcus_done > 0 && mcus_done % restart_interval == 0 {
                                            bits.align_restart();
                                            p0 = 0; p1 = 0; p2 = 0;
                                        }
                                        let y00 = decode_block(&mut bits, &mut p0, y_dc, y_ac, y_qt)?;
                                        let y01 = decode_block(&mut bits, &mut p0, y_dc, y_ac, y_qt)?;
                                        let y10 = decode_block(&mut bits, &mut p0, y_dc, y_ac, y_qt)?;
                                        let y11 = decode_block(&mut bits, &mut p0, y_dc, y_ac, y_qt)?;
                                        let cb_b = decode_block(&mut bits, &mut p1, cb_dc, cb_ac, cb_qt)?;
                                        let cr_b = decode_block(&mut bits, &mut p2, cr_dc, cr_ac, cr_qt)?;
                                        let px0 = mx * 16;
                                        let cols = (w - px0).min(16);
                                        if cols == 16 && rows == 16 {
                                            // Full interior 16x16 MCU: process 2x2 quads sharing chroma once!
                                            for cr_row in 0..8 {
                                                let r0 = cr_row * 2;
                                                let r1 = r0 + 1;
                                                let (yl, yr) = if r0 < 8 { (&y00, &y01) } else { (&y10, &y11) };
                                                let y_off0 = (r0 & 7) * 8;
                                                let y_off1 = (r1 & 7) * 8;
                                                let c_off = cr_row * 8;
                                                let d0 = (py0 + r0) * w + px0;
                                                let d1 = (py0 + r1) * w + px0;
                                                for cc in 0..4 {
                                                    let cb = cb_b[c_off + cc] as i32 - 128;
                                                    let cr = cr_b[c_off + cc] as i32 - 128;
                                                    let r_add = 91881 * cr + 32768;
                                                    let g_add = -22554 * cb - 46802 * cr + 32768;
                                                    let b_add = 116130 * cb + 32768;
                                                    let c2 = cc * 2;
                                                    pixels[d0 + c2] = y_delta_to_argb(yl[y_off0 + c2], r_add, g_add, b_add);
                                                    pixels[d0 + c2 + 1] = y_delta_to_argb(yl[y_off0 + c2 + 1], r_add, g_add, b_add);
                                                    pixels[d1 + c2] = y_delta_to_argb(yl[y_off1 + c2], r_add, g_add, b_add);
                                                    pixels[d1 + c2 + 1] = y_delta_to_argb(yl[y_off1 + c2 + 1], r_add, g_add, b_add);
                                                }
                                                for cc in 4..8 {
                                                    let cb = cb_b[c_off + cc] as i32 - 128;
                                                    let cr = cr_b[c_off + cc] as i32 - 128;
                                                    let r_add = 91881 * cr + 32768;
                                                    let g_add = -22554 * cb - 46802 * cr + 32768;
                                                    let b_add = 116130 * cb + 32768;
                                                    let c2 = (cc - 4) * 2;
                                                    let dx = cc * 2;
                                                    pixels[d0 + dx] = y_delta_to_argb(yr[y_off0 + c2], r_add, g_add, b_add);
                                                    pixels[d0 + dx + 1] = y_delta_to_argb(yr[y_off0 + c2 + 1], r_add, g_add, b_add);
                                                    pixels[d1 + dx] = y_delta_to_argb(yr[y_off1 + c2], r_add, g_add, b_add);
                                                    pixels[d1 + dx + 1] = y_delta_to_argb(yr[y_off1 + c2 + 1], r_add, g_add, b_add);
                                                }
                                            }
                                        } else {
                                            for r in 0..rows {
                                                let (yl, yr) = if r < 8 { (&y00, &y01) } else { (&y10, &y11) };
                                                let y_off = (r & 7) * 8;
                                                let c_off = (r >> 1) * 8;
                                                let dst = &mut pixels[(py0 + r) * w + px0..(py0 + r) * w + px0 + cols];
                                                let left_n = cols.min(8);
                                                for c in 0..left_n {
                                                    let ci = c_off + (c >> 1);
                                                    dst[c] = ycbcr_to_argb(yl[y_off + c], cb_b[ci], cr_b[ci]);
                                                }
                                                for c in 8..cols {
                                                    let ci = c_off + (c >> 1);
                                                    dst[c] = ycbcr_to_argb(yr[y_off + (c - 8)], cb_b[ci], cr_b[ci]);
                                                }
                                            }
                                        }
                                        mcus_done += 1;
                                    }
                                }
                            } else if yh == 1 && yv == 1 {
                                // 4:4:4 (8x8 MCU)
                                for my in 0..mcu_h {
                                    let py0 = my * 8;
                                    let rows = (h - py0).min(8);
                                    for mx in 0..mcu_w {
                                        if restart_interval > 0 && mcus_done > 0 && mcus_done % restart_interval == 0 {
                                            bits.align_restart();
                                            p0 = 0; p1 = 0; p2 = 0;
                                        }
                                        let yb = decode_block(&mut bits, &mut p0, y_dc, y_ac, y_qt)?;
                                        let cb_b = decode_block(&mut bits, &mut p1, cb_dc, cb_ac, cb_qt)?;
                                        let cr_b = decode_block(&mut bits, &mut p2, cr_dc, cr_ac, cr_qt)?;
                                        let px0 = mx * 8;
                                        let cols = (w - px0).min(8);
                                        for r in 0..rows {
                                            let off = r * 8;
                                            let dst = &mut pixels[(py0 + r) * w + px0..(py0 + r) * w + px0 + cols];
                                            for c in 0..cols {
                                                dst[c] = ycbcr_to_argb(yb[off + c], cb_b[off + c], cr_b[off + c]);
                                            }
                                        }
                                        mcus_done += 1;
                                    }
                                }
                            } else {
                                // 4:2:2 (16x8 MCU)
                                for my in 0..mcu_h {
                                    let py0 = my * 8;
                                    let rows = (h - py0).min(8);
                                    for mx in 0..mcu_w {
                                        if restart_interval > 0 && mcus_done > 0 && mcus_done % restart_interval == 0 {
                                            bits.align_restart();
                                            p0 = 0; p1 = 0; p2 = 0;
                                        }
                                        let y00 = decode_block(&mut bits, &mut p0, y_dc, y_ac, y_qt)?;
                                        let y01 = decode_block(&mut bits, &mut p0, y_dc, y_ac, y_qt)?;
                                        let cb_b = decode_block(&mut bits, &mut p1, cb_dc, cb_ac, cb_qt)?;
                                        let cr_b = decode_block(&mut bits, &mut p2, cr_dc, cr_ac, cr_qt)?;
                                        let px0 = mx * 16;
                                        let cols = (w - px0).min(16);
                                        for r in 0..rows {
                                            let off = r * 8;
                                            let dst = &mut pixels[(py0 + r) * w + px0..(py0 + r) * w + px0 + cols];
                                            let left_n = cols.min(8);
                                            for c in 0..left_n {
                                                let ci = off + (c >> 1);
                                                dst[c] = ycbcr_to_argb(y00[off + c], cb_b[ci], cr_b[ci]);
                                            }
                                            for c in 8..cols {
                                                let ci = off + (c >> 1);
                                                dst[c] = ycbcr_to_argb(y01[off + (c - 8)], cb_b[ci], cr_b[ci]);
                                            }
                                        }
                                        mcus_done += 1;
                                    }
                                }
                            }
                        }
                        return Some(DecodedImage { width, height, pixels });
                    }

                    // Fallback for non-standard/multi-scan baseline JPEGs: allocate coeff buffers on demand.
                    for comp in &mut comps {
                        if comp.coeffs.is_empty() {
                            comp.coeffs = vec![[0i16; 64]; comp.blocks_w * comp.blocks_h];
                        }
                    }
                    for my in 0..mcu_h {
                        for mx in 0..mcu_w {
                            if restart_interval > 0 && mcus_done > 0 && mcus_done % restart_interval == 0 {
                                bits.align_restart();
                                for &ci in &scan_comps {
                                    comps[ci].dc_pred = 0;
                                }
                            }
                            for &ci in &scan_comps {
                                let dc_t = dc_tables[comps[ci].dc_id].as_ref()?;
                                let ac_t = ac_tables[comps[ci].ac_id].as_ref()?;
                                let (hs, vs, bw) = (comps[ci].h_samp, comps[ci].v_samp, comps[ci].blocks_w);
                                for bv in 0..vs {
                                    for bh in 0..hs {
                                        let bidx = (my * vs + bv) * bw + (mx * hs + bh);
                                        let diff_cat = bits.decode_huff(dc_t)?;
                                        let diff = bits.receive_extend(diff_cat);
                                        comps[ci].dc_pred += diff;
                                        let dc_val = comps[ci].dc_pred as i16;
                                        let block = &mut comps[ci].coeffs[bidx];
                                        block[0] = dc_val;
                                        let mut k = 1usize;
                                        while k < 64 {
                                            let rs = bits.decode_huff(ac_t)?;
                                            if rs == 0 {
                                                break;
                                            }
                                            let r = (rs >> 4) as usize;
                                            let s = rs & 0x0f;
                                            k += r;
                                            if k >= 64 {
                                                break;
                                            }
                                            if s != 0 {
                                                block[ZIGZAG[k]] = bits.receive_extend(s) as i16;
                                            }
                                            k += 1;
                                        }
                                    }
                                }
                            }
                            mcus_done += 1;
                        }
                    }
                } else if scan_comps.len() == 1 && ss > 0 {
                    // Progressive AC scan (non-interleaved)
                    let ci = scan_comps[0];
                    let ac_t = ac_tables[comps[ci].ac_id].as_ref()?;
                    let bw = comps[ci].blocks_w;
                    let bh_total = (height as usize).div_ceil(8 * max_v / comps[ci].v_samp);
                    let bw_active = (width as usize).div_ceil(8 * max_h / comps[ci].h_samp);
                    for by in 0..bh_total.min(comps[ci].blocks_h) {
                        for bx in 0..bw_active.min(bw) {
                            if restart_interval > 0 && mcus_done > 0 && mcus_done % restart_interval == 0 {
                                bits.align_restart();
                                eob_run = 0;
                            }
                            let block = &mut comps[ci].coeffs[by * bw + bx];
                            if ah == 0 {
                                // AC first scan
                                if eob_run > 0 {
                                    eob_run -= 1;
                                } else {
                                    let mut k = ss;
                                    while k <= se {
                                        let rs = bits.decode_huff(ac_t)?;
                                        let r = (rs >> 4) as usize;
                                        let s = rs & 0x0f;
                                        if s == 0 {
                                            if r == 15 {
                                                k += 16;
                                            } else {
                                                eob_run = (1usize << r) + bits.get_bits(r as u8) as usize - 1;
                                                break;
                                            }
                                        } else {
                                            k += r;
                                            if k > se {
                                                break;
                                            }
                                            let v = bits.receive_extend(s) << al;
                                            block[ZIGZAG[k]] = v as i16;
                                            k += 1;
                                        }
                                    }
                                }
                            } else {
                                // AC refinement scan
                                let bit_val = 1i16 << al;
                                let mut k = ss;
                                if eob_run == 0 {
                                    while k <= se {
                                        let rs = bits.decode_huff(ac_t)?;
                                        let r = (rs >> 4) as usize;
                                        let s = rs & 0x0f;
                                        let mut new_val = 0i16;
                                        if s == 1 {
                                            new_val = if bits.get_bit() != 0 { bit_val } else { -bit_val };
                                        } else if s == 0 {
                                            if r != 15 {
                                                eob_run = (1usize << r) + bits.get_bits(r as u8) as usize;
                                                break;
                                            }
                                        }
                                        let mut zeros = r;
                                        while k <= se {
                                            let zi = ZIGZAG[k];
                                            if block[zi] != 0 {
                                                if bits.get_bit() != 0 {
                                                    if block[zi] > 0 {
                                                        block[zi] = block[zi].saturating_add(bit_val);
                                                    } else {
                                                        block[zi] = block[zi].saturating_sub(bit_val);
                                                    }
                                                }
                                            } else if zeros == 0 {
                                                if s == 1 {
                                                    block[zi] = new_val;
                                                }
                                                k += 1;
                                                break;
                                            } else {
                                                zeros -= 1;
                                            }
                                            k += 1;
                                        }
                                    }
                                }
                                if eob_run > 0 {
                                    while k <= se {
                                        let zi = ZIGZAG[k];
                                        if block[zi] != 0 && bits.get_bit() != 0 {
                                            if block[zi] > 0 {
                                                block[zi] = block[zi].saturating_add(bit_val);
                                            } else {
                                                block[zi] = block[zi].saturating_sub(bit_val);
                                            }
                                        }
                                        k += 1;
                                    }
                                    eob_run -= 1;
                                }
                            }
                            mcus_done += 1;
                        }
                    }
                } else {
                    // Progressive DC scan (interleaved or single-component)
                    let interleaved = scan_comps.len() > 1;
                    let (rows, cols) = if interleaved {
                        (mcu_h, mcu_w)
                    } else {
                        let ci = scan_comps[0];
                        (
                            (height as usize).div_ceil(8 * max_v / comps[ci].v_samp).min(comps[ci].blocks_h),
                            (width as usize).div_ceil(8 * max_h / comps[ci].h_samp).min(comps[ci].blocks_w),
                        )
                    };
                    for my in 0..rows {
                        for mx in 0..cols {
                            if restart_interval > 0 && mcus_done > 0 && mcus_done % restart_interval == 0 {
                                bits.align_restart();
                                for &ci in &scan_comps {
                                    comps[ci].dc_pred = 0;
                                }
                            }
                            for &ci in &scan_comps {
                                let (hs, vs) = if interleaved { (comps[ci].h_samp, comps[ci].v_samp) } else { (1, 1) };
                                let bw = comps[ci].blocks_w;
                                for bv in 0..vs {
                                    for bh in 0..hs {
                                        let bidx = (my * vs + bv) * bw + (mx * hs + bh);
                                        if ah == 0 {
                                            let dc_t = dc_tables[comps[ci].dc_id].as_ref()?;
                                            let cat = bits.decode_huff(dc_t)?;
                                            comps[ci].dc_pred += bits.receive_extend(cat);
                                            comps[ci].coeffs[bidx][0] = (comps[ci].dc_pred << al) as i16;
                                        } else if bits.get_bit() != 0 {
                                            comps[ci].coeffs[bidx][0] |= 1i16 << al;
                                        }
                                    }
                                }
                            }
                            mcus_done += 1;
                        }
                    }
                }
                pos = bits.finish_scan();
            }
            _ => {}
        }
    }

    if comps.is_empty() || width == 0 || height == 0 {
        return None;
    }

    // Run 8x8 IDCT on every component's blocks into planar u8 buffers.
    let mut planes: Vec<(usize, usize, Vec<u8>)> = Vec::with_capacity(comps.len());
    for comp in &comps {
        let pw = comp.blocks_w * 8;
        let ph = comp.blocks_h * 8;
        let mut plane = vec![0u8; pw * ph];
        let qt = &qtables[comp.qt_id];
        for by in 0..comp.blocks_h {
            for bx in 0..comp.blocks_w {
                let block = &comp.coeffs[by * comp.blocks_w + bx];
                let out = idct_8x8(block, qt);
                for y in 0..8 {
                    let row_start = (by * 8 + y) * pw + bx * 8;
                    plane[row_start..row_start + 8].copy_from_slice(&out[y * 8..y * 8 + 8]);
                }
            }
        }
        planes.push((pw, ph, plane));
    }

    let (w, h) = (width as usize, height as usize);
    let mut pixels = vec![0u32; w * h];
    if comps.len() == 1 {
        let (pw, _, ref y_plane) = planes[0];
        for y in 0..h {
            for x in 0..w {
                let g = y_plane[y * pw + x] as u32;
                pixels[y * w + x] = 0xff00_0000 | (g << 16) | (g << 8) | g;
            }
        }
    } else {
        let (yw, _, ref yp) = planes[0];
        let (cbw, _, ref cbp) = planes[1];
        let (crw, _, ref crp) = planes[2];
        let (yh, yv) = (comps[0].h_samp, comps[0].v_samp);
        let (cbh, cbv) = (comps[1].h_samp, comps[1].v_samp);
        let (crh, crv) = (comps[2].h_samp, comps[2].v_samp);
        // Precompute horizontal sampling indices once (zero divides in inner pixel loop!).
        let yx_lut: Vec<usize> = (0..w).map(|x| x * yh / max_h).collect();
        let cbx_lut: Vec<usize> = (0..w).map(|x| x * cbh / max_h).collect();
        let crx_lut: Vec<usize> = (0..w).map(|x| x * crh / max_h).collect();
        for y in 0..h {
            let y_row = (y * yv / max_v) * yw;
            let cb_row = (y * cbv / max_v) * cbw;
            let cr_row = (y * crv / max_v) * crw;
            let dst = &mut pixels[y * w..(y + 1) * w];
            for x in 0..w {
                dst[x] = ycbcr_to_argb(
                    yp[y_row + yx_lut[x]],
                    cbp[cb_row + cbx_lut[x]],
                    crp[cr_row + crx_lut[x]],
                );
            }
        }
    }
    Some(DecodedImage { width, height, pixels })
}

/// Fixed-point ITU-R BT.601 YCbCr -> 0xAARRGGBB conversion (zero floating-point, zero divides).
#[inline(always)]
fn ycbcr_to_argb(y: u8, cb: u8, cr: u8) -> u32 {
    let cb = cb as i32 - 128;
    let cr = cr as i32 - 128;
    y_delta_to_argb(
        y,
        91881 * cr + 32768,
        -22554 * cb - 46802 * cr + 32768,
        116130 * cb + 32768,
    )
}

#[inline(always)]
fn y_delta_to_argb(y: u8, r_add: i32, g_add: i32, b_add: i32) -> u32 {
    let y = (y as i32) << 16;
    let r = ((y + r_add) >> 16).clamp(0, 255) as u32;
    let g = ((y + g_add) >> 16).clamp(0, 255) as u32;
    let b = ((y + b_add) >> 16).clamp(0, 255) as u32;
    0xff00_0000 | (r << 16) | (g << 8) | b
}

/// Fast separable fixed-point integer 8×8 IDCT (Loeffler/IJG butterfly, 12-bit fixed-point).
fn idct_8x8(block: &[i16; 64], qt: &[u16; 64]) -> [u8; 64] {
    // f2f(x) = round(x * 4096)
    const C0_5411961: i32 = 2217;
    const C_M1_847759065: i32 = -7567;
    const C0_765366865: i32 = 3135;
    const C1_175875602: i32 = 4816;
    const C0_298631336: i32 = 1223;
    const C2_053119869: i32 = 8410;
    const C3_072711026: i32 = 12586;
    const C1_501321110: i32 = 6149;
    const C_M0_899976223: i32 = -3685;
    const C_M2_562915447: i32 = -10497;
    const C_M1_961570560: i32 = -8034;
    const C_M0_390180644: i32 = -1597;

    let mut tmp = [0i32; 64];

    // Pass 1: horizontal rows (dequantize + 1D IDCT -> 2-bit fractional precision in tmp)
    for y in 0..8 {
        let i = y * 8;
        let d0 = block[i] as i32 * qt[i] as i32;
        let d1 = block[i + 1] as i32 * qt[i + 1] as i32;
        let d2 = block[i + 2] as i32 * qt[i + 2] as i32;
        let d3 = block[i + 3] as i32 * qt[i + 3] as i32;
        let d4 = block[i + 4] as i32 * qt[i + 4] as i32;
        let d5 = block[i + 5] as i32 * qt[i + 5] as i32;
        let d6 = block[i + 6] as i32 * qt[i + 6] as i32;
        let d7 = block[i + 7] as i32 * qt[i + 7] as i32;

        if (d1 | d2 | d3 | d4 | d5 | d6 | d7) == 0 {
            let dc = d0 << 2;
            tmp[i..i + 8].fill(dc);
            continue;
        }

        let p2 = d2;
        let p3 = d6;
        let p1 = (p2 + p3) * C0_5411961;
        let t2 = p1 + p3 * C_M1_847759065;
        let t3 = p1 + p2 * C0_765366865;
        let p2 = d0;
        let p3 = d4;
        let t0 = (p2 + p3) << 12;
        let t1 = (p2 - p3) << 12;
        let x0 = t0 + t3 + 512;
        let x3 = t0 - t3 + 512;
        let x1 = t1 + t2 + 512;
        let x2 = t1 - t2 + 512;

        let t0 = d7;
        let t1 = d5;
        let t2 = d3;
        let t3 = d1;
        let p3 = t0 + t2;
        let p4 = t1 + t3;
        let p1 = t0 + t3;
        let p2 = t1 + t2;
        let p5 = (p3 + p4) * C1_175875602;
        let t0 = t0 * C0_298631336;
        let t1 = t1 * C2_053119869;
        let t2 = t2 * C3_072711026;
        let t3 = t3 * C1_501321110;
        let p1 = p5 + p1 * C_M0_899976223;
        let p2 = p5 + p2 * C_M2_562915447;
        let p3 = p3 * C_M1_961570560;
        let p4 = p4 * C_M0_390180644;
        let t3 = t3 + p1 + p4;
        let t2 = t2 + p2 + p3;
        let t1 = t1 + p2 + p4;
        let t0 = t0 + p1 + p3;

        tmp[i] = (x0 + t3) >> 10;
        tmp[i + 7] = (x0 - t3) >> 10;
        tmp[i + 1] = (x1 + t2) >> 10;
        tmp[i + 6] = (x1 - t2) >> 10;
        tmp[i + 2] = (x2 + t1) >> 10;
        tmp[i + 5] = (x2 - t1) >> 10;
        tmp[i + 3] = (x3 + t0) >> 10;
        tmp[i + 4] = (x3 - t0) >> 10;
    }

    // Pass 2: vertical columns (1D IDCT + level shift +128 + clamp 0..=255)
    let mut out = [0u8; 64];
    for x in 0..8 {
        let d0 = tmp[x];
        let d1 = tmp[8 + x];
        let d2 = tmp[16 + x];
        let d3 = tmp[24 + x];
        let d4 = tmp[32 + x];
        let d5 = tmp[40 + x];
        let d6 = tmp[48 + x];
        let d7 = tmp[56 + x];

        let p2 = d2;
        let p3 = d6;
        let p1 = (p2 + p3) * C0_5411961;
        let t2 = p1 + p3 * C_M1_847759065;
        let t3 = p1 + p2 * C0_765366865;
        let t0 = (d0 + d4) << 12;
        let t1 = (d0 - d4) << 12;
        // + (128 << 17) + (1 << 16) for level shift + rounding before >> 17
        let bias = (128 << 17) + 65536;
        let x0 = t0 + t3 + bias;
        let x3 = t0 - t3 + bias;
        let x1 = t1 + t2 + bias;
        let x2 = t1 - t2 + bias;

        let t0 = d7;
        let t1 = d5;
        let t2 = d3;
        let t3 = d1;
        let p3 = t0 + t2;
        let p4 = t1 + t3;
        let p1 = t0 + t3;
        let p2 = t1 + t2;
        let p5 = (p3 + p4) * C1_175875602;
        let t0 = t0 * C0_298631336;
        let t1 = t1 * C2_053119869;
        let t2 = t2 * C3_072711026;
        let t3 = t3 * C1_501321110;
        let p1 = p5 + p1 * C_M0_899976223;
        let p2 = p5 + p2 * C_M2_562915447;
        let p3 = p3 * C_M1_961570560;
        let p4 = p4 * C_M0_390180644;
        let t3 = t3 + p1 + p4;
        let t2 = t2 + p2 + p3;
        let t1 = t1 + p2 + p4;
        let t0 = t0 + p1 + p3;

        out[x] = ((x0 + t3) >> 17).clamp(0, 255) as u8;
        out[56 + x] = ((x0 - t3) >> 17).clamp(0, 255) as u8;
        out[8 + x] = ((x1 + t2) >> 17).clamp(0, 255) as u8;
        out[48 + x] = ((x1 - t2) >> 17).clamp(0, 255) as u8;
        out[16 + x] = ((x2 + t1) >> 17).clamp(0, 255) as u8;
        out[40 + x] = ((x2 - t1) >> 17).clamp(0, 255) as u8;
        out[24 + x] = ((x3 + t0) >> 17).clamp(0, 255) as u8;
        out[32 + x] = ((x3 - t0) >> 17).clamp(0, 255) as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_png(w: u32, h: u32, color_type: u8, raw_rows: &[u8]) -> Vec<u8> {
        // Build a minimal valid PNG using uncompressed zlib stored blocks (RFC 1950 + 1951).
        let mut zlib = vec![0x78u8, 0x01];
        let mut pos = 0;
        while pos < raw_rows.len() {
            let chunk_len = (raw_rows.len() - pos).min(65535);
            let last = pos + chunk_len == raw_rows.len();
            zlib.push(if last { 1 } else { 0 });
            zlib.extend_from_slice(&(chunk_len as u16).to_le_bytes());
            zlib.extend_from_slice(&(!(chunk_len as u16)).to_le_bytes());
            zlib.extend_from_slice(&raw_rows[pos..pos + chunk_len]);
            pos += chunk_len;
        }
        // Adler32
        let (mut s1, mut s2) = (1u32, 0u32);
        for &b in raw_rows {
            s1 = (s1 + b as u32) % 65521;
            s2 = (s2 + s1) % 65521;
        }
        zlib.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());

        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut push_chunk = |kind: &[u8; 4], data: &[u8]| {
            png.extend_from_slice(&(data.len() as u32).to_be_bytes());
            png.extend_from_slice(kind);
            png.extend_from_slice(data);
            png.extend_from_slice(&0u32.to_be_bytes()); // CRC not checked by decoder
        };
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, color_type, 0, 0, 0]);
        push_chunk(b"IHDR", &ihdr);
        push_chunk(b"IDAT", &zlib);
        push_chunk(b"IEND", &[]);
        png
    }

    #[test]
    fn decodes_png_and_rejects_dimension_bomb() {
        // 2x2 RGBA PNG: red, green / blue, translucent white
        let raw = [
            0, 255, 0, 0, 255, 0, 255, 0, 255,
            0, 0, 0, 255, 255, 255, 255, 255, 128,
        ];
        let png = make_png(2, 2, 6, &raw);
        let img = decode(&png, 720).expect("valid png");
        assert_eq!((img.width, img.height), (2, 2));
        assert_eq!(img.pixels[0], 0xffff0000);
        assert_eq!(img.pixels[1], 0xff00ff00);
        assert_eq!(img.pixels[2], 0xff0000ff);
        assert_eq!(img.pixels[3], 0x80ffffff);

        // 10000x10000 PNG dimension bomb rejected BEFORE allocating!
        let mut bomb = b"\x89PNG\r\n\x1a\n".to_vec();
        bomb.extend_from_slice(&13u32.to_be_bytes());
        bomb.extend_from_slice(b"IHDR");
        bomb.extend_from_slice(&10000u32.to_be_bytes());
        bomb.extend_from_slice(&10000u32.to_be_bytes());
        bomb.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        assert!(decode(&bomb, 720).is_none());
    }

    #[test]
    fn decodes_gif_with_transparency() {
        // Minimal 2x1 GIF89a with transparent index 1 and red index 0.
        let gif: &[u8] = &[
            b'G', b'I', b'F', b'8', b'9', b'a',
            2, 0, 1, 0, // 2x1
            0x80, 0, 0, // GCT 2 entries
            255, 0, 0,  // idx 0 = red
            0, 0, 0,    // idx 1 = black (transparent)
            0x21, 0xf9, 4, 1, 0, 0, 1, 0, // GCE: transparent idx 1
            0x2c, 0, 0, 0, 0, 2, 0, 1, 0, 0, // Image 2x1
            2, // min code size 2 (clear=4, eoi=5, codes 0, 1)
            2, // 2 bytes of LZW: clear(4=100), 0(000), 1(001), eoi(5=101) -> bits: 100 000 001 101 -> 0x44, 0x0a
            0b0100_0100, 0b0000_1010,
            0, // block terminator
            0x3b, // trailer
        ];
        let img = decode(gif, 720).expect("valid gif");
        assert_eq!((img.width, img.height), (2, 1));
        assert_eq!(img.pixels[0], 0xffff0000);
        assert_eq!(img.pixels[1], 0x00000000);
    }

    #[test]
    fn rejects_oversubscribed_jpeg_huffman_table_without_panic() {
        // Adversarial DHT with 3 codes of length 1 (impossible in binary Huffman tree, max is 2).
        let mut counts = [0u8; 16];
        counts[0] = 3;
        assert!(HuffTable::build(&counts, vec![0, 1, 2]).is_none());
    }

    #[test]
    fn downscales_wide_image_and_bounds_cache() {
        let mut raw = Vec::new();
        for _y in 0..4 {
            raw.push(0); // filter None
            for _x in 0..1000 {
                raw.extend_from_slice(&[100, 150, 200]);
            }
        }
        let png = make_png(1000, 4, 2, &raw);
        let img = decode(&png, 500).expect("wide png");
        assert_eq!(img.width, 500);
        assert_eq!(img.height, 2);

        let mut cache = ImageCache::new(6000);
        cache.insert("a".into(), Rc::new(img.clone()));
        assert_eq!(cache.len(), 1);
        cache.insert("b".into(), Rc::new(img));
        // 500*2*4 = 4000 bytes each -> adding "b" evicts "a" to stay <= 6000 bytes.
        assert_eq!(cache.len(), 1);
        assert!(cache.peek("a").is_none());
        assert!(cache.peek("b").is_some());
    }

    #[test]
    fn decodes_baseline_and_progressive_jpeg() {
        const BASE_JPG: &[u8] = &[255, 216, 255, 224, 0, 16, 74, 70, 73, 70, 0, 1, 1, 0, 0, 1, 0, 1, 0, 0, 255, 219, 0, 67, 0, 5, 3, 4, 4, 4, 3, 5, 4, 4, 4, 5, 5, 5, 6, 7, 12, 8, 7, 7, 7, 7, 15, 11, 11, 9, 12, 17, 15, 18, 18, 17, 15, 17, 17, 19, 22, 28, 23, 19, 20, 26, 21, 17, 17, 24, 33, 24, 26, 29, 29, 31, 31, 31, 19, 23, 34, 36, 34, 30, 36, 28, 30, 31, 30, 255, 219, 0, 67, 1, 5, 5, 5, 7, 6, 7, 14, 8, 8, 14, 30, 20, 17, 20, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 255, 192, 0, 17, 8, 0, 8, 0, 8, 3, 1, 34, 0, 2, 17, 1, 3, 17, 1, 255, 196, 0, 31, 0, 0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 255, 196, 0, 181, 16, 0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125, 1, 2, 3, 0, 4, 17, 5, 18, 33, 49, 65, 6, 19, 81, 97, 7, 34, 113, 20, 50, 129, 145, 161, 8, 35, 66, 177, 193, 21, 82, 209, 240, 36, 51, 98, 114, 130, 9, 10, 22, 23, 24, 25, 26, 37, 38, 39, 40, 41, 42, 52, 53, 54, 55, 56, 57, 58, 67, 68, 69, 70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115, 116, 117, 118, 119, 120, 121, 122, 131, 132, 133, 134, 135, 136, 137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181, 182, 183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216, 217, 218, 225, 226, 227, 228, 229, 230, 231, 232, 233, 234, 241, 242, 243, 244, 245, 246, 247, 248, 249, 250, 255, 196, 0, 31, 1, 0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 255, 196, 0, 181, 17, 0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119, 0, 1, 2, 3, 17, 4, 5, 33, 49, 6, 18, 65, 81, 7, 97, 113, 19, 34, 50, 129, 8, 20, 66, 145, 161, 177, 193, 9, 35, 51, 82, 240, 21, 98, 114, 209, 10, 22, 36, 52, 225, 37, 241, 23, 24, 25, 26, 38, 39, 40, 41, 42, 53, 54, 55, 56, 57, 58, 67, 68, 69, 70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115, 116, 117, 118, 119, 120, 121, 122, 130, 131, 132, 133, 134, 135, 136, 137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181, 182, 183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216, 217, 218, 226, 227, 228, 229, 230, 231, 232, 233, 234, 242, 243, 244, 245, 246, 247, 248, 249, 250, 255, 218, 0, 12, 3, 1, 0, 2, 17, 3, 17, 0, 63, 0, 225, 232, 162, 138, 248, 115, 250, 72, 255, 217];
        const PROG_JPG: &[u8] = &[255, 216, 255, 224, 0, 16, 74, 70, 73, 70, 0, 1, 1, 0, 0, 1, 0, 1, 0, 0, 255, 219, 0, 67, 0, 5, 3, 4, 4, 4, 3, 5, 4, 4, 4, 5, 5, 5, 6, 7, 12, 8, 7, 7, 7, 7, 15, 11, 11, 9, 12, 17, 15, 18, 18, 17, 15, 17, 17, 19, 22, 28, 23, 19, 20, 26, 21, 17, 17, 24, 33, 24, 26, 29, 29, 31, 31, 31, 19, 23, 34, 36, 34, 30, 36, 28, 30, 31, 30, 255, 219, 0, 67, 1, 5, 5, 5, 7, 6, 7, 14, 8, 8, 14, 30, 20, 17, 20, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 255, 194, 0, 17, 8, 0, 8, 0, 8, 3, 1, 34, 0, 2, 17, 1, 3, 17, 1, 255, 196, 0, 21, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 255, 196, 0, 21, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 7, 255, 218, 0, 12, 3, 1, 0, 2, 16, 3, 16, 0, 0, 1, 134, 3, 164, 255, 0, 255, 196, 0, 20, 16, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 8, 1, 1, 0, 1, 5, 2, 127, 255, 196, 0, 20, 17, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 8, 1, 3, 1, 1, 63, 1, 127, 255, 196, 0, 20, 17, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 8, 1, 2, 1, 1, 63, 1, 127, 255, 196, 0, 20, 16, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 8, 1, 1, 0, 6, 63, 2, 127, 255, 196, 0, 20, 16, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 8, 1, 1, 0, 1, 63, 33, 127, 255, 218, 0, 12, 3, 1, 0, 2, 0, 3, 0, 0, 0, 16, 3, 255, 196, 0, 20, 17, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 8, 1, 3, 1, 1, 63, 16, 127, 255, 196, 0, 20, 17, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 8, 1, 2, 1, 1, 63, 16, 127, 255, 196, 0, 20, 16, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 8, 1, 1, 0, 1, 63, 16, 127, 255, 217];
        for (name, data) in [("baseline", BASE_JPG), ("progressive", PROG_JPG)] {
            let img = decode(data, 720).unwrap_or_else(|| panic!("failed to decode {name} JPEG"));
            assert_eq!((img.width, img.height), (8, 8));
            let px = img.pixels[0];
            let (r, g, b) = ((px >> 16) & 0xff, (px >> 8) & 0xff, px & 0xff);
            assert!(r > 200 && g < 60 && b < 50, "{name} jpeg wrong color: r={r} g={g} b={b}");
        }
    }
}
