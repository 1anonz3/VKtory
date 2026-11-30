//! What of a shader-visible heap went to vkback.
//!
//! The D3D12 path tells vkback a slot the title wrote from its host heap: `descriptor::mirror`
//! (descriptor.rs, for `Create*View`, `CopyDescriptors*`) and `sync_heaps` (bytes the title copied
//! into a placed heap) hand the slot to `HostHeap::mirror` (host.rs), which sends its words with
//! `record::slot` when they hold a view, and once more when a slot it had made no longer does
//! (so vkback nulls it). Standalone there is no host heap: it is made by the first draw that binds
//! the heap (`Heap::host`), and the standalone binding never asks for it (`draw.rs` `bind`). So
//! until 2026-11-27 every slot only a heap index names stayed unwritten in vkback (the world's
//! culling read its instance buffer, slot 17, as 0: vk44, vk46), creations queued in
//! `Heap::pending` without end, and `sync_heaps` skipped every heap. This is that bookkeeping
//! without a host heap: the words of each slot as `sync_heaps` last saw them (`copied::Copied`),
//! and which slots last went out holding a view. A heap has it from its creation on
//! (`create_heap`).
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

/// Since the last frame line: slots sent holding a view; slots sent once more because the view
/// they held went (vkback nulls them); slots past the heap's end, not sent.
pub(crate) static SENT: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
const VIEWS: usize = 0;
const NULLED: usize = 1;
const PAST_END: usize = 2;

/// Stripes of slot locks ([`SentSlots::send`]).
const STRIPES: usize = 256;

pub(crate) struct SentSlots {
    count: u32,
    /// The records as `sync_heaps` last saw them ([`super::copied::Copied`]).
    copied: Mutex<Vec<u8>>,
    /// A bit per slot: the words last sent for it held a view.
    sent: Vec<AtomicU64>,
    /// Held while a slot's words are read and sent: the title's thread (`mirror`) and the sync
    /// may send one slot at once, and the words read last must be the ones sent last (vkback
    /// keeps the latest it is sent of each slot, `record::slot`'s loose map).
    locks: [Mutex<()>; STRIPES],
    /// Whether `sync_heaps` has read the whole heap once ([`SentSlots::first_look`]).
    looked: AtomicBool,
}

impl SentSlots {
    pub(crate) fn new(count: u32) -> Self {
        SentSlots {
            count,
            copied: Mutex::new(Vec::new()),
            sent: (0..count.div_ceil(64)).map(|_| AtomicU64::new(0)).collect(),
            locks: std::array::from_fn(|_| Mutex::new(())),
            looked: AtomicBool::new(false),
        }
    }

    /// The heap's slots.
    pub(crate) fn count(&self) -> u32 {
        self.count
    }

    /// The records last seen, held ([`super::sync_heaps`]).
    pub(crate) fn copied_begin(&self, step: usize) -> super::copied::Copied<'_> {
        super::copied::Copied::of(&self.copied, self.count, step)
    }

    /// True once: the first `sync_heaps` of a placed heap reads all of it, not only what the
    /// write watch says was written since the heap was made. The title may have put records
    /// into that memory before it made the heap there, and the console's GPU reads what is in
    /// memory. (The D3D12 path has the same gap: its host heap replays only the creations
    /// queued before it was made.) One pass over the heap: 14 ms for 1.2M slots (vkback's own
    /// whole-heap read, vk47).
    pub(crate) fn first_look(&self) -> bool {
        !self.looked.swap(true, Relaxed)
    }

    /// Slot `index`, at `handle`, to vkback as `HostHeap::mirror` sends it (host.rs, the
    /// `crate::vklive::on() && tag == VIEW_TAG` send, and the one for a made slot that no longer
    /// shows a view): its words when they hold a view; once more when the last words sent held
    /// one and these do not. Empty slots never sent stay out (most of a written page).
    pub(crate) fn send(&self, index: u32, handle: u64) {
        if index >= self.count {
            if SENT[PAST_END].fetch_add(1, Relaxed) == 0 {
                tracing::warn!(index, count = self.count, "standalone: a slot past its heap's end is not sent to vkback (counted)");
            }
            return;
        }
        let _held = self.locks[index as usize % STRIPES].lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: the handle is a descriptor slot in title memory, at least 16 bytes.
        let words = unsafe { (handle as *const [u32; 3]).read_unaligned() };
        if let Some(nulled) = self.note(index, words[0] == super::VIEW_TAG) {
            SENT[if nulled { NULLED } else { VIEWS }].fetch_add(1, Relaxed);
            crate::record::slot(handle, words);
        }
    }

    /// Notes what slot `index` holds now (a view or not): whether to send it, and if so whether
    /// it is sent to null a view sent before.
    fn note(&self, index: u32, view: bool) -> Option<bool> {
        let bit = 1u64 << (index % 64);
        let word = &self.sent[index as usize / 64];
        let was = if view { word.fetch_or(bit, Relaxed) } else { word.fetch_and(!bit, Relaxed) } & bit != 0;
        (view || was).then_some(!view)
    }
}

/// With the frame line: what went to vkback per frame over `frames`.
pub(crate) fn line(frames: f64) {
    let [views, nulled, past] = [0, 1, 2].map(|i| SENT[i].swap(0, Relaxed));
    if views + nulled + past == 0 {
        return;
    }
    tracing::info!(
        "standalone: heap slots sent to vkback per frame: {:.0} holding a view, {:.1} nulled (their view went); {} past a heap's end not sent",
        views as f64 / frames,
        nulled as f64 / frames,
        past
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_are_sent_and_a_slot_that_lost_its_view_once_more() {
        let s = SentSlots::new(130);
        // Never sent and empty: stays out.
        assert_eq!(s.note(129, false), None);
        // A view: sent, every time it is written.
        assert_eq!(s.note(129, true), Some(false));
        assert_eq!(s.note(129, true), Some(false));
        // Its view went: sent once to null it, then left out.
        assert_eq!(s.note(129, false), Some(true));
        assert_eq!(s.note(129, false), None);
        // Neighbours in the same word are their own.
        assert_eq!(s.note(128, false), None);
    }

    #[test]
    fn the_first_look_is_whole_once() {
        let s = SentSlots::new(4);
        assert!(s.first_look());
        assert!(!s.first_look());
    }
}
