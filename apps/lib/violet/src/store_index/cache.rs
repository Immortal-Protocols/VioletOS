//! One Pages transport and cache format. Callers use separate app-owned files.
use super::{Catalogue, LIMIT};
use crate::http::Response;
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

pub const URL: &str = "https://immortal-protocols.github.io/VioletOS/store-index.json";

pub struct Cache<'a> {
    pub path: &'a Path,
    pub index: &'a str,
    pub verdict: &'a str,
}

impl Cache<'_> {
    pub fn get(url: &str, tag: &str, limit: usize) -> Result<Response, String> {
        let mut headers = vec![("User-Agent", "VioletOS")];
        if !tag.is_empty() {
            headers.push(("If-None-Match", tag));
        }
        crate::http::request_with_limit("GET", url, &headers, &[], limit).map_err(|e| e.to_string())
    }

    pub fn read(&self) -> Result<(Catalogue, String), String> {
        let mut buf = Vec::new();
        fs::File::open(self.path)
            .and_then(|f| f.take((LIMIT + 512) as u64).read_to_end(&mut buf))
            .map_err(|_| "No saved catalogue")?;
        let end = buf
            .iter()
            .take(256)
            .position(|b| *b == b'\n')
            .ok_or("Invalid cache")?;
        let tag = std::str::from_utf8(&buf[..end]).map_err(|_| "Invalid cache")?;
        let data = &buf[end + 1..];
        let sig = data.get(..64).ok_or("Missing signature")?;
        Ok((
            Catalogue::verify(&data[64..], sig, self.index, self.verdict)?,
            safe_tag(tag).into(),
        ))
    }

    /// Apply the caller's verdict policy before replacing its last verified snapshot.
    pub fn refresh(
        &self,
        time: u64,
        mut fetch: impl FnMut(&str, &str, usize) -> Result<Response, String>,
        apply: impl Fn(&Catalogue) -> Result<(), String>,
    ) -> Result<Catalogue, String> {
        let prior = self.read().ok();
        let etag = prior
            .as_ref()
            .filter(|(d, _)| !d.stale(time))
            .map_or("", |(_, t)| t.as_str());
        let resp = fetch(URL, etag, LIMIT)?;
        if resp.status == 304 && !etag.is_empty() {
            let (doc, _) = prior.ok_or("Missing saved catalogue")?;
            apply(&doc)?;
            return Ok(doc);
        }
        if resp.status != 200 {
            return Err("Catalogue unavailable".into());
        }
        let sig = fetch(&format!("{URL}.sig"), "", 64)?;
        if sig.status != 200 {
            return Err("Missing catalogue signature".into());
        }
        let doc = Catalogue::verify(&resp.body, &sig.body, self.index, self.verdict)?;
        doc.accept(prior.as_ref().map(|(doc, _)| doc), time)?;
        apply(&doc)?;
        let mut buf = safe_tag(resp.header("etag").unwrap_or(""))
            .as_bytes()
            .to_vec();
        buf.push(b'\n');
        buf.extend_from_slice(&sig.body);
        buf.extend_from_slice(&resp.body);
        self.replace(&buf).map_err(|_| "Cannot save catalogue")?;
        Ok(doc)
    }

    fn replace(&self, bytes: &[u8]) -> std::io::Result<()> {
        let pending = self.path.with_extension("pending");
        let mut file = fs::File::create(&pending)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(pending, self.path)?;
        fs::File::open(self.path)?.sync_all()
    }
}

fn safe_tag(tag: &str) -> &str {
    if tag.len() <= 240 && tag.bytes().all(|b| b.is_ascii_graphic()) {
        tag
    } else {
        ""
    }
}
