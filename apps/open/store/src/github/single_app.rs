//! Present a verified Store download as the same single-file VBDL1 stream
//! produced by the Mac. Only metadata and padding are additional allocations.
use super::{
    Sha256, MAX_ELF_BYTES, VBDL_CHUNK_SHIFT, VBDL_HDR_CHUNKED, VBDL_HEADER_SIZE, VBDL_MAGIC,
    VBDL_VERSION,
};
use std::io::Read;

const CHUNK: usize = 1 << VBDL_CHUNK_SHIFT;
static ZERO: [u8; CHUNK] = [0; CHUNK];

pub(super) fn stream<'a>(
    name: &str,
    payload: &'a [u8],
) -> Result<(impl Read + 'a, u64), &'static str> {
    if payload.len() > MAX_ELF_BYTES
        || name.is_empty()
        || name.len() > 12
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
    {
        return Err("Invalid Store program");
    }
    let (body, manifest) = if let Some(raw) = payload.strip_suffix(b"VMF1") {
        let (raw, size) = raw
            .split_last_chunk::<2>()
            .ok_or("Missing manifest length")?;
        let start = raw
            .len()
            .checked_sub(u16::from_le_bytes(*size) as usize)
            .ok_or("Invalid manifest length")?;
        let (body, manifest) = raw.split_at(start);
        std::str::from_utf8(manifest).map_err(|_| "Invalid manifest text")?;
        (body, manifest)
    } else {
        (payload, &[][..])
    };
    if body.is_empty() {
        return Err("Empty Store program");
    }
    let entry = format!("bin/{name}");
    let ep = VBDL_HEADER_SIZE;
    let mf = (ep + entry.len()).next_multiple_of(4);
    let idx = (mf + manifest.len()).next_multiple_of(4);
    let idx_len = 16 + entry.len().next_multiple_of(4);
    let table = idx + idx_len;
    let hashes = 32 * body.len().div_ceil(CHUNK);
    let start = (table + hashes).next_multiple_of(CHUNK);
    let padded = body.len().next_multiple_of(CHUNK);
    let total = start + padded;
    let mut prefix = vec![0; start];
    prefix[..8].copy_from_slice(VBDL_MAGIC);
    for (slot, value) in prefix[8..ep].chunks_exact_mut(4).zip([
        VBDL_VERSION,
        VBDL_HDR_CHUNKED,
        1,
        idx as u32,
        idx_len as u32,
        mf as u32,
        manifest.len() as u32,
        ep as u32,
        entry.len() as u32,
        total as u32,
        table as u32,
        hashes as u32,
        VBDL_CHUNK_SHIFT,
        0,
    ]) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    prefix[ep..ep + entry.len()].copy_from_slice(entry.as_bytes());
    prefix[mf..mf + manifest.len()].copy_from_slice(manifest);
    let record = &mut prefix[idx..table];
    record[..2].copy_from_slice(&(entry.len() as u16).to_le_bytes());
    record[2..4].copy_from_slice(&1u16.to_le_bytes());
    record[4..8].copy_from_slice(&0o100755u32.to_le_bytes());
    record[8..12].copy_from_slice(&(start as u32).to_le_bytes());
    record[12..16].copy_from_slice(&(body.len() as u32).to_le_bytes());
    record[16..16 + entry.len()].copy_from_slice(entry.as_bytes());
    for (slot, chunk) in prefix[table..table + hashes]
        .chunks_exact_mut(32)
        .zip(body.chunks(CHUNK))
    {
        let mut hash = Sha256::new();
        hash.update(chunk);
        hash.update(&ZERO[..CHUNK - chunk.len()]);
        slot.copy_from_slice(&hash.finish());
    }
    Ok((
        std::io::Cursor::new(prefix)
            .chain(body)
            .chain(&ZERO[..padded - body.len()]),
        total as u64,
    ))
}

#[cfg(test)]
mod tests {
    use super::super::{sha256_hex, stream_vbdl_with_ops, wrap_vmf1};
    use super::*;

    #[test]
    fn matches_vbundle_for_manifest_and_chunk_boundaries() {
        // Golden outputs from tools/vbundle.py with executable bin/demo.
        for (source, expected) in [
            (
                wrap_vmf1(b"#!/bin/python3\nprint(1)\n", "caps: net").unwrap(),
                "a5b2b881169b20598cbd55d096cae1d7d2444c7f234e4fc7d9139be892a87af0",
            ),
            (
                vec![b'A'; CHUNK],
                "748f6765828b3bea545ec9c6c072e9e0670d63d7b1201842aadb1e3c92b8125f",
            ),
            (
                vec![b'B'; CHUNK + 1],
                "17100a0fac0c21ae7f9c813696f65ab607aa7509cc2e7909a537c1646c3fb4c3",
            ),
        ] {
            let (mut input, size) = stream("demo", &source).unwrap();
            let mut received = Vec::new();
            let mut cmds = Vec::new();
            let receipt = stream_vbdl_with_ops(
                &mut input,
                Some(size),
                None,
                super::super::versions::Publisher { owner: 7, repo: 9 },
                Some(&sha256_hex(&source)),
                None,
                "demo",
                "Demo",
                false,
                &mut |part| {
                    assert_eq!(part.len(), CHUNK);
                    received.extend_from_slice(part);
                    Ok(())
                },
                &mut |cmd| {
                    cmds.push(cmd.to_string());
                    "ok".into()
                },
                &mut |_| Ok(()),
                &|_| {},
            )
            .unwrap();
            assert_eq!(receipt, (expected.to_owned(), size));
            assert_eq!(sha256_hex(&received), expected);
            assert_eq!(
                cmds.last().unwrap(),
                &format!("install-app .github-end demo {size} {expected} 7 9 {} new", sha256_hex(&source))
            );
        }
    }

    #[test]
    fn rejects_invalid_envelopes_before_install() {
        for invalid in [
            b"".as_slice(),
            b"VMF1",
            b"a\xff\xffVMF1",
            b"ab\xff\x01\x00VMF1",
        ] {
            assert!(stream("demo", invalid).is_err());
        }
    }
}
