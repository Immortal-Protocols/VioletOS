// The GPU service is serialized. This state belongs to ONE verified mesh
// context. Rebinding, suspension with release or driver restart discards it.
#[derive(Clone, Copy, Default)]
pub struct Atlas {
    written: u32,
    resident: bool,
}
impl Atlas {
    pub const EMPTY: Self = Self {
        written: 0,
        resident: false,
    };

    // Only a complete contiguous upload can supply a new image. A fresh
    // offset-zero write abandons an earlier incomplete transfer.
    pub fn stage(&mut self, offset: u32, len: u32, total: u32) -> bool {
        if len == 0
            || (offset | len) & 3 != 0
            || offset > total
            || len > total - offset
            || (offset != 0 && offset != self.written)
        {
            return false;
        }
        self.resident = false;
        self.written = offset + len;
        true
    }
    pub fn first_command(self, total: u32) -> Option<usize> {
        if total == 0 || self.written != total {
            None
        } else {
            Some(self.resident as usize)
        }
    }
    // Only after fence, idle, fault check, and verified root restoration.
    pub fn complete(&mut self) {
        self.resident = true;
    }
}
