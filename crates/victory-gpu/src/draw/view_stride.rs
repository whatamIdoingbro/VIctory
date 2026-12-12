//! mac (`VICTORY_LANDER=verify2`, the boat's 89 pages outside the relay's
//! plan, 30 November): a store by index through an unordered buffer view is
//! addressed and marked by the stride of the shader's used-resource entry,
//! the view's range by the element size in its descriptor. Where the
//! shader's stride is the larger one, stores (and their marks) reach past
//! the view's end. verify2 notes such views as they are declared
//! (`readable`), and its views line names the one ending below the first
//! page outside the plan ([`part`]): that, or none, tells the stride
//! mismatch from plain stores past a view's end.
//!
//! Its own file; `draw.rs` gets three lines. Nothing here runs without
//! verify2.

use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::Relaxed;

use victory_shader::UsedResource;

use crate::descriptor::View;

/// A view noted: title address, bytes, the view's element size, the
/// shader entry's stride.
type Noted = (u64, u64, u64, u32);

/// The last views noted, each once.
static NOTES: Mutex<Vec<Noted>> = Mutex::new(Vec::new());
const MOST: usize = 512;
/// Views noted over the run, and warning lines given (a few a run).
static COUNT: AtomicU64 = AtomicU64::new(0);
const MOST_LINES: u64 = 4;

fn note(notes: &mut Vec<Noted>, n: Noted) -> bool {
    if notes.contains(&n) {
        return false;
    }
    if notes.len() >= MOST {
        notes.remove(0);
    }
    notes.push(n);
    true
}

/// Of `notes`, one whose view ends in `(below, at]`.
fn ending(notes: &[Noted], below: u64, at: u64) -> Option<Noted> {
    notes.iter().copied().find(|&(a, n, ..)| below < a + n && a + n <= at)
}

/// An unordered view `view` declared for the used entry `u` (verify2 only).
pub(super) fn check(u: &UsedResource, view: &View) {
    if u.stride == 0 {
        return;
    }
    let Some((address, len, element)) = crate::descriptor::host::view_layout(view) else {
        return;
    };
    if u64::from(u.stride) <= element {
        return;
    }
    if !note(&mut NOTES.lock().unwrap_or_else(|e| e.into_inner()), (address, len, element, u.stride)) {
        return;
    }
    if COUNT.fetch_add(1, Relaxed) < MOST_LINES {
        tracing::warn!(
            range = format_args!("{address:#x}..{:#x}", address + len),
            bytes = len,
            view_element = element,
            shader_stride = u.stride,
            "view stride check: an unordered buffer view with a smaller element than the stride of the shader's \
             used-resource entry (stores by index go by the shader's stride and can reach past the view's end)"
        );
    }
}

/// The views line's part: the views noted over the run, and the one ending
/// in the page below title address `page` (or at it), if any.
pub(crate) fn part(page: u64) -> String {
    let notes = NOTES.lock().unwrap_or_else(|e| e.into_inner());
    let below = page.saturating_sub(crate::watch::PAGE as u64);
    let found = match ending(&notes, below, page) {
        Some((a, n, element, stride)) => {
            format!("one ends below the page: {a:#x}..{:#x} ({n} B), view element {element}, shader stride {stride}", a + n)
        }
        None => "none ends below the page".to_string(),
    };
    format!("{} noted, {found}", COUNT.load(Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Views are noted once, and found by the page their end lies below.
    #[test]
    fn view_stride_notes_a_view_once_and_finds_the_one_ending_below_a_page() {
        let mut n = Vec::new();
        assert!(note(&mut n, (0x1_0000, 0x800, 4, 128)));
        assert!(!note(&mut n, (0x1_0000, 0x800, 4, 128)));
        assert!(note(&mut n, (0x4_0000, 0x100, 16, 32)));
        assert_eq!(ending(&n, 0x1_0000, 0x2_0000), Some((0x1_0000, 0x800, 4, 128)));
        assert_eq!(ending(&n, 0x2_0000, 0x3_0000), None);
        assert_eq!(ending(&n, 0x4_0000, 0x4_0100), Some((0x4_0000, 0x100, 16, 32)));
    }
}
