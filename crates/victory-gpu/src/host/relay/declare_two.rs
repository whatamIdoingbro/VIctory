//! mac (`VICTORY_LANDER=2`, 1 December, helper prep129): a marked write
//! declared on a host copy that is not aliased while flights in the air may
//! write the copy, which `super::declare` still makes wait for the last of
//! them: mostly "a flight in the air declared on the copy" (two declarers,
//! `super::declare_all`), whose wait is often for a flight with title-memory
//! programs (they may write every copy until their look).
//!
//! What the later declaration needs from the flights before it [read]. Its
//! state on the copy is its pending range (counted per flight since prep79r)
//! and its armed pages with the bytes they saved (per copy, in the tracker,
//! `crate::watch::Tracked`). An earlier flight's landing touches the arming
//! only at the pages it copies back as marked (`Shadow::marked_pages`: each
//! unarmed, its saved bytes taken for the merge, the page guarded again), and
//! `Shadow::copy_back_or_not` disarms the whole copy only once nothing is
//! pending, which the later range is from its `writing_by` on. A marked
//! declared range goes back by its count alone (no snapshot, no bytes). The
//! programs' pages (`Shadow::copy_back_page`) skip a page the title wrote (the
//! only kind with saved bytes) but write the copy's page into title memory,
//! where the later flight's shaders may be writing it. An unmarked declaration
//! keeps a snapshot per copy (compared pieces, a store into the copy): not
//! handled here.
//!
//! So a later declaration none of whose pages (64 KiB, as armed) an earlier
//! flight's landing copies back as marked or programs' pages finds at its own
//! landing the arming and saved bytes the plain order would give it, whatever
//! the earlier flights declared. Before a flight's look its pages are known
//! only by its plan (the copy's ranges there; with programs their reach,
//! `super::programs::meet`, every copy if their table was not found); from
//! its look exactly ([`looked`]: the marked pages its landing copies back; the
//! programs' pages `VICTORY_RELAY_PROGRAMS_LANDING` found, not known without
//! it).
//!
//! **Counted always** (the `=2` relay line, [`line_part`]): of the
//! declarations that would wait, those whose pages meet no flight in the air
//! at once, only up to the looks, or at a landing (by what); and those whose
//! range the other declarers' declared ranges do not meet. With the switch off
//! the wait is as before (its looks, then the landing of the last flight that
//! may write the copy), judged between the two.
//!
//! **The rule** (`VICTORY_RELAY_DECLARE_TWO=1`, off by default): the
//! declaration waits only for the looks of the flights whose plans meet its
//! pages and for the landings of those whose pages meet them, then goes ahead.
//!
//! **Must be 0:** a declaration gone ahead of a flight not looked at whose
//! look then finds marked pages meeting it (marks outside its plan): that
//! landing unarms the later pages and takes their saved bytes. Counted at the
//! look, warned once.

use std::cell::Cell;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::super::lander::{self, Why, touches};
use super::{IS_RELAY, LANDED, Line, MOVED, line, timeline};
use crate::shadow::Shadow;
use crate::watch::PAGE;

/// Tests: 1 on, 2 off, else the environment.
#[cfg(test)]
pub(crate) static FORCED: AtomicU64 = AtomicU64::new(0);

/// `VICTORY_RELAY_DECLARE_TWO=1` with `VICTORY_LANDER=2`.
fn switch() -> bool {
    #[cfg(test)]
    match FORCED.load(Relaxed) {
        1 => return true,
        2 => return false,
        _ => {}
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_RELAY_DECLARE_TWO").is_ok_and(|v| v.trim() == "1");
        if on && super::on() {
            tracing::info!(
                "VICTORY_RELAY_DECLARE_TWO=1: a marked write declared on a copy that is not aliased waits only for the \
                 flights whose pages meet its pages (their looks, then the landings of those that copy them back)"
            );
        }
        on
    })
}

