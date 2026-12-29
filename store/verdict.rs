//! Binary projection of the offline decisions. Checked by both Runtime
//! and the catalogue reader after signature verification.
#[derive(Clone, Copy)]
pub struct Verdicts<'a> {
    pub sequence: u64,
    reviewed: &'a [u8],
    revoked: &'a [u8],
}

pub const MAX: usize = 16 + 512 * 40;

impl<'a> Verdicts<'a> {
    pub fn parse(bytes: &'a [u8]) -> Option<Self> {
        if bytes.len() < 16 || bytes.len() > MAX || &bytes[..4] != b"VVT1" {
            return None;
        }
        let sequence = u64::from_le_bytes(bytes[4..12].try_into().ok()?);
        let reviewed = u16::from_le_bytes(bytes[12..14].try_into().ok()?) as usize;
        let revoked = u16::from_le_bytes(bytes[14..16].try_into().ok()?) as usize;
        if sequence == 0 || bytes.len() != 16 + (reviewed + revoked) * 40 {
            return None;
        }
        let (reviewed, revoked) = bytes[16..].split_at(40 * reviewed);
        for (i, row) in bytes[16..].chunks_exact(40).enumerate() {
            let repo = row[..8] != [0; 8];
            let hash = row[8..] != [0; 32];
            let invalid = if i < reviewed.len() / 40 {
                !repo || !hash
            } else {
                repo == hash
            };
            if invalid {
                return None;
            }
        }
        Some(Self {
            sequence,
            reviewed,
            revoked,
        })
    }

    pub fn blocks(self, repo: Option<u64>, hash: &[u8; 32]) -> bool {
        self.revoked.chunks_exact(40).any(|row| {
            (row[8..] != [0; 32] && &row[8..] == hash)
                || repo.is_some_and(|id| id != 0 && row[..8] == id.to_le_bytes())
        })
    }

    pub fn reviewed(self, repo: u64, hash: &[u8; 32]) -> bool {
        !self.blocks(Some(repo), hash)
            && self
                .reviewed
                .chunks_exact(40)
                .any(|row| row[..8] == repo.to_le_bytes() && &row[8..] == hash)
    }

    /// A newer offline signature may change marks, never remove a block.
    /// A tie must represent exactly the same decisions.
    pub fn follows(self, old: Self) -> bool {
        if self.sequence == old.sequence {
            return self.reviewed == old.reviewed && self.revoked == old.revoked;
        }
        self.sequence > old.sequence
            && old
                .revoked
                .chunks_exact(40)
                .all(|row| self.revoked.chunks_exact(40).any(|new| new == row))
    }
}
