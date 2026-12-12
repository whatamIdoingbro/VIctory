//! mac (`VICTORY_LANDER=2`, 1 December, prep125): the writes of a flight's
//! title-memory programs between its look and its landing.
//!
//! The pages those programs write in host copies are marked in their list's
//! bitmap and go back into title memory at the landing
//! (`crate::memory::bind`'s work for after, `Shadow::copy_back_page`: the
//! copy's whole page, unless the title wrote it since). Until the look the
//! flight may write every copy (`Flight::everywhere`); from the look its
//! exact write set has no such page, so until its landing only the texture
//! and title-copy gates (the programs' reach, `super::programs`) wait for
//! them; a refresh, a step of ours on title memory (`super::range`) and a
//! declaration on the copy go on. Where they meet such a page they read or
//! replace title memory without the programs' bytes, which the console has
//! there (see `notes/relay.md`, "The programs' pages between the look and
//! the landing").
//!
//! **Counts at the landing (always with `=2`).** The pages the table path
//! wrote back are compared with the flight's write set
//! (`lander::landed_outside_relay`: the `lander:` line's "pages landed
//! outside the write set", which only R1's lander thread fed before; without
//! the switch every such page is outside, so it says whether the hole was
//! met) and with its plan (the programs' reach, or every copy without one,
//! and its write set; must be 0 in both arms).
//!
//! **The rule (`VICTORY_RELAY_PROGRAMS_LANDING=1`, off by default).** At each
//! look the pages the programs marked that the landing will write back are
//! read from their bitmaps (read only, `crate::memory::marked_pages`, in the
//! look's checks; not done without the switch) and join the flight's exact
//! write set, as its marked pages do: every gate on the write set waits for
//! its landing where it meets them (a refresh of the very copy, tracked,
//! where the title wrote nothing since, is left alone: the copy holds the
//! programs' bytes); anything else does not. A declaration waits per copy,
//! as for any flight looked at. The gates that met them are counted (each
//! waited for the landing, if it had not landed yet).
//!
//! Its own file and log part ([`line_part`]) so the relay's long format
//! strings and counter arrays stay as other changes left them.

use std::cell::{Cell, RefCell};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex, OnceLock};

use super::{ByCopy, IS_RELAY, join, lander, line, touches};
use crate::shadow::Shadow;

/// Tests: 1 on, 2 off, else the environment.
#[cfg(test)]
pub(crate) static FORCED: AtomicU64 = AtomicU64::new(0);

/// `VICTORY_RELAY_PROGRAMS_LANDING=1` with `VICTORY_LANDER=2`.
fn switch() -> bool {
    #[cfg(test)]
    match FORCED.load(Relaxed) {
        1 => return true,
        2 => return false,
        _ => {}
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_RELAY_PROGRAMS_LANDING").is_ok_and(|v| v.trim() == "1");
        if on && super::on() {
            tracing::info!(
                "VICTORY_RELAY_PROGRAMS_LANDING=1: the pages title-memory programs wrote join their flight's write set at \
                 its look; what meets them waits for its landing"
            );
        }
        on
    })
}

thread_local! {
    /// A relay look is running on this thread ([`before_look`]).
    static LOOKING: Cell<bool> = const { Cell::new(false) };
    /// The pages its checks found (copy, from, to), for [`looked`].
    static FOUND: RefCell<Vec<(Arc<Shadow>, usize, usize)>> = const { RefCell::new(Vec::new()) };
}

/// A flight looked at, not landed, with the pages found at its look.
struct Seen {
    seq: u64,
    /// The pages (cut to their copies), joined.
    pages: Vec<(usize, usize)>,
    /// Their copies (`Arc` pointers), sorted.
    copies: Vec<usize>,
}

static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
/// [`SEEN`] is not empty (asked without the lock).
static ANY: AtomicBool = AtomicBool::new(false);

// Counters (per line, and over the run for tests).
/// Looks that found pages, the pages (pieces).
const FLIGHTS: usize = 0;
const PAGES: usize = 1;
/// Gates that met them before the landing: refreshes, of them those that
/// said "later"; title memory read or written on the CPU (`super::range`);
/// declarations on their copies.
const REFRESH: usize = 2;
const REFRESH_LATER: usize = 3;
const RANGE: usize = 4;
const DECLARE: usize = 5;
/// At the landings (the relay's thread): pages the table path wrote back, of
/// them outside the flight's write set, outside its plan.
const BACK: usize = 6;
const OUTSIDE: usize = 7;
const OUTSIDE_PLAN: usize = 8;
const N: usize = 9;
static STATS: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
static ALL: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];

