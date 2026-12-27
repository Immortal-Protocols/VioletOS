#[derive(Clone, Copy)]
pub(super) struct Context {
    pub(super) owner: u32,
    pub(super) handle: u32,
    pub(super) hidden: u32,
    q: usize,
    pa: u32,
    target: layout::Span,
    lease: Lease,
    layout: Layout,
    atlas: atlas::Atlas,
    /// Where the installed commands name the picture's place (gpu_direct.rs);
    /// 0: a draw always goes to the target.
    store: u32,
    /// The first row of the screen its picture covers, if it may go there.
    top: Option<u32>,
    /// The surface the draw goes to, 1 to 3; 0: the target, as signed.
    surface: u32,
    /// A draw of it failed: it can only be destroyed.
    lost: bool,
}
impl Context {
    pub(super) const EMPTY: Self = Self {
        owner: 0,
        handle: 0,
        hidden: 0,
        q: 0,
        pa: 0,
        target: layout::Span::ZERO,
        lease: Lease {
            slots: 0,
            pool: 0,
            borrowed: 0,
        },
        layout: Layout::EMPTY,
        atlas: atlas::Atlas::EMPTY,
        store: 0,
        top: None,
        surface: 0,
        lost: false,
    };

    fn owns(&self, client: u32, handle: u32) -> bool {
        client != 0 && self.owner == client && self.handle == handle && !self.lost
    }
    fn stage(&mut self, va: u32, bytes: &[u8]) -> bool {
        if bytes.len() > 65536 || !self.layout.accepts(va, bytes) {
            return false;
        }
        let r = self.layout.uploads[4];
        !self.layout.paired
            || !r.contains(va, bytes.len() as u32)
            || self.atlas.stage(va - r.start, bytes.len() as u32, r.len)
    }
    fn first_command(&self) -> Option<usize> {
        if self.layout.paired {
            self.atlas.first_command(self.layout.uploads[4].len)
        } else {
            Some(0)
        }
    }
    fn completed(&mut self) {
        if self.layout.paired {
            self.atlas.complete();
        }
    }
    // Forget GPU progress before any reset attempt. Keep ownership and
    // allocations intact until the queue is verified quiescent.
    pub(super) fn invalidate(&mut self) {
        self.atlas = atlas::Atlas::EMPTY;
    }
    /// No draw of it starts again, and no table of it names a screen surface.
    /// Only while the GPU is halted (gpu_recover.rs).
    pub(super) fn lose(&mut self) {
        self.invalidate();
        if self.owner != 0 {
            self.unlink();
            self.lost = true;
        }
    }
    fn release_after_wipe(&mut self) {
        *self = Self::EMPTY;
    }
}
