//! mac (`VICTORY_LANDER=2`, log only, no switch; 1 December): of the title
//! copies that wait for a flight that may write their destination ("title
//! copy or fill", `relay::title_copy_into`; with `VICTORY_RELAY_GPU_COPIES`
//! those left on the CPU, mostly "a landing writes it": a copy that is not
//! aliased, or what a landing lands), how many met only flights that in the
//! end wrote nothing there: their exact write set at the look (declared
//! ranges, marked pages, lands, bottom-of-pipe writes) does not meet the
//! destination. Those are what a go-ahead-and-check rule (copy now, check
//! at the look, redo or merge on an overlap) would win; a met flight whose
//! exact set meets it would be a redo. Met only through title-memory
//! programs' reach: their pages land after the look, not known there.
//!
//! Its own file and log part ([`line_part`]) so the relay's long format
//! strings and counter arrays stay as other changes left them.

use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU64};

use super::{Flight, Line, touches, writes};

/// A wait being checked: the destination, the flights met not looked at
/// yet, and what the looked ones showed.
struct Check {
    d: (usize, usize),
    waiting: Vec<u64>,
    wrote: bool,
    programs: bool,
}

static PENDING: Mutex<Vec<Check>> = Mutex::new(Vec::new());
/// Whether [`PENDING`] may hold a check (asked without its lock).
static ANY: AtomicBool = AtomicBool::new(false);

/// Since the last line: waits checked, of them every flight met wrote
/// nothing there, one wrote there, met (beyond that) only through
/// programs' reach, a met flight never looked at (landed by hand, lost).
static COUNTS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
const CHECKED: usize = 0;
const NOTHING: usize = 1;
const WROTE: usize = 2;
const PROGRAMS: usize = 3;
const UNSEEN: usize = 4;
/// [`COUNTS`] since the start (tests).
static ALL: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

fn count(at: usize) {
    COUNTS[at].fetch_add(1, Relaxed);
    ALL[at].fetch_add(1, Relaxed);
}

fn finish(c: &Check) {
    count(CHECKED);
    count(if c.wrote {
        WROTE
    } else if c.programs {
        PROGRAMS
    } else {
        NOTHING
    });
}

/// Whether looked flight `f`'s exact write set meets `[a, b)` (its landing
/// included: lands, bottom-of-pipe writes).
fn wrote(f: &Flight, (a, b): (usize, usize)) -> bool {
    touches(&f.written, a, b) || touches(&f.landing, a, b)
}

/// Before `title_copy_into`'s wait for destination `d` (under `l`, the
/// line): the flights it meets noted, those looked at judged now.
pub(super) fn before(l: &Line, d: (usize, usize)) {
    let mut c = Check { d, waiting: Vec::new(), wrote: false, programs: false };
    for f in l.flights.iter().filter(|f| writes(f, d)) {
        if !f.looked {
            c.waiting.push(f.seq);
        } else if wrote(f, d) {
            c.wrote = true;
        } else {
            c.programs = true;
        }
    }
    if c.waiting.is_empty() && !c.wrote && !c.programs {
        return;
    }
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).push(c);
    ANY.store(true, Relaxed);
}

/// Flight `f`'s look is done (`relay::looked`, under the line's lock, its
/// exact write set in place): the checks waiting for it.
pub(super) fn looked(f: &Flight) {
    if !ANY.load(Relaxed) {
        return;
    }
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    for c in pending.iter_mut().filter(|c| c.waiting.contains(&f.seq)) {
        c.waiting.retain(|&s| s != f.seq);
        if wrote(f, c.d) {
            c.wrote = true;
        } else if super::programs::meet(f, c.d.0, c.d.1) {
            c.programs = true;
        }
    }
}

/// After the wait (`waited`: it did wait): the checks finished, counted
/// (none if it did not wait); a flight still not looked at counts unseen.
pub(super) fn after(waited: bool) {
    if !ANY.load(Relaxed) {
        return;
    }
    let done = std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()));
    ANY.store(false, Relaxed);
    if !waited {
        return;
    }
    for c in &done {
        if c.waiting.is_empty() {
            finish(c);
        } else {
            count(CHECKED);
            count(UNSEEN);
        }
    }
}

/// Tests: (checked, nothing, wrote, programs, unseen) since the start.
#[cfg(test)]
pub(crate) fn counts() -> [u64; 5] {
    ALL.each_ref().map(|n| n.load(Relaxed))
}

/// The `=2` relay line's part (appended after the others), per frame.
pub(crate) fn line_part(frames: f64) -> String {
    let f = frames.max(1.0);
    let c = COUNTS.each_ref().map(|n| n.swap(0, Relaxed) as f64 / f);
    format!(
        "; title copies that waited for a flight writing their destination, checked at its look (log only): {:.2}, \
         every flight met wrote nothing there {:.2} (go-ahead-and-check would pass), one wrote there {:.2}, met only \
         through title-memory programs' reach {:.2}, a flight not looked at {:.2}",
        c[CHECKED], c[NOTHING], c[WROTE], c[PROGRAMS], c[UNSEEN],
    )
}
