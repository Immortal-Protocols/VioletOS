//! Read declarations from the bytes about to be installed. The runtime
//! still decides what an application may do and when to ask.
use super::{versions::Receipt, WorkerMsg};
use std::sync::mpsc::{self, Sender};

pub(super) const MANIFEST_MAX: usize = 2048; // system/sentinel/common.rs

/// Reject the whole list on malformed input. Dropping individual words
/// could turn an unreadable declaration into a misleading empty list.
pub(super) fn checked_caps(caps: Vec<String>) -> Option<Vec<String>> {
    let mut unique = Vec::new();
    for cap in caps {
        let valid = cap.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'));
        if !valid || cap.is_empty() || cap.len() > 32 {
            return None;
        }
        if !unique.contains(&cap) {
            unique.push(cap);
        }
        if unique.len() > 32 {
            return None;
        }
    }
    Some(unique)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Declaration {
    pub caps: Vec<String>,
    pub why: Option<String>,
}

impl Declaration {
    pub(super) fn parse(text: &str) -> Option<Self> {
        if text.len() > MANIFEST_MAX {
            return None;
        }
        let caps = checked_caps(crate::catalogue::declared_caps(text.lines())?)?;
        // Match runtime/open/sysui.rs manifest_why. The reason is the
        // publisher's own text, kept separate from the Store's labels.
        let why = text.lines().find_map(|line| line.trim_start().strip_prefix("why:"))
            .and_then(|line| line.split('#').next())
            .map(|s| s.trim().chars().filter(|c| matches!(c, ' '..='~' | '’' | '·')).take(96).collect::<String>())
            .filter(|s| !s.is_empty());
        Some(Self { caps, why })
    }
}

/// The same immutable snapshot is used for review and the install receipt.
/// Never compare another publisher's app just because it shares a package ID.
pub struct Review {
    pub key: String,
    pub title: String,
    pub repo: String,
    pub release: String,
    pub replace: bool,
    pub declaration: Option<Declaration>,
    pub previous: Option<Vec<String>>,
}

impl Review {
    pub fn changes(&self) -> Option<(Vec<&str>, Vec<&str>)> {
        let now = &self.declaration.as_ref()?.caps;
        let previous = self.previous.as_ref()?;
        let added = now.iter().filter(|cap| !previous.contains(cap)).map(String::as_str).collect();
        let removed = previous.iter().filter(|cap| !now.contains(cap)).map(String::as_str).collect();
        Some((added, removed))
    }

    pub(super) fn previous(repo: &str, receipt: Option<&Receipt>) -> Option<Vec<String>> {
        receipt.filter(|r| r.repo.eq_ignore_ascii_case(repo))?.caps.clone()
    }

    /// Only the worker waits. The payload stays here (or staged in APPSTORE
    /// for a bundle) and cannot be swapped by another selection. Dropping
    /// the one-use sender cancels the install, including when Store closes.
    pub(crate) fn confirm(self, tx: &Sender<WorkerMsg>) -> Result<Option<Vec<String>>, String> {
        let caps = self.declaration.as_ref().map(|d| d.caps.clone());
        let (approve, answer) = mpsc::channel();
        tx.send(WorkerMsg::Review { details: self, approve }).map_err(|_| "Install canceled")?;
        answer.recv().map_err(|_| "Install canceled")?;
        Ok(caps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_readable_explicit_declarations_describe_the_download() {
        let declaration = Declaration::parse("caps: mic, audio-out\ncaps: mic\nwhy: To record. # note");
        assert_eq!(declaration, Some(Declaration {
            caps: vec!["mic".into(), "audio-out".into()], why: Some("To record.".into()),
        }));
        assert_eq!(Declaration::parse("caps:").unwrap().caps, Vec::<String>::new());
        for manifest in ["# caps:", "why: missing list", "caps: net \0", &"caps: ".repeat(MANIFEST_MAX)] {
            assert!(Declaration::parse(manifest).is_none());
        }
    }

    #[test]
    fn compare_only_known_declarations_from_the_same_publisher() {
        let previous = Receipt {
            repo: "owner/app".into(), version: "v1".into(), commit: None,
            digest: "a".repeat(64), bytes: 200, installed_bytes: 200, verified: true, fresh_only: false,
            caps: Some(vec!["net".into(), "mic".into()]),
        };
        let mut review = Review {
            key: "app".into(), title: "App".into(), repo: "Owner/app".into(), release: "v2".into(),
            replace: true, declaration: Declaration::parse("caps: mic camera"),
            previous: Review::previous("Owner/app", Some(&previous)),
        };
        assert_eq!(review.changes(), Some((vec!["camera"], vec!["net"])));
        review.declaration = Declaration::parse("caps: mic net");
        assert_eq!(review.changes(), Some((vec![], vec![])));
        review.declaration = Declaration::parse("caps:");
        assert_eq!(review.changes(), Some((vec![], vec!["net", "mic"])));
        review.declaration = None;
        assert_eq!(review.changes(), None);
        review.declaration = Declaration::parse("caps: mic");
        review.previous = Review::previous("different/app", Some(&previous));
        assert_eq!(review.changes(), None);
        assert_eq!(Review::previous("owner/app", None), None);
    }
}
