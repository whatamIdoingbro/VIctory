//! mac (`VICTORY_LANDER=2`, 1 December, helper prep129): clocks of a flight's
//! look and landing, by flight kind, log only. Nothing here changes what waits
//! or lands.
//!
//! Why: a declaration that waits for a flight in the air ("a write declared on
//! a copy it writes") waits 7 to 10 ms after that flight's look when the
//! flight runs title-memory programs (`/M` on the timeline). What those ms
//! are: the look itself (`Host::finish_look`: the checks, the marks taken,
//! the texture views made for what follows), the wait for the relay's thread
//! (landings go in send order, so behind an earlier landing, or the thread
//! busy elsewhere), and the landing's parts (`Host::finish_land`): the marked
//! pages copied back (`crate::shadow::copy_back_taken`), the declared ranges,
//! texture copy-backs, the lists' work for after (the programs' pages,
//! `crate::memory::bind`), the bottom-of-pipe words, the title told, the
//! relay's checks after it.
//!
//! Kinds: `M` a flight with title-memory programs (`Plan::memory`), else `K`
//! one that may mark (`Plan::marks`), else `D` the rest.
//!
//! Printed per landing (means) and landings per frame, on the `=2` relay line
//! ([`line_part`]). Times are taken on the relay's thread only, while
//! [`super::land`] runs ([`start`] to [`end`]); the hooks in
//! `Host::finish_land` and `crate::memory::bind` do nothing elsewhere.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

/// Flight kinds.
const KINDS: usize = 3;
const NAMES: [&str; KINDS] = ["M", "K", "D"];

/// Parts of a landing, in order: before `Host::finish_land` (the value holds'
/// reads), ...
pub(crate) const PRE: usize = 0;
/// ... the marked pages copied back and the GPU copies told, ...
pub(crate) const MARKED: usize = 1;
/// ... the declared ranges copied back, ...
pub(crate) const DECLARED: usize = 2;
/// ... texture copy-backs, ...
pub(crate) const TEXBACK: usize = 3;
/// ... the lists' work for after (title-memory programs' pages), ...
pub(crate) const AFTER: usize = 4;
/// ... bottom-of-pipe words, what is let go later, messages, ...
pub(crate) const WRITES: usize = 5;
/// ... the title told (Signals), early takes forgotten, the lists done, ...
pub(crate) const TELL: usize = 6;
/// ... and the relay's checks after the work.
const RELAY: usize = 7;
const PARTS: usize = 8;
const PART_NAMES: [&str; PARTS] =
    ["before", "marked", "declared", "texture backs", "work for after", "bottom-of-pipe", "title told", "relay checks"];

/// Sizes: marked pages copied back (not aliased; aliased), the bytes they
/// wrote; declared ranges going back (not aliased) and their bytes; pages the
/// programs' table path wrote back and their bytes.
const MARKED_PAGES: usize = 0;
const MARKED_ALIASED: usize = 1;
const MARKED_BYTES: usize = 2;
const DECLARED_RANGES: usize = 3;
const DECLARED_BYTES: usize = 4;
const PROGRAM_PAGES: usize = 5;
const PROGRAM_BYTES: usize = 6;
const SIZES: usize = 7;

/// Sums per kind since the last line: landings, look ns, ns from the look's
/// end to the landing's start, of them behind an earlier landing, landing ns,
/// the longest landing, the parts' ns, the sizes.
const N: usize = 0;
const LOOK: usize = 1;
const QUEUED: usize = 2;
const BEHIND: usize = 3;
const LAND: usize = 4;
const LONGEST: usize = 5;
const PART0: usize = 6;
const SIZE0: usize = PART0 + PARTS;
const COLS: usize = SIZE0 + SIZES;
static SUMS: [[AtomicU64; COLS]; KINDS] = [const { [const { AtomicU64::new(0) }; COLS] }; KINDS];
/// Landings over the run, by kind (tests).
static ALL: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];

/// A flight looked at, not landed yet.
struct Looked {
    seq: u64,
    kind: usize,
    look_ns: u64,
    /// Its landing handed to the relay's thread (the look's end).
    handed: Instant,
}