thread_local! {
    /// The range being declared (`lander::declare`, [`declare`]).
    static RANGE: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}

/// `lander::declare` with the relay: `super::declare`, with the declared
/// range `[address, address + len)` noted for [`wait`].
pub(crate) fn declare(copy: &Arc<Shadow>, address: usize, len: usize, marked: bool) -> u64 {
    RANGE.with(|r| r.set(Some((address, address.saturating_add(len)))));
    let by = super::declare(copy, marked);
    RANGE.with(|r| r.set(None));
    by
}

/// `[from, to)` widened to whole pages, as `Tracked::arm` arms them.
fn pages(from: usize, to: usize) -> (usize, usize) {
    (from & !(PAGE - 1), to.checked_next_multiple_of(PAGE).unwrap_or(usize::MAX & !(PAGE - 1)))
}

/// Whether one of `pages` (page addresses, sorted) lies in `[a, b)`.
fn pages_meet(pages: &[usize], a: usize, b: usize) -> bool {
    let i = pages.partition_point(|&p| p.saturating_add(PAGE) <= a);
    pages.get(i).is_some_and(|&p| p < b)
}

/// A flight looked at, not landed: the marked pages its landing copies back,
/// by copy (`Arc` pointer; copies that are not aliased).
struct Seen {
    seq: u64,
    by_copy: Vec<(usize, Vec<usize>)>,
}

static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

/// A declaration gone ahead (pages `[a, b)` of the copy at `key`, for
/// submission `by`) while flights before it were in the air.
struct Gone {
    key: usize,
    a: usize,
    b: usize,
    by: u64,
}

static GONE: Mutex<Vec<Gone>> = Mutex::new(Vec::new());

// Counters, since the last line (and over the run for tests).
/// Would wait (reached [`wait`]); no range known; unmarked or a snapshot
/// kept; untracked, spans or pages left open.
const ASKED: usize = 0;
const NO_RANGE: usize = 1;
const SNAPSHOT: usize = 2;
const OTHER: usize = 3;
/// Judged; the other declarers' declared ranges apart (in pages).
const JUDGED: usize = 4;
const DECLARED_APART: usize = 5;
/// Every flight's pages apart at once; at the looks; met at a landing, by
/// marked pages, programs' pages, not known; nothing left to wait for (off).
const APART_NOW: usize = 6;
const APART_LOOK: usize = 7;
const MET: usize = 8;
const MET_MARKED: usize = 9;
const MET_PROGRAMS: usize = 10;
const MET_UNKNOWN: usize = 11;
const LEFT: usize = 12;
/// With the switch: gone ahead at once, after looks, after a landing.
const GONE_NOW: usize = 13;
const GONE_LOOK: usize = 14;
const GONE_LAND: usize = 15;
/// ns waited (judged), of them in looks.
const WAIT_NS: usize = 16;
const LOOK_NS: usize = 17;
/// Gone ahead, met at a later look by marked pages (must be 0).
const BROKEN: usize = 18;
const COUNTERS: usize = 19;
static COUNTS: [AtomicU64; COUNTERS] = [const { AtomicU64::new(0) }; COUNTERS];
static ALL: [AtomicU64; COUNTERS] = [const { AtomicU64::new(0) }; COUNTERS];

fn add(i: usize, n: u64) {
    if n > 0 {
        COUNTS[i].fetch_add(n, Relaxed);
        ALL[i].fetch_add(n, Relaxed);
    }
}

/// Tests: the counters over the run.
#[cfg(test)]
pub(crate) fn counts() -> [u64; COUNTERS] {
    ALL.each_ref().map(|a| a.load(Relaxed))
}