fn add(i: usize, n: u64) {
    if n > 0 {
        STATS[i].fetch_add(n, Relaxed);
        ALL[i].fetch_add(n, Relaxed);
    }
}

/// Tests: the counters over the run.
#[cfg(test)]
pub(crate) fn counts() -> [u64; N] {
    ALL.each_ref().map(|a| a.load(Relaxed))
}

/// `unwaited::relay_look`, before the look's checks (`Host::finish_look`):
/// with the switch, the pages they find are kept for [`looked`] on this
/// thread (without it the bitmaps are not read twice).
pub(crate) fn before_look() {
    if !super::on() || !switch() {
        return;
    }
    LOOKING.with(|l| l.set(true));
    FOUND.with(|f| f.borrow_mut().clear());
}

/// `crate::memory::bind`'s check at the look: whether to read the pages.
pub(crate) fn looking() -> bool {
    LOOKING.with(Cell::get)
}

/// `crate::memory::bind`'s check at the look: pages (copy, page address)
/// the list's programs marked that the landing would write back.
pub(crate) fn marked(pages: Vec<(Arc<Shadow>, usize)>) {
    if !looking() {
        return;
    }
    let page = crate::watch::PAGE;
    FOUND.with(|f| {
        let mut f = f.borrow_mut();
        for (copy, at) in pages {
            let (start, len) = copy.range();
            let (a, b) = (at.max(start as usize), (at + page).min((start + len) as usize));
            if a < b {
                f.push((copy, a, b));
            }
        }
    });
}

/// [`super::looked`] (before its write set is joined): the pages found at
/// flight `seq`'s look join its copies' ranges (`copies`) and are kept for
/// the counts until it lands.
pub(super) fn looked(seq: u64, copies: &mut ByCopy) {
    if !LOOKING.with(|l| l.replace(false)) {
        return;
    }
    let found = FOUND.with(|f| std::mem::take(&mut *f.borrow_mut()));
    if found.is_empty() {
        return;
    }
    add(FLIGHTS, 1);
    add(PAGES, found.len() as u64);
    let (mut pages, mut keys) = (Vec::with_capacity(found.len()), Vec::new());
    for (copy, a, b) in found {
        pages.push((a, b));
        keys.push(Arc::as_ptr(&copy) as usize);
        match copies.iter_mut().find(|(c, _)| Arc::ptr_eq(c, &copy)) {
            Some((_, ranges)) => ranges.push((a, b)),
            None => copies.push((copy, vec![(a, b)])),
        }
    }
    join(&mut pages, std::iter::empty());
    keys.sort_unstable();
    keys.dedup();
    let landed = line().landed;
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    // Flights landed by hand (tests) leave theirs.
    seen.retain(|s| s.seq > landed);
    seen.push(Seen { seq, pages, copies: keys });
    ANY.store(true, Relaxed);
}

/// [`super::land`]: flight `seq` has landed.
pub(super) fn landed(seq: u64) {
    if !ANY.load(Relaxed) {
        return;
    }
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    seen.retain(|s| s.seq > seq);
    ANY.store(!seen.is_empty(), Relaxed);
}

/// Whether `[from, to)` meets the pages of a flight looked at, not landed.
fn meets(from: usize, to: usize) -> bool {
    ANY.load(Relaxed) && SEEN.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|s| touches(&s.pages, from, to))
}

/// mac (`super::declare_two`): whether the pages flight `seq`'s programs
/// write back, found at its look, meet `[from, to)`; `None` without the
/// switch (not looked for).
pub(super) fn flight_meets(seq: u64, from: usize, to: usize) -> Option<bool> {
    if !switch() {
        return None;
    }
    let seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    Some(seen.iter().any(|s| s.seq == seq && touches(&s.pages, from, to)))
}

/// [`super::range`]: title memory `[from, to)` read or written on the CPU.
pub(super) fn range(from: usize, to: usize) {
    if meets(from, to) {
        add(RANGE, 1);
    }
}