static LOOKED: Mutex<VecDeque<Looked>> = Mutex::new(VecDeque::new());

/// The landing running on this thread.
struct Clock {
    kind: usize,
    look_ns: u64,
    handed: Instant,
    started: Instant,
    last: Instant,
    parts: [u64; PARTS],
    sizes: [u64; SIZES],
}

thread_local! {
    static CLOCK: RefCell<Option<Clock>> = const { RefCell::new(None) };
    /// The end of the last landing on this thread (the relay's).
    static LAST_END: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn kind_of(plan: &super::Plan) -> usize {
    if plan.memory {
        0
    } else if plan.marks {
        1
    } else {
        2
    }
}

/// [`super::looked`], under the line's lock: flight `f`'s look began at
/// `started` and ends now (its landing handed to the relay's thread).
pub(super) fn looked(f: &super::Flight, started: Instant) {
    let now = Instant::now();
    let mut l = LOOKED.lock().unwrap_or_else(|e| e.into_inner());
    // Flights landed by hand (tests) leave theirs.
    while l.len() >= 256 {
        l.pop_front();
    }
    l.push_back(Looked {
        seq: f.seq,
        kind: kind_of(&f.plan),
        look_ns: now.saturating_duration_since(started).as_nanos() as u64,
        handed: now,
    });
}

/// [`super::land`], on the relay's thread: flight `seq`'s landing starts.
pub(super) fn start(seq: u64) {
    let now = Instant::now();
    let looked = {
        let mut l = LOOKED.lock().unwrap_or_else(|e| e.into_inner());
        // Older ones (flights landed otherwise) go.
        l.iter().position(|x| x.seq == seq).and_then(|i| {
            l.drain(..i).for_each(drop);
            l.pop_front()
        })
    };
    let (kind, look_ns, handed) = match looked {
        Some(x) => (x.kind, x.look_ns, x.handed),
        None => (2, 0, now),
    };
    CLOCK.with(|c| {
        *c.borrow_mut() =
            Some(Clock { kind, look_ns, handed, started: now, last: now, parts: [0; PARTS], sizes: [0; SIZES] })
    });
}

/// The landing on this thread has done part `part` (since the last part).
pub(crate) fn part(part: usize) {
    CLOCK.with(|c| {
        if let Some(c) = c.borrow_mut().as_mut() {
            let now = Instant::now();
            c.parts[part] += now.saturating_duration_since(c.last).as_nanos() as u64;
            c.last = now;
        }
    });
}

fn size(i: usize, n: u64) {
    CLOCK.with(|c| {
        if let Some(c) = c.borrow_mut().as_mut() {
            c.sizes[i] += n;
        }
    });
}

/// Whether a landing is clocked on this thread.
fn clocking() -> bool {
    CLOCK.with(|c| c.borrow().is_some())
}

/// `Host::finish_land`: the marked pages about to go back.
pub(crate) fn marked(marked: &crate::shadow::Marked) {
    if !clocking() {
        return;
    }
    let (mut own, mut aliased) = (0u64, 0u64);
    for (copy, pages) in marked {
        if copy.is_aliased() {
            aliased += pages.len() as u64;
        } else {
            own += pages.len() as u64;
        }
    }
    size(MARKED_PAGES, own);
    size(MARKED_ALIASED, aliased);
}

/// `Host::finish_land`: the bytes the marked pages wrote back.
pub(crate) fn marked_written(bytes: usize) {
    size(MARKED_BYTES, bytes as u64);
}

/// `Host::finish_land`: the declared ranges about to go back (only those of
/// copies that are not aliased cost a compare).
pub(crate) fn declared(back: &[(std::sync::Arc<crate::shadow::Shadow>, usize, usize, bool)]) {
    if !clocking() {
        return;
    }
    let (mut ranges, mut bytes) = (0u64, 0u64);
    for (copy, _, len, goes_back) in back {
        if *goes_back && !copy.is_aliased() {
            ranges += 1;
            bytes += *len as u64;
        }
    }
    size(DECLARED_RANGES, ranges);
    size(DECLARED_BYTES, bytes);
}

/// `crate::memory::bind`'s work for after: the programs' pages written back
/// (`pages` tried, `bytes` written).
pub(crate) fn programs(pages: u64, bytes: u64) {
    size(PROGRAM_PAGES, pages);
    size(PROGRAM_BYTES, bytes);
}

/// [`super::land`], on the relay's thread: the landing ends.
pub(super) fn end() {
    part(RELAY);
    let Some(c) = CLOCK.with(|c| c.borrow_mut().take()) else { return };
    let now = Instant::now();
    let ns = |a: Instant, b: Instant| b.saturating_duration_since(a).as_nanos() as u64;
    let queued = ns(c.handed, c.started);
    // Behind an earlier landing: from the hand-over until that one ended.
    let behind = LAST_END.with(Cell::get).map_or(0, |end| ns(c.handed, end.min(c.started)));
    LAST_END.with(|e| e.set(Some(now)));
    let land = ns(c.started, now);
    let s = &SUMS[c.kind];
    s[N].fetch_add(1, Relaxed);
    s[LOOK].fetch_add(c.look_ns, Relaxed);
    s[QUEUED].fetch_add(queued, Relaxed);
    s[BEHIND].fetch_add(behind, Relaxed);
    s[LAND].fetch_add(land, Relaxed);
    s[LONGEST].fetch_max(land, Relaxed);
    for (i, &p) in c.parts.iter().enumerate() {
        s[PART0 + i].fetch_add(p, Relaxed);
    }
    for (i, &n) in c.sizes.iter().enumerate() {
        s[SIZE0 + i].fetch_add(n, Relaxed);
    }
    ALL[c.kind].fetch_add(1, Relaxed);
}

/// Tests: landings clocked over the run, by kind (M, K, D).
#[cfg(test)]
pub(crate) fn counts() -> [u64; KINDS] {
    ALL.each_ref().map(|a| a.load(Relaxed))
}

/// The `=2` relay line's part: per kind, landings a frame, then per landing
/// (means) the ms of its look, from the look's end to the landing's start (of
/// it behind an earlier landing), of the landing (its parts; the longest),
/// and the pages and MB.
pub(crate) fn line_part(frames: f64) -> String {
    let f = frames.max(1.0);
    let mut out = String::from(
        "; landings by flight kind (M title-memory programs, K may mark, D the rest; a frame, then ms and sizes per \
         landing):",
    );
    for (k, name) in NAMES.iter().enumerate() {
        let s: Vec<u64> = SUMS[k].iter().map(|a| a.swap(0, Relaxed)).collect();
        let n = s[N].max(1) as f64;
        let ms = |x: u64| x as f64 / 1e6 / n;
        let parts: Vec<String> =
            (0..PARTS).map(|i| format!("{} {:.2}", PART_NAMES[i], ms(s[PART0 + i]))).collect();
        let per = |i: usize| s[SIZE0 + i] as f64 / n;
        let mb = |i: usize| s[SIZE0 + i] as f64 / n / (1 << 20) as f64;
        out += &format!(
            " {name} {:.2}: look {:.2}, look's end to landing {:.2} (behind an earlier landing {:.2}), landing {:.2} \
             ({}; longest {:.2}), marked pages {:.1} (aliased {:.1}) {:.2} MB written, declared ranges {:.1} {:.2} MB, \
             programs' pages {:.1} {:.2} MB written;",
            s[N] as f64 / f,
            ms(s[LOOK]),
            ms(s[QUEUED]),
            ms(s[BEHIND]),
            ms(s[LAND]),
            parts.join(", "),
            s[LONGEST] as f64 / 1e6,
            per(MARKED_PAGES),
            per(MARKED_ALIASED),
            mb(MARKED_BYTES),
            per(DECLARED_RANGES),
            mb(DECLARED_BYTES),
            per(PROGRAM_PAGES),
            mb(PROGRAM_BYTES),
        );
    }
    out.pop();
    out
}