/// Tests: indices into [`counts`].
#[cfg(test)]
pub(crate) mod at {
    pub(crate) const JUDGED: usize = super::JUDGED;
    pub(crate) const DECLARED_APART: usize = super::DECLARED_APART;
    pub(crate) const APART_NOW: usize = super::APART_NOW;
    pub(crate) const APART_LOOK: usize = super::APART_LOOK;
    pub(crate) const MET: usize = super::MET;
    pub(crate) const MET_MARKED: usize = super::MET_MARKED;
    pub(crate) const GONE_NOW: usize = super::GONE_NOW;
    pub(crate) const GONE_LOOK: usize = super::GONE_LOOK;
    pub(crate) const GONE_LAND: usize = super::GONE_LAND;
    pub(crate) const BROKEN: usize = super::BROKEN;
}

/// `unwaited::relay_look`, before `super::looked`: flight `seq`'s landing
/// will copy back `marked`. Checked against the declarations gone ahead of
/// it (must not meet), then kept until it lands.
pub(crate) fn looked(seq: u64, marked: &crate::shadow::Marked) {
    if !super::on() {
        return;
    }
    let by_copy: Vec<(usize, Vec<usize>)> = marked
        .iter()
        .filter(|(copy, pages)| !copy.is_aliased() && !pages.is_empty())
        .map(|(copy, pages)| (Arc::as_ptr(copy) as usize, pages.clone()))
        .collect();
    {
        let mut gone = GONE.lock().unwrap_or_else(|e| e.into_inner());
        for g in gone.iter().filter(|g| g.by > seq) {
            if by_copy.iter().any(|(key, pages)| *key == g.key && pages_meet(pages, g.a, g.b)) {
                if ALL[BROKEN].load(Relaxed) == 0 {
                    tracing::warn!(
                        flight = seq,
                        later = g.by,
                        "VICTORY_RELAY_DECLARE_TWO: a flight's look found marked pages meeting a declaration gone ahead \
                         of it (marks outside its plan; its landing takes the later arming)"
                    );
                }
                add(BROKEN, 1);
            }
        }
        // Every flight before them has been looked at.
        gone.retain(|g| g.by > seq + 1);
    }
    let landed = line().landed;
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    // Flights landed by hand (tests) leave theirs.
    seen.retain(|s| s.seq > landed);
    seen.push(Seen { seq, by_copy });
}

/// [`super::land`]: flight `seq` has landed.
pub(super) fn landed(seq: u64) {
    SEEN.lock().unwrap_or_else(|e| e.into_inner()).retain(|s| s.seq > seq);
    GONE.lock().unwrap_or_else(|e| e.into_inner()).retain(|g| g.by > seq);
}

/// What the flights in the air may do to pages `[a, b)` of the copy at `key`.
#[derive(Default, Clone, Copy)]
struct Met {
    /// The last flight not looked at whose plan meets them (0: none).
    plan: u64,
    /// The last flight whose landing copies back pages that meet them, or
    /// whose pages are not known after its look (0: none).
    land: u64,
    /// What met at the landings: marked pages, programs' pages, not known.
    what: [bool; 3],
}

fn met(l: &Line, key: usize, a: usize, b: usize) -> Met {
    let mut m = Met::default();
    let seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    for f in &l.flights {
        if f.looked {
            let (mut marked, mut programs, mut unknown) = (false, false, false);
            match seen.iter().find(|s| s.seq == f.seq) {
                Some(s) => marked = s.by_copy.iter().any(|(k, pages)| *k == key && pages_meet(pages, a, b)),
                None => unknown = true,
            }
            if f.plan.memory {
                match super::programs_landing::flight_meets(f.seq, a, b) {
                    Some(hit) => programs = hit,
                    None => unknown = true,
                }
            }
            if marked || programs || unknown {
                m.land = f.seq;
                m.what[0] |= marked;
                m.what[1] |= programs;
                m.what[2] |= unknown;
            }
        } else {
            // Its plan of the copy (declared, marked reach, the heaps'
            // views), and its programs' reach (every copy if not known).
            let planned = f.index.get(&key).is_some_and(|&i| touches(&f.plan.copies[i].1, a, b));
            if planned || (f.everywhere && super::programs::meet(f, a, b)) {
                m.plan = f.seq;
            }
        }
    }
    m
}

