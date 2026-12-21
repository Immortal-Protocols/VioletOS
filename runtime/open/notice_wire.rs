//! The two open-runtime hosts share the same sender-bound wire format.
use crate::protocol::*;

// Studio's rest frame for each Home picture, packed by tools/build_notice_marks.py.
// Keep lookup out of the scanline loop. Installed names never select system art.
fn mark_for(name: &[u8]) -> Option<&'static [u8]> {
    let mut marks = &include_bytes!("notice-marks.bin")[..];
    while let Some((&n, body)) = marks.split_first() {
        let (key, body) = body.split_at(n as usize);
        let (mask, tail) = body.split_at(72);
        if key == name { return Some(mask); }
        marks = tail;
    }
    None
}

pub fn send(
    pid: u32,
    path: &str,
    title: &str,
    installed: bool,
    route: u64,
    text: &str,
    large: bool,
    mut call: impl FnMut(Message) -> Message,
) {
    let name = path.strip_prefix("/apps/").unwrap_or("").split('/').next().unwrap_or("");
    let mut m = Message::new(EXECUTE, SCREEN_NOTICE, pid);
    m.arg = installed as u32 | (large as u32) << 1;
    for (d, b) in m.data[..20].iter_mut().zip(title.bytes()) {
        *d = if b.is_ascii_graphic() || b == b' ' { b } else { b'?' };
    }
    m.tail = route.to_le_bytes();
    // Match the Inter atlas used for trusted prompts. Keep full UTF-8 in
    // history, never interpret control characters as field separators.
    let mut body = [0u8; 160];
    for (dst, c) in body[..80].iter_mut().zip(text.chars()) {
        *dst = match c {
            ' '..='~' => c as u8,
            '’' => 0x92,
            '·' => 0xb7,
            c if c.is_whitespace() => b' ',
            _ => b'?',
        };
    }
    // Resolve only the authenticated app directory, as Home does. Bundle
    // titles are user-controlled and must not select another app's artwork.
    if !installed {
        let art = match name {
            "bitchat" | "buzz" => "messages",
            "obskura" => "camera",
            "locomo" => "music",
            "violet-repos" => "store",
            "ladybird" => "browser",
            _ => name,
        };
        if let Some(mask) = mark_for(art.as_bytes()) {
            body[80..152].copy_from_slice(mask);
            m.arg |= 4;
        }
    }
    for (index, chunk) in body.chunks_exact(40).enumerate() {
        let mut part = Message::new(EXECUTE, SCREEN_NOTICE_TEXT, pid).with_arg(index as u32);
        part.put_text(chunk);
        if call(part).op != OK {
            return;
        }
    }
    call(m);
}
