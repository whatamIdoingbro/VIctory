//! mac (`VICTORY_LANDER=verify2`, the boat's 89 pages, 1 December): marked
//! pages outside a submission's plan that lie past the end of a view the
//! look declared on the same copy, in a run of pages that starts at that
//! view's last page or the page after it. They are the marks of stores past
//! the view's end: the shader marks every store, `base + ((phase + x) >> 16)`
//! from the view's first byte (`victory_shader` `mark_view_write`), and the
//! host drops a store past a table or heap view's `NumElements`
//! (`crate::past_end_probe`, measured for raw, typed and typed-atomic views;
//! the console's buffer instructions drop them as well, by the range check
//! against the descriptor's record count). Nothing was written there, so
//! the relay's order is not at risk through them.
//!
//! verify2's (b) ("submissions that wrote outside what the relay planned",
//! must be 0) leaves such pages out, and this part counts them:
//! - on an aliased copy (the copy is title memory; no copy-back compares
//!   anything): by position only;
//! - on a copy that is not aliased: only where the plain landing's marked
//!   copy-back compared the page and the GPU had changed no byte of it
//!   ([`super::verify_changed`]). A page with GPU bytes stays in (b) and is
//!   counted here as well (must be 0: a store past the end that landed, or
//!   a copy whose bytes were not current there); a page the copy-back did
//!   not compare (the title wrote it since, say) stays in (b).
//!
//! `VICTORY_VERIFY_PAST_END=0` counts them but leaves (b) as before.
//! Own file, warning line and line part, so the verify2 line's long format
//! string stays as other changes left it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use crate::shadow::Shadow;

const PAGE: usize = crate::watch::PAGE;

/// Pages (by first byte) the plain landing's copy-backs compared since the
/// last [`take_compared`].
static COMPARED: Mutex<BTreeSet<usize>> = Mutex::new(BTreeSet::new());

/// Since the last line: pages left out of (b) on aliased copies, and
/// compared and unchanged on copies that are not; pages kept in (b) with GPU
/// bytes, and not compared; submissions with such pages.
static STATS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
/// The same over the run (tests).
static ALL: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
const ALIASED: usize = 0;
const EQUAL: usize = 1;
const GPU: usize = 2;
const UNCOMPARED: usize = 3;
const SUBMISSIONS: usize = 4;

/// Warning lines given (a few a run).
static LINES: AtomicU64 = AtomicU64::new(0);
const MOST_LINES: u64 = 4;

/// Whether (b) leaves the pages out: unless `VICTORY_VERIFY_PAST_END=0`.
fn leave_out() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    #[cfg(test)]
    if let Some(on) = FORCED.with(std::cell::Cell::get) {
        return on;
    }
    *ON.get_or_init(|| std::env::var("VICTORY_VERIFY_PAST_END").map(|v| v.trim() != "0").unwrap_or(true))
}