fn met_now(key: usize, a: usize, b: usize) -> Met {
    met(&line(), key, a, b)
}

/// Until the flights up to `seq` have been looked at: on the submission
/// lock's holder their looks here (waiting for the GPU), elsewhere by others.
fn looks_upto(seq: u64) {
    if crate::host::holds_submissions()
        && let Some(host) = crate::host::host()
    {
        host.relay_looks(seq);
        return;
    }
    let mut l = line();
    while l.landed < seq && l.flights.iter().any(|f| f.seq <= seq && !f.looked) {
        l = MOVED.wait_timeout(l, Duration::from_millis(1)).unwrap_or_else(|e| e.into_inner()).0;
    }
}

/// Until the flights up to `seq` have landed (as `super::wait_upto`, not
/// counted).
fn lands_upto(seq: u64) {
    if crate::host::holds_submissions()
        && let Some(host) = crate::host::host()
    {
        host.relay_looks(seq);
    }
    let mut l = line();
    while l.landed < seq {
        l = LANDED.wait(l).unwrap_or_else(|e| e.into_inner());
    }
}

fn count_met(m: &Met) {
    add(MET, 1);
    add(MET_MARKED, u64::from(m.what[0]));
    add(MET_PROGRAMS, u64::from(m.what[1]));
    add(MET_UNKNOWN, u64::from(m.what[2]));
}

/// [`super::declare`]: a declaration by submission `by` on `copy` that would
/// wait for flight `seq` (the last that may write the copy). Whether it was
/// handled here (waited for what it needed, counted); false: the caller
/// waits as before.
pub(super) fn wait(copy: &Arc<Shadow>, marked: bool, by: u64, seq: u64) -> bool {
    if IS_RELAY.with(Cell::get) {
        return false;
    }
    add(ASKED, 1);
    let Some((from, to)) = RANGE.with(Cell::get) else {
        add(NO_RANGE, 1);
        return false;
    };
    if !marked || copy.has_snapshot() {
        add(SNAPSHOT, 1);
        return false;
    }
    if copy.tracker().is_none() || crate::nmt_pages::keeps_open() || crate::mac_switches::copy_back_spans() {
        add(OTHER, 1);
        return false;
    }
    let key = Arc::as_ptr(copy) as usize;
    let (a, b) = pages(from, to);
    add(JUDGED, 1);
    add(DECLARED_APART, u64::from(!copy.pending_of_others_meets(by, a, b)));
    let now = met_now(key, a, b);
    let apart = now.plan == 0 && now.land == 0;
    add(APART_NOW, u64::from(apart));
    let started = Instant::now();
    if !switch() {
        // Counts only; then as before: the looks up to `seq`, the landing.
        if line().landed >= seq {
            add(LEFT, u64::from(!apart));
            return true;
        }
        looks_upto(seq);
        add(LOOK_NS, started.elapsed().as_nanos() as u64);
        if !apart {
            let m = met_now(key, a, b);
            if m.plan == 0 && m.land == 0 {
                add(APART_LOOK, 1);
            } else {
                count_met(&m);
            }
        }
        lands_upto(seq);
        add(WAIT_NS, started.elapsed().as_nanos() as u64);
        lander::count(Why::Declare, started);
        timeline::waited(Why::Declare, seq, started);
        return true;
    }
    // The rule: the looks of the flights whose plans meet the pages, the
    // landings of those whose pages meet them.
    let (mut looks, mut lands, mut last) = (false, false, 0);
    let mut m = now;
    loop {
        if m.land != 0 {
            if !lands {
                count_met(&m);
            }
            lands = true;
            last = last.max(m.land);
            lands_upto(m.land);
        } else if m.plan != 0 {
            let at = Instant::now();
            looks = true;
            last = last.max(m.plan);
            looks_upto(m.plan);
            add(LOOK_NS, at.elapsed().as_nanos() as u64);
        } else {
            break;
        }
        m = met_now(key, a, b);
    }
    if looks && !lands {
        add(APART_LOOK, 1);
    }
    add(
        match (looks, lands) {
            (_, true) => GONE_LAND,
            (true, false) => GONE_LOOK,
            (false, false) => GONE_NOW,
        },
        1,
    );
    // Flights not looked at may still be in the air before it.
    if line().flights.iter().any(|f| !f.looked && f.seq < by) {
        GONE.lock().unwrap_or_else(|e| e.into_inner()).push(Gone { key, a, b, by });
    }
    if looks || lands {
        add(WAIT_NS, started.elapsed().as_nanos() as u64);
        lander::count(Why::Declare, started);
        timeline::waited(Why::Declare, last, started);
    }
    true
}

