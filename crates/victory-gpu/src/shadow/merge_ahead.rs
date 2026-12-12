//! mac (1 December, `VICTORY_LANDER=2` with `VICTORY_RELAY_REFRESH_AHEAD=1`,
//! `crate::host::relay::refresh_ahead`): a refresh of a range that flights in
//! the air may write, where the title wrote pages since, puts into the copy
//! only the bytes the title changed, and stores nothing else: what the GPU
//! writes there meanwhile stays, whenever it writes it. After notmytempo
//! (ryriiiigh) shadow.rs `merge_under_writes` and `merge_changed_bytes`
//! (`VICTORY_LATE_WAIT=2`, `late_exact`): the same split of a page into the
//! title's bytes and the GPU's, by the copy's bytes from before.
//!
//! The bytes from before (what the copy held before the flights wrote it, and
//! what the landing's copy-back compares the copy with to find the GPU's
//! bytes) are, per page the title changed:
//!
//! - the snapshot a declaration without marks took (`Shadow::writing`), when
//!   one segment holds the whole piece; or
//! - the bytes the page held when the title first wrote it after its take,
//!   saved because the page was armed for a marked write
//!   (`crate::watch::Tracked::saved`).
//!
//! Where the title changed a byte (title memory differs from the bytes from
//! before) the title's byte goes into the copy, and into the bytes from
//! before, so that the copy-back does not take it for the GPU's (and put it
//! back over a later title write). Every other byte of the copy is left as
//! it is: the GPU's, or the one from before. A page with both forms, a
//! snapshot in spans (`VICTORY_SNAPSHOT_SPANS`), copy-back spans
//! (`VICTORY_COPY_BACK_SPANS`), a page taken early or a page that cannot be
//! read: no merge (the caller waits). A changed page with neither form: left
//! to the ordinary refresh if the caller allows it (`plain`), else no merge.

use std::sync::atomic::Ordering;

use super::Shadow;
use crate::watch::PAGE;

/// What [`Shadow::merge_ahead`] did (or, dry, would do).
#[derive(Default, Debug)]
pub(crate) struct Merged {
    /// Changed pages (pieces) with bytes from before: merged.
    pub(crate) pages: u64,
    /// Bytes put into the copy (the title changed them).
    pub(crate) bytes: u64,
    /// Of those, bytes the copy already held otherwise than before: the GPU
    /// wrote them first, and the title's later byte went over it.
    pub(crate) both: u64,
    /// Changed pieces with no bytes from before (title addresses): left to
    /// the ordinary refresh (only with `plain`).
    pub(crate) plain: Vec<(usize, usize)>,
}

/// Where a piece's bytes from before are.
enum Before {
    /// Snapshot segment `i`.
    Snapshot(usize),
    /// The page's saved bytes.
    Saved,
}