/// [`super::refresh`]: a refresh of `[from, to)` decided (`later`: it
/// waits for a flight).
pub(super) fn refresh(from: usize, to: usize, later: bool) {
    if meets(from, to) {
        add(REFRESH, 1);
        add(REFRESH_LATER, u64::from(later));
    }
}

/// [`super::declare`]: a write declared on `copy`.
pub(super) fn declare(copy: &Arc<Shadow>) {
    let key = Arc::as_ptr(copy) as usize;
    if ANY.load(Relaxed)
        && SEEN.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|s| s.copies.binary_search(&key).is_ok())
    {
        add(DECLARE, 1);
    }
}

/// `crate::memory::bind`'s work for after, at a landing: the pages
/// (copy, page address) the table path wrote back. On the relay's thread
/// (the flight landing is the first in the line): those outside the
/// flight's write set (as R1 counts on its lander's thread,
/// `lander::landed_outside`) and outside its plan (the programs' reach,
/// every copy without one, and its write set).
pub(crate) fn wrote_back<'a>(pages: impl Iterator<Item = (&'a Arc<Shadow>, usize)>) {
    if !super::on() || !IS_RELAY.with(Cell::get) {
        return;
    }
    let page = crate::watch::PAGE;
    let pieces: Vec<(usize, usize)> = pages
        .filter_map(|(copy, at)| {
            let (start, len) = copy.range();
            let (a, b) = (at.max(start as usize), (at + page).min((start + len) as usize));
            (a < b).then_some((a, b))
        })
        .collect();
    if pieces.is_empty() {
        return;
    }
    let (mut outside, mut outside_plan) = (0u64, 0u64);
    {
        let l = line();
        let Some(f) = l.flights.front() else { return };
        for &(a, b) in &pieces {
            if lander::covers(&f.written, a, b) {
                continue;
            }
            outside += 1;
            let planned = match &f.plan.programs {
                Some(reach) => reach.iter().any(|r| lander::covers(r, a, b)),
                None => true,
            };
            outside_plan += u64::from(!planned);
        }
    }
    add(BACK, pieces.len() as u64);
    add(OUTSIDE, outside);
    add(OUTSIDE_PLAN, outside_plan);
    lander::landed_outside_relay(outside);
    if outside_plan > 0 {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            tracing::warn!(
                pages = outside_plan,
                first = format_args!("{:#x}", pieces[0].0),
                "VICTORY_LANDER=2: a landing wrote back pages of title-memory programs outside its flight's plan \
                 (logged once; counted on the relay line)"
            );
        });
    }
}

/// The `=2` relay line's part, per frame since the last line.
pub(crate) fn line_part(frames: f64) -> String {
    let f = frames.max(1.0);
    let s: Vec<u64> = STATS.iter().map(|a| a.swap(0, Relaxed)).collect();
    let n = |i: usize| s[i] as f64 / f;
    format!(
        "; title-memory programs between their look and landing (VICTORY_RELAY_PROGRAMS_LANDING {}): {:.2} looks \
         found pages ({:.1} pages), gates that met them before the landing (they wait): refresh {:.2} (said later \
         {:.2}), title memory read or written on the CPU {:.2}, declarations on their copies {:.2}; pages the table \
         path wrote back at landings {:.1}, outside the write set {:.2} (the lander line's \"pages landed outside\"; \
         must be 0 with the switch), outside the plan {} (must be 0; since the start {})",
        if switch() { "on" } else { "off: the landing's counts only" },
        n(FLIGHTS),
        n(PAGES),
        n(REFRESH),
        n(REFRESH_LATER),
        n(RANGE),
        n(DECLARE),
        n(BACK),
        n(OUTSIDE),
        s[OUTSIDE_PLAN],
        ALL[OUTSIDE_PLAN].load(Relaxed),
    )
}

/// Tests: indices into [`counts`].
#[cfg(test)]
pub(crate) mod at {
    pub(crate) const FLIGHTS: usize = super::FLIGHTS;
    pub(crate) const PAGES: usize = super::PAGES;
    pub(crate) const REFRESH: usize = super::REFRESH;
    pub(crate) const REFRESH_LATER: usize = super::REFRESH_LATER;
    pub(crate) const RANGE: usize = super::RANGE;
    pub(crate) const BACK: usize = super::BACK;
    pub(crate) const OUTSIDE: usize = super::OUTSIDE;
    pub(crate) const OUTSIDE_PLAN: usize = super::OUTSIDE_PLAN;
}