/// The `=2` relay line's part, per frame since the last line.
pub(crate) fn line_part(frames: f64) -> String {
    let f = frames.max(1.0);
    let c: Vec<u64> = COUNTS.iter().map(|a| a.swap(0, Relaxed)).collect();
    let n = |i: usize| c[i] as f64 / f;
    format!(
        "; declarations on copies not aliased that would wait for a flight in the air (VICTORY_RELAY_DECLARE_TWO {}): \
         {:.2} ({:.2} range not known, {:.2} unmarked or a snapshot kept, {:.2} untracked, spans or open pages); of \
         the {:.2} judged by pages: the other declarers' declared ranges apart {:.2}; every flight's pages apart at \
         once (plans before a look, marked and programs' pages after) {:.2}, at the looks {:.2}, met at a landing \
         {:.2} (marked pages {:.2}, programs' pages {:.2}, not known {:.2}), nothing left {:.2}; gone ahead at once \
         {:.2}, after looks {:.2}, after a landing {:.2}; waited {:.2} ms (looks {:.2} ms); gone ahead and met at a \
         later look by marked pages {} (must be 0; since the start {})",
        if switch() { "on" } else { "off: counts only" },
        n(ASKED),
        n(NO_RANGE),
        n(SNAPSHOT),
        n(OTHER),
        n(JUDGED),
        n(DECLARED_APART),
        n(APART_NOW),
        n(APART_LOOK),
        n(MET),
        n(MET_MARKED),
        n(MET_PROGRAMS),
        n(MET_UNKNOWN),
        n(LEFT),
        n(GONE_NOW),
        n(GONE_LOOK),
        n(GONE_LAND),
        c[WAIT_NS] as f64 / 1e6 / f,
        c[LOOK_NS] as f64 / 1e6 / f,
        c[BROKEN],
        ALL[BROKEN].load(Relaxed),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_declare_two_pages_widen_and_meet() {
        let p = 0x7000_0000usize;
        assert_eq!(pages(p + 10, p + 20), (p, p + PAGE));
        assert_eq!(pages(p, p + PAGE), (p, p + PAGE));
        assert_eq!(pages(p + PAGE - 1, p + PAGE + 1), (p, p + 2 * PAGE));
        let marked = [p, p + 2 * PAGE, p + 5 * PAGE];
        assert!(pages_meet(&marked, p, p + PAGE));
        assert!(!pages_meet(&marked, p + PAGE, p + 2 * PAGE), "page 1 is not marked");
        assert!(pages_meet(&marked, p + PAGE, p + 3 * PAGE));
        assert!(!pages_meet(&marked, p + 3 * PAGE, p + 5 * PAGE));
        assert!(pages_meet(&marked, p + 3 * PAGE, p + 6 * PAGE));
        assert!(!pages_meet(&marked, p + 6 * PAGE, p + 9 * PAGE));
        assert!(!pages_meet(&[], p, p + PAGE));
    }
}