impl Shadow {
    /// The merge of `[from, to)` (title addresses) described in the module
    /// note, under the copy's `widened_source` (as a refresh and every
    /// copy-back hold it) and its snapshot's lock. `dry`: only whether it
    /// can be done (nothing changes). `plain`: a changed page with no bytes
    /// from before is left to the ordinary refresh ([`Merged::plain`]);
    /// without it, no merge. `None`: no merge (or, not dry, the merge of a
    /// piece could not be done; the pieces before it are merged, each one
    /// whole, which a later refresh or copy-back takes as it is).
    pub(crate) fn merge_ahead(&self, from: usize, to: usize, dry: bool, plain: bool) -> Option<Merged> {
        if self.aliased || crate::mac_switches::copy_back_spans() {
            return None;
        }
        let t = self.tracked.as_ref()?;
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let (from, to) = (from.max(start), to.min(end));
        let mut merged = Merged::default();
        if from >= to {
            return Some(merged);
        }
        let _source = self.widened_source.lock().unwrap_or_else(|e| e.into_inner());
        let mut before = self.before.lock().unwrap_or_else(|e| e.into_inner());
        if !before.2.is_empty() {
            return None;
        }
        // Each changed page's piece and where its bytes from before are.
        let mut work: Vec<(usize, usize, Before)> = Vec::new();
        for index in t.changed_pages(from, to) {
            let (a, b) = ((index * PAGE).max(from), ((index + 1) * PAGE).min(to));
            if self.kept_early(a) {
                return None;
            }
            let (oa, ob) = (a - start, b - start);
            let segment = before.0.iter().position(|(at, bytes)| *at <= oa && ob <= at + bytes.len());
            match (segment, t.has_saved(index)) {
                (Some(i), false) => work.push((a, b, Before::Snapshot(i))),
                (None, true) => work.push((a, b, Before::Saved)),
                (None, false) if plain => merged.plain.push((a, b)),
                _ => return None,
            }
        }
        if dry {
            merged.pages = work.len() as u64;
            return Some(merged);
        }
        let mut title = Vec::new();
        for (a, b, source) in work {
            let n = b - a;
            title.resize(n, 0);
            if !crate::host::read_into(a as *const u8, &mut title) {
                return None;
            }
            // SAFETY: `[a, b)` is inside the copy's mapping. The GPU may be
            // writing other bytes of it: only differing runs are stored.
            let dst = unsafe { self.data.add(a - start) };
            let (bytes, both) = match source {
                Before::Snapshot(i) => {
                    let (at, old) = &mut before.0[i];
                    let old = &mut old[a - start - *at..b - start - *at];
                    // SAFETY: as above.
                    let done = unsafe { merge_into(dst, old, &title) };
                    old.copy_from_slice(&title);
                    done
                }
                Before::Saved => {
                    let page = a / PAGE * PAGE;
                    let saved = t.saved_now(a / PAGE)?;
                    // SAFETY: as above.
                    let done = unsafe { merge_into(dst, &saved[a - page..b - page], &title) };
                    // The saved bytes take the title's, as a refresh's copy
                    // does (`Shadow::copy`): equal where the title did not
                    // write, the title's where it did.
                    t.refreshed(a, &title);
                    done
                }
            };
            if bytes > 0 && self.has_widened.load(Ordering::Acquire) {
                self.refresh_widened(a, b);
            }
            merged.pages += 1;
            merged.bytes += bytes;
            merged.both += both;
        }
        Some(merged)
    }
}

/// Stores into `dst` the runs of `title` that differ from `old` (one length),
/// and only those; returns the bytes stored and, of them, those where `dst`
/// already differed from `old` (the GPU wrote them before).
///
/// # Safety
/// `dst` has `title.len()` writable bytes; other writers there (the GPU)
/// write bytes of their own.
unsafe fn merge_into(dst: *mut u8, old: &[u8], title: &[u8]) -> (u64, u64) {
    let n = title.len().min(old.len());
    let (mut bytes, mut both) = (0u64, 0u64);
    let mut i = 0;
    while i < n {
        while i + 8 <= n && title[i..i + 8] == old[i..i + 8] {
            i += 8;
        }
        while i < n && title[i] == old[i] {
            i += 1;
        }
        let at = i;
        while i < n && title[i] != old[i] {
            // SAFETY: inside `dst` (the caller's promise).
            if unsafe { dst.add(i).read_volatile() } != old[i] {
                both += 1;
            }
            i += 1;
        }
        if i > at {
            // SAFETY: as above; the run is inside `title` and `dst`.
            unsafe { std::ptr::copy_nonoverlapping(title.as_ptr().add(at), dst.add(at), i - at) };
            bytes += (i - at) as u64;
        }
    }
    (bytes, both)
}

#[cfg(test)]
mod tests {
    #[test]
    fn merge_into_stores_only_the_title_bytes_and_counts_the_gpu_ones_under_them() {
        let old = vec![1u8; 64];
        let mut title = old.clone();
        title[3] = 7;
        title[40..44].copy_from_slice(&[9; 4]);
        let mut copy = old.clone();
        copy[10] = 5; // the GPU's, beside
        copy[41] = 6; // the GPU's, under a title write
        // SAFETY: `copy` has 64 bytes.
        let (bytes, both) = unsafe { super::merge_into(copy.as_mut_ptr(), &old, &title) };
        assert_eq!((bytes, both), (5, 1));
        let mut want = old.clone();
        want[3] = 7;
        want[10] = 5;
        want[40..44].copy_from_slice(&[9; 4]);
        assert_eq!(copy, want, "the title's bytes in, the GPU's beside them kept, the title's over the GPU's");
    }
}