#[cfg(test)]
thread_local! {
    /// Tests: [`leave_out`]'s answer on this thread.
    pub(crate) static FORCED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// From [`super::verify_changed`]: the copy-back compared the copy's bytes
/// at title `[at, at + len)` with what they were.
pub(crate) fn compared(at: usize, len: usize) {
    if len == 0 {
        return;
    }
    let mut c = COMPARED.lock().unwrap_or_else(|e| e.into_inner());
    for page in at / PAGE..(at + len).div_ceil(PAGE) {
        c.insert(page * PAGE);
    }
}

/// The pages compared since the last call (verify_landed's, one landing).
pub(crate) fn take_compared() -> BTreeSet<usize> {
    std::mem::take(&mut *COMPARED.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Of a copy's marked pages `marked` (first bytes, in order, no two alike)
/// those the plan does not cover (`covered` false) in a run that starts at
/// a declared range's last page or the page after it and goes on page by
/// page (pages the plan covers carry the run on): each with that range.
fn past_runs(marked: &[usize], declared: &[(usize, usize)], covered: impl Fn(usize) -> bool) -> Vec<(usize, (usize, usize))> {
    let start = |p: usize| {
        declared
            .iter()
            .copied()
            .filter(|&(a, b)| {
                let last = b.saturating_sub(1) / PAGE * PAGE;
                a < b && a <= p && (last == p || last + PAGE == p)
            })
            .max_by_key(|r| r.1)
    };
    let mut out = Vec::new();
    let mut run: Option<(usize, (usize, usize))> = None;
    for &p in marked {
        let inside = covered(p);
        let follows = run.filter(|&(next, _)| next == p).map(|(_, r)| r);
        let from = follows.or_else(|| if inside { None } else { start(p) });
        run = from.map(|r| (p + PAGE, r));
        if let (Some(r), false) = (from, inside) {
            out.push((p, r));
        }
    }
    out
}

/// The pages (b) leaves out: `(copy, first byte of the page cut to it)`.
#[derive(Default)]
pub(crate) struct LeftOut(BTreeSet<(usize, usize)>);

impl LeftOut {
    pub(crate) fn has(&self, copy: &Arc<Shadow>, x: usize) -> bool {
        self.0.contains(&(Arc::as_ptr(copy) as usize, x))
    }
}

/// verify2 for submission `value`: its copies, marked pages and declared
/// ranges by copy (the look's), `covered` (the plan covers a page cut to
/// its copy), the words the plain landing took from the GPU by page and the
/// pages its copy-backs compared. Counts the pages past a declared range's
/// end; the ones (b) leaves out.
pub(crate) fn split(
    value: u64,
    copies: &[(Arc<Shadow>, Vec<(usize, usize)>)],
    marked: &HashMap<usize, Vec<usize>>,
    declared: &HashMap<usize, Vec<(usize, usize)>>,
    covered: impl Fn(usize, usize) -> bool,
    changed: &BTreeMap<usize, super::Words>,
    compared: &BTreeSet<usize>,
) -> LeftOut {
    let mut out = LeftOut::default();
    let mut counts = [0u64; 4];
    // The first run's detail: copy, aliased, range, first and last page, pages.
    let mut first: Option<(u64, u64, bool, (usize, usize), usize, usize, usize)> = None;
    for (copy, _) in copies {
        let key = Arc::as_ptr(copy) as usize;
        let (Some(pages), Some(ranges)) = (marked.get(&key), declared.get(&key)) else {
            continue;
        };
        let (start, len) = copy.range();
        let (start, end) = (start as usize, (start + len) as usize);
        let mut pages = pages.clone();
        pages.sort_unstable();
        pages.dedup();
        let mut ranges = ranges.clone();
        ranges.sort_unstable();
        let cut = |p: usize| (p.max(start), (p + PAGE).min(end));
        let aliased = copy.is_aliased();
        for (p, range) in past_runs(&pages, &ranges, |p| {
            let (x, y) = cut(p);
            x >= y || covered(x, y)
        }) {
            let (x, y) = cut(p);
            let gpu = changed.get(&p).is_some_and(|bits| {
                let (d, e) = ((x % PAGE) / 4, (y - 1) % PAGE / 4);
                (d..=e).any(|d| bits[d / 64] >> (d % 64) & 1 == 1)
            });
            let kind = if aliased {
                ALIASED
            } else if gpu {
                GPU
            } else if compared.contains(&p) {
                EQUAL
            } else {
                UNCOMPARED
            };
            counts[kind] += 1;
            if matches!(kind, ALIASED | EQUAL) && leave_out() {
                out.0.insert((key, x));
            }
            if first.is_none() {
                first = Some((start as u64, len, aliased, range, p, p, 1));
            } else if let Some((.., r, _, last, n)) = &mut first
                && *r == range
                && *last + PAGE == p
            {
                (*last, *n) = (p, *n + 1);
            }
        }
    }
    if counts.iter().all(|&n| n == 0) {
        return out;
    }
    for (k, n) in counts.into_iter().enumerate() {
        STATS[k].fetch_add(n, Relaxed);
        ALL[k].fetch_add(n, Relaxed);
    }
    STATS[SUBMISSIONS].fetch_add(1, Relaxed);
    ALL[SUBMISSIONS].fetch_add(1, Relaxed);
    if let Some((start, len, aliased, (a, b), from, last, n)) = first
        && LINES.fetch_add(1, Relaxed) < MOST_LINES
    {
        tracing::warn!(
            value,
            copy = format_args!("{start:#x}+{len:#x}"),
            aliased,
            view = format_args!("{a:#x}..{b:#x} ({} bytes)", b - a),
            pages = format_args!("{from:#x}..{:#x} ({n} pages, to {:.2} times the view's size from its first byte)", last + PAGE, (last + PAGE - a) as f64 / (b - a).max(1) as f64),
            left_out = counts[ALIASED] + counts[EQUAL],
            with_gpu_bytes = counts[GPU],
            not_compared = counts[UNCOMPARED],
            "VICTORY_LANDER=verify2: marked pages past the end of a declared view of their copy (stores past the \
             view's end, which the host drops; left out of (b) where aliased, or compared and unchanged)"
        );
    }
    out
}

/// The verify2 line's part (per frame).
pub(crate) fn verify_part(frames: f64) -> String {
    let f = frames.max(1.0);
    let s: Vec<f64> = STATS.iter().map(|a| a.swap(0, Relaxed) as f64 / f).collect();
    format!(
        "; marked pages past a declared view's end on its copy (stores past the end; the host drops them): {:.1} left \
         out of (b){} ({:.1} on aliased copies, by position; {:.1} compared and unchanged) in {:.2} submissions; kept \
         in (b): {:.2} with bytes the landing took from the GPU (must be 0), {:.2} not compared",
        s[ALIASED] + s[EQUAL],
        if leave_out() { "" } else { " (VICTORY_VERIFY_PAST_END=0: counted in (b) too)" },
        s[ALIASED],
        s[EQUAL],
        s[SUBMISSIONS],
        s[GPU],
        s[UNCOMPARED],
    )
}

/// Tests: the counts over the run (aliased, equal, with GPU bytes, not
/// compared, submissions).
#[cfg(test)]
pub(crate) fn counted() -> [u64; 5] {
    ALL.each_ref().map(|a| a.load(Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run starts at a declared range's last page or the page after it and
    /// goes on page by page, across pages the plan covers; a page past a gap,
    /// or one with no declared range ending just below, is not in it.
    #[test]
    fn relay_past_end_runs_start_after_a_declared_range() {
        let p = |n: usize| 0x7000_0000 + n * PAGE;
        // A view on pages 0 and 1 (ends inside page 1), covered by the plan;
        // pages 2, 3 outside, 4 covered (another view), 5 outside, 7 outside.
        let declared = [(p(0) + 0x100, p(1) + 0x9b40)];
        let covered = |x: usize| x == p(0) || x == p(1) || x == p(4);
        let marked = [p(0), p(1), p(2), p(3), p(4), p(5), p(7)];
        let got: Vec<usize> = past_runs(&marked, &declared, covered).into_iter().map(|(x, _)| x).collect();
        assert_eq!(got, [p(2), p(3), p(5)], "the run after the view, across page 4; page 7 is past a gap");
        // The view's last page itself outside the plan starts the run there.
        let got: Vec<usize> = past_runs(&marked, &declared, |x| x == p(0)).into_iter().map(|(x, _)| x).collect();
        assert_eq!(got, [p(1), p(2), p(3), p(4), p(5)]);
        // No declared range below: nothing.
        assert!(past_runs(&marked, &[(p(9), p(10))], |_| false).is_empty());
        // A range that ends two pages below does not start a run.
        assert!(past_runs(&[p(3)], &declared, |_| false).is_empty());
        // Of two ranges ending in the same page, the one reaching furthest.
        let two = [(p(0), p(1) + 4), (p(1), p(1) + 0x8000)];
        assert_eq!(past_runs(&[p(2)], &two, |_| false), [(p(2), (p(1), p(1) + 0x8000))]);
    }
}
