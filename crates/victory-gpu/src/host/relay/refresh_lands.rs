//! mac (1 December, after prep122's [`super::refresh_ahead`]): a refresh
//! with `VICTORY_LANDER=2` of a range a flight in the air writes through
//! another copy of the same title memory, or lands in ("another copy's range
//! or a land": the part of the range no flight writes on this very copy).
//!
//! **Counts (always with `=2`; they change nothing).** Each such piece (per
//! flight that writes it) is named when its flush is decided: what writes it
//! (the writer's copy inside the refreshed one, the refreshed copy inside
//! the writer's, the two overlapping, a land), whether the writer's copy is
//! aliased, whether the title wrote a page of the piece itself, the write
//! set there (marked pages, the heaps' unordered views, a declared range or
//! land, a flight looked at), the refreshed copy's size, and whether it
//! waited or went ahead. A part of the range that a flight's write set meets
//! only through a whole marked page past the end of the copy it marked (the
//! look keeps whole 64 KiB pages; the copy-back is cut to the copy) is
//! counted apart: nothing writes it. At the landing of each flight concerned
//! its exact write set (its copies' ranges cut to each copy, what it lands)
//! is checked against the piece ("met" or not) and, where it met through a
//! copy that is not aliased, title memory over the piece is compared before
//! and after the landing's work: bytes it changed to the writer copy's byte
//! are the landing's ("the landing wrote there"), others a title thread's.
//! That answers whether the flight in the end wrote there.
//!
//! **The rule (`VICTORY_RELAY_REFRESH_LANDS=1`, off by default, only with
//! `=2`; with `VICTORY_RELAY_REFRESH_AHEAD=1` too, as the full set runs).**
//! Such a piece goes ahead (refreshed as usual: the title's bytes now) where
//! every flight that writes it has not been looked at and plans it only as a
//! marked write's pages or the heaps' unordered views (no declared range, no
//! land), and the piece is tracked; a part only past a marked copy's end
//! goes ahead always. The copy's own parts keep their causes (prep122's merge
//! takes the title's writes there). What the flight writes there reaches
//! title memory at its landing, which marks the copy's page changed
//! (`watch::writing_runs`, or `notify_written` for an aliased writer), so the
//! next refresh after the landing takes it; the submissions given before
//! that read the copy without it. That is the risk, counted at the landing:
//! "went ahead and met" (pages) and "went ahead and the landing wrote there"
//! (bytes), expected 0. The exact form (the flight's bytes first, the
//! title's later write over them, in the copy the next submission reads) is
//! written down in `notes/relay.md` ("The refresh waits that are left").

use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Mutex, OnceLock};

use super::{KIND_HEAPS, KIND_MARKED, join, line, touches};
use crate::shadow::Shadow;

/// Tests: 1 on, 2 off, else the environment.
#[cfg(test)]
pub(crate) static FORCED: AtomicU64 = AtomicU64::new(0);

/// `VICTORY_RELAY_REFRESH_LANDS=1` with `VICTORY_LANDER=2`.
fn switch() -> bool {
    #[cfg(test)]
    match FORCED.load(Relaxed) {
        1 => return true,
        2 => return false,
        _ => {}
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_RELAY_REFRESH_LANDS").is_ok_and(|v| v.trim() == "1");
        if on && super::on() {
            tracing::info!(
                "VICTORY_RELAY_REFRESH_LANDS=1: a refresh of a range a flight writes through another copy (marked \
                 pages, the heaps' views) goes ahead, checked at its landing"
            );
        }
        on
    })
}

// What writes a piece (`Note::class`).
const INSIDE: u8 = 0;
const AROUND: u8 = 1;
const OVERLAP: u8 = 2;
const LAND: u8 = 3;
// The write set there (`Note::kinds`).
const K_MARKED: u8 = 1;
const K_HEAPS: u8 = 2;
const K_DECLARED: u8 = 4;
const K_LOOKED: u8 = 8;

/// A piece of a refresh another copy's flight writes (or lands in), with
/// one flight that does.
struct Note {
    seq: u64,
    /// The flight's host fence value (the timeline's name for it).
    value: u64,
    /// The refreshed copy (start, bytes), the refresh asked for, the piece.
    copy: (u64, u64),
    asked: (usize, usize),
    piece: (usize, usize),
    /// What the flight writes of the piece (its copies' ranges cut to each
    /// copy, and what it lands), joined.
    real: Vec<(usize, usize)>,
    /// The title wrote a page of the piece since the copy took it.
    title: bool,
    class: u8,
    kinds: u8,
    /// The first copy that writes it (none: a land only).
    writer: Option<Arc<Shadow>>,
    /// The rule could take it.
    could: bool,
    /// It went ahead (else its flush waited).
    went: bool,
}

/// The notes of the flush being decided, and its pieces past a marked
/// copy's end only (pieces, bytes).
static ROUND: Mutex<Vec<Note>> = Mutex::new(Vec::new());
static ROUND_FREE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// Notes kept for the check at their flight's landing; at most [`KEPT_MOST`].
static KEPT: Mutex<Vec<Note>> = Mutex::new(Vec::new());
const KEPT_MOST: usize = 4096;
/// The last flush that waited: it had notes or free pieces, and the rule
/// could take every note.
static LAST_COULD: AtomicU64 = AtomicU64::new(0);
/// Title bytes compared per landing at most.
const COMPARE_MOST: usize = 1 << 20;

/// The landing being run: per note met through a copy not aliased, title
/// memory and the writer's bytes over its part before the work.
struct Before {
    went: bool,
    seq: u64,
    at: usize,
    title: Vec<u8>,
    writer: Vec<u8>,
    copy: (u64, u64),
    from: (u64, u64),
}
static LANDING: Mutex<Vec<Before>> = Mutex::new(Vec::new());

// Counters (per line, and over the run for tests).
const WAITED: usize = 0;
const WAITED_BYTES: usize = 1;
const WENT: usize = 2;
const WENT_BYTES: usize = 3;
const FREE: usize = 4;
const FREE_BYTES: usize = 5;
/// By class: inside, around, overlap, land.
const CLASS: usize = 6;
const ALIASED: usize = 10;
const TITLE: usize = 11;
/// By kind: marked, heaps, declared, looked.
const KIND: usize = 12;
/// The refreshed copy: under 64 KiB, under 4 MiB, larger.
const SIZE: usize = 16;
const COULD: usize = 19;
const WAITS_COULD: usize = 20;
const WAITS_COULD_NS: usize = 21;
/// At the landing.
const CHECKED: usize = 22;
const MET: usize = 23;
const MET_LAND: usize = 24;
const NOT_MET: usize = 25;
const COMPARED: usize = 26;
const WROTE: usize = 27;
const WROTE_BYTES: usize = 28;
const OTHERS_BYTES: usize = 29;
const NOT_COMPARED: usize = 30;
/// Must read 0: went ahead and its flight's exact write set met the piece;
/// went ahead and its landing wrote bytes there.
const WENT_MET: usize = 31;
const WENT_WROTE: usize = 32;
/// Notes never checked (their flight landed first, or too many kept).
const DROPPED: usize = 33;
const N: usize = 34;
static STATS: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
static ALL: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];

fn add(i: usize, n: u64) {
    STATS[i].fetch_add(n, Relaxed);
    ALL[i].fetch_add(n, Relaxed);
}

/// Tests: the counters over the run.
#[cfg(test)]
pub(crate) fn counts() -> [u64; N] {
    ALL.each_ref().map(|a| a.load(Relaxed))
}

/// Tests: indices into [`counts`].
#[cfg(test)]
pub(crate) mod at {
    pub(crate) const WAITED: usize = super::WAITED;
    pub(crate) const WENT: usize = super::WENT;
    pub(crate) const FREE: usize = super::FREE;
    /// Inside, around, overlap, land.
    pub(crate) const CLASS: usize = super::CLASS;
    pub(crate) const TITLE: usize = super::TITLE;
    /// Marked, heaps, declared, looked.
    pub(crate) const KIND: usize = super::KIND;
    pub(crate) const COULD: usize = super::COULD;
    pub(crate) const CHECKED: usize = super::CHECKED;
    pub(crate) const MET: usize = super::MET;
    pub(crate) const NOT_MET: usize = super::NOT_MET;
    pub(crate) const COMPARED: usize = super::COMPARED;
    pub(crate) const WROTE: usize = super::WROTE;
    pub(crate) const WROTE_BYTES: usize = super::WROTE_BYTES;
    pub(crate) const WENT_MET: usize = super::WENT_MET;
    pub(crate) const WENT_WROTE: usize = super::WENT_WROTE;
}

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `[x, y)` cut to `copy`'s title range.
fn cut(copy: &Shadow, x: usize, y: usize) -> (usize, usize) {
    let (s, n) = copy.range();
    (x.max(s as usize), y.min((s + n) as usize))
}

/// `[a, b)` without `ranges` (in order, joined).
fn without(a: usize, b: usize, ranges: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = a;
    let first = ranges.partition_point(|r| r.1 <= a);
    for &(x, y) in ranges[first..].iter().take_while(|r| r.0 < b) {
        if at < x {
            out.push((at, x));
        }
        at = at.max(y);
    }
    if at < b {
        out.push((at, b));
    }
    out
}

/// [`super::refresh_ahead::refresh`]: the piece `[a, b)` of a refresh of
/// `copy` (asked for `asked`), which a flight's write set meets outside this
/// copy's own ranges of the flights in the air (`own`), and which is
/// tracked. Its parts outside `own` are named and kept for the check (and
/// the flush decides whether they waited). With the switch, if the rule
/// takes every one of them: `Some((ahead, mine))`, the parts to refresh as
/// usual now and the parts in `own` (which keep their causes); else `None`
/// (the piece waits).
#[allow(clippy::type_complexity)]
pub(super) fn other(
    copy: &Arc<Shadow>,
    t: &crate::watch::Tracked,
    asked: (usize, usize),
    (a, b): (usize, usize),
    own: &[(usize, usize)],
) -> Option<(Vec<(usize, usize)>, Vec<(usize, usize)>)> {
    let rest = without(a, b, own);
    let key = Arc::as_ptr(copy) as usize;
    let (bs, bl) = copy.range();
    let (be, bs) = ((bs + bl) as usize, bs as usize);
    let mut notes = Vec::new();
    let mut written: Vec<(usize, usize)> = Vec::new();
    {
        let l = line();
        for f in l.flights.iter() {
            if f.everywhere {
                continue;
            }
            for &(x, y) in &rest {
                if !touches(&f.written, x, y) {
                    continue;
                }
                let mut real = Vec::new();
                let mut writer: Option<&Arc<Shadow>> = None;
                for (c, ranges) in &f.plan.copies {
                    if Arc::as_ptr(c) as usize == key {
                        continue;
                    }
                    let (u, v) = cut(c, x, y);
                    if u >= v {
                        continue;
                    }
                    let first = ranges.partition_point(|r| r.1 <= u);
                    let before = real.len();
                    real.extend(
                        ranges[first..].iter().take_while(|r| r.0 < v).map(|&(p, q)| (p.max(u), q.min(v))).filter(|r| r.0 < r.1),
                    );
                    if real.len() > before && writer.is_none() {
                        writer = Some(c);
                    }
                }
                let land = touches(&f.landing, x, y);
                if land {
                    let first = f.landing.partition_point(|r| r.1 <= x);
                    let more: Vec<(usize, usize)> =
                        f.landing[first..].iter().take_while(|r| r.0 < y).map(|&(p, q)| (p.max(x), q.min(y))).collect();
                    real.extend(more);
                }
                join(&mut real, std::iter::empty());
                if real.is_empty() {
                    // Only a whole marked page past its copy's end.
                    continue;
                }
                join(&mut written, real.iter().copied());
                let class = match writer {
                    _ if land => LAND,
                    Some(c) => {
                        let (cs, cn) = c.range();
                        let (cs, ce) = (cs as usize, (cs + cn) as usize);
                        if bs <= cs && ce <= be {
                            INSIDE
                        } else if cs <= bs && be <= ce {
                            AROUND
                        } else {
                            OVERLAP
                        }
                    }
                    None => LAND,
                };
                let kinds = if f.looked {
                    K_LOOKED
                } else {
                    let mut k = 0;
                    for &(p, q, kind) in &f.plan.kinds {
                        if real.iter().any(|&(u, v)| p < v && u < q) {
                            k |= match kind {
                                KIND_MARKED => K_MARKED,
                                KIND_HEAPS => K_HEAPS,
                                _ => K_DECLARED,
                            };
                        }
                    }
                    // Plans made without kinds (tests): declared.
                    if k == 0 { K_DECLARED } else { k }
                };
                let could = !f.looked && writer.is_some() && !land && kinds & (K_DECLARED | K_LOOKED) == 0;
                notes.push(Note {
                    seq: f.seq,
                    value: f.value,
                    copy: copy.range(),
                    asked,
                    piece: (x, y),
                    real,
                    title: !t.unchanged(x, y),
                    class,
                    kinds,
                    writer: writer.cloned(),
                    could,
                    went: false,
                });
            }
        }
    }
    let (mut free, mut free_bytes) = (0u64, 0u64);
    for &(x, y) in &rest {
        for (u, v) in without(x, y, &written) {
            free += 1;
            free_bytes += (v - u) as u64;
        }
    }
    let take = switch() && notes.iter().all(|n| n.could);
    ROUND_FREE[0].fetch_add(free, Relaxed);
    ROUND_FREE[1].fetch_add(free_bytes, Relaxed);
    lock(&ROUND).extend(notes);
    if !take {
        return None;
    }
    let mine: Vec<(usize, usize)> = {
        let mut m = Vec::new();
        let first = own.partition_point(|r| r.1 <= a);
        for &(x, y) in own[first..].iter().take_while(|r| r.0 < b) {
            let (x, y) = (x.max(a), y.min(b));
            if x < y {
                m.push((x, y));
            }
        }
        m
    };
    Some((rest, mine))
}

/// Counts the round's notes and keeps them for their landing's check.
fn commit(went: bool) -> bool {
    let notes = std::mem::take(&mut *lock(&ROUND));
    let free = ROUND_FREE[0].swap(0, Relaxed);
    let free_bytes = ROUND_FREE[1].swap(0, Relaxed);
    add(FREE, free);
    add(FREE_BYTES, free_bytes);
    let could = (free > 0 || !notes.is_empty()) && notes.iter().all(|n| n.could);
    if notes.is_empty() {
        return could;
    }
    static SAMPLES: AtomicU64 = AtomicU64::new(0);
    let mut kept = lock(&KEPT);
    for mut n in notes {
        n.went = went;
        let bytes = (n.piece.1 - n.piece.0) as u64;
        add(if went { WENT } else { WAITED }, 1);
        add(if went { WENT_BYTES } else { WAITED_BYTES }, bytes);
        add(CLASS + n.class as usize, 1);
        add(ALIASED, u64::from(n.writer.as_ref().is_some_and(|c| c.is_aliased())));
        add(TITLE, u64::from(n.title));
        for (i, k) in [K_MARKED, K_HEAPS, K_DECLARED, K_LOOKED].into_iter().enumerate() {
            add(KIND + i, u64::from(n.kinds & k != 0));
        }
        let size = if n.copy.1 < 1 << 16 {
            0
        } else if n.copy.1 < 4 << 20 {
            1
        } else {
            2
        };
        add(SIZE + size, 1);
        add(COULD, u64::from(n.could));
        if SAMPLES.fetch_add(1, Relaxed) < 16 {
            let writer = n.writer.as_ref().map(|c| (c.range(), c.is_aliased()));
            tracing::info!(
                went,
                seq = n.seq,
                value = n.value,
                copy = format_args!("{:#x}+{:#x}", n.copy.0, n.copy.1),
                asked = format_args!("{:#x}..{:#x}", n.asked.0, n.asked.1),
                piece = format_args!("{:#x}..{:#x}", n.piece.0, n.piece.1),
                writes = format_args!("{:x?}", &n.real[..n.real.len().min(4)]),
                title_wrote_it = n.title,
                class = ["its copy inside the refreshed one", "the refreshed copy inside its", "overlapping", "a land"]
                    [n.class as usize],
                kinds = n.kinds,
                writer = format_args!("{:x?}", writer),
                could = n.could,
                "VICTORY_LANDER=2: a refresh of a range a flight writes through another copy or lands in (sample, \
                 first 16; counted on the relay line)"
            );
        }
        if kept.len() < KEPT_MOST {
            kept.push(n);
        } else {
            add(DROPPED, 1);
        }
    }
    could
}

/// `refresh_ahead::decided`: the flush's refreshes are decided and none
/// waits (the round's pieces went ahead).
pub(super) fn decided() {
    commit(true);
}

/// `refresh_ahead::wait`, before the wait: the round's pieces wait.
pub(super) fn waiting() {
    LAST_COULD.store(u64::from(commit(false)), Relaxed);
}

/// `refresh_ahead::wait`, after a wait of `ns`: counted as one the rule
/// could take if every piece of its round could be and nothing else (title-
/// memory programs, untracked memory) made it wait (`only`). At most: the
/// copy's own parts may still wait for want of bytes from before.
pub(super) fn waited(only: bool, ns: u64) {
    if only && LAST_COULD.swap(0, Relaxed) == 1 {
        add(WAITS_COULD, 1);
        add(WAITS_COULD_NS, ns);
    }
}

/// [`super::land`], before flight `seq`'s landing work: its notes are
/// checked against its exact write set; where it met through a copy that is
/// not aliased, title memory and that copy's bytes are read.
pub(super) fn landing(seq: u64) {
    let mine: Vec<Note> = {
        let mut kept = lock(&KEPT);
        if kept.is_empty() {
            return;
        }
        let (mine, rest) = kept.drain(..).partition(|n| n.seq <= seq);
        *kept = rest;
        mine
    };
    if mine.is_empty() {
        return;
    }
    let mut compare: Vec<(bool, Arc<Shadow>, (usize, usize))> = Vec::new();
    {
        let l = line();
        let Some(f) = l.flights.iter().find(|f| f.seq == seq) else {
            add(DROPPED, mine.len() as u64);
            return;
        };
        for n in mine {
            if n.seq != seq {
                add(DROPPED, 1);
                continue;
            }
            add(CHECKED, 1);
            let (x, y) = n.piece;
            let by: Option<&Arc<Shadow>> = f.plan.copies.iter().find_map(|(c, ranges)| {
                let (u, v) = cut(c, x, y);
                (u < v && touches(ranges, u, v)).then_some(c)
            });
            let land = touches(&f.landing, x, y);
            if by.is_none() && !land {
                add(NOT_MET, 1);
                continue;
            }
            add(if by.is_some() { MET } else { MET_LAND }, 1);
            add(WENT_MET, u64::from(n.went));
            match by {
                Some(c) if !c.is_aliased() => compare.push((n.went, c.clone(), (x, y))),
                _ => add(NOT_COMPARED, 1),
            }
        }
    }
    let mut budget = COMPARE_MOST;
    let mut before = Vec::new();
    for (went, c, (x, y)) in compare {
        let (u, v) = cut(&c, x, y);
        let n = v.saturating_sub(u);
        if n == 0 || n > budget {
            add(NOT_COMPARED, 1);
            continue;
        }
        let mut title = vec![0u8; n];
        if !crate::host::read_into(u as *const u8, &mut title) {
            add(NOT_COMPARED, 1);
            continue;
        }
        budget -= n;
        let writer = c.host_bytes(u, v).to_vec();
        before.push(Before { went, seq, at: u, title, writer, copy: c.range(), from: (x as u64, y as u64) });
    }
    *lock(&LANDING) = before;
}

/// [`super::land`], after flight `seq`'s landing work: title memory over
/// the parts read in [`landing`] again; the bytes changed to the writer
/// copy's are the landing's.
pub(super) fn landed(seq: u64) {
    let before = std::mem::take(&mut *lock(&LANDING));
    static SAMPLES: AtomicU64 = AtomicU64::new(0);
    for b in before {
        if b.seq != seq {
            add(NOT_COMPARED, 1);
            continue;
        }
        let mut now = vec![0u8; b.title.len()];
        if !crate::host::read_into(b.at as *const u8, &mut now) {
            add(NOT_COMPARED, 1);
            continue;
        }
        let (by, others) = changed(&b.title, &b.writer, &now);
        add(COMPARED, 1);
        add(WROTE_BYTES, by);
        add(OTHERS_BYTES, others);
        if by > 0 {
            add(WROTE, 1);
            add(WENT_WROTE, u64::from(b.went));
            if SAMPLES.fetch_add(1, Relaxed) < 8 {
                tracing::info!(
                    seq,
                    went = b.went,
                    piece = format_args!("{:#x}..{:#x}", b.from.0, b.from.1),
                    writer = format_args!("{:#x}+{:#x}", b.copy.0, b.copy.1),
                    bytes = by,
                    "VICTORY_LANDER=2: a landing wrote bytes in a piece of another copy refreshed while it was in the air \
                     (sample, first 8; counted on the relay line)"
                );
            }
        }
    }
}

/// Bytes `now` changed from `title`: to the writer's byte (the landing's),
/// and otherwise (another writer's).
fn changed(title: &[u8], writer: &[u8], now: &[u8]) -> (u64, u64) {
    let n = title.len().min(writer.len()).min(now.len());
    let (mut by, mut others) = (0u64, 0u64);
    let mut i = 0;
    while i < n {
        if i + 8 <= n && title[i..i + 8] == now[i..i + 8] {
            i += 8;
            continue;
        }
        if title[i] != now[i] {
            if now[i] == writer[i] {
                by += 1;
            } else {
                others += 1;
            }
        }
        i += 1;
    }
    (by, others)
}

/// The `=2` relay line's part, per frame since the last line.
pub(crate) fn line_part(frames: f64) -> String {
    let f = frames.max(1.0);
    let s: Vec<u64> = STATS.iter().map(|a| a.swap(0, Relaxed)).collect();
    let n = |i: usize| s[i] as f64 / f;
    let kb = |i: usize| s[i] as f64 / 1024.0 / f;
    format!(
        "; refresh of another copy's range (VICTORY_RELAY_REFRESH_LANDS {}): pieces a flight writes {:.1} waited ({:.1} \
         KB), {:.1} went ahead ({:.1} KB); past a marked copy's end only {:.1} ({:.1} KB); the writer: its copy inside \
         the refreshed one {:.1}, the refreshed inside its copy {:.1}, overlapping {:.1}, a land {:.1}; writer aliased \
         {:.1}; the title wrote the piece itself {:.1}; there: marked pages {:.1}, heaps' views {:.1}, declared or land \
         {:.1}, looked at {:.1}; the refreshed copy under 64 KB {:.1}, under 4 MB {:.1}, larger {:.1}; the rule could \
         take {:.1} pieces, waits {:.1} ({:.1} ms; at most); at the landing: {:.1} checked, its exact write set met \
         {:.1} (a land {:.1}), not met {:.1}; compared {:.1}: the landing wrote there {:.1} ({} bytes), others wrote \
         meanwhile {} bytes, not compared {:.1}; went ahead and met {:.2} (pages), and the landing wrote there {:.2} \
         (expected 0; since the start {} / {}); dropped {}",
        if switch() { "on" } else { "off: counts only" },
        n(WAITED),
        kb(WAITED_BYTES),
        n(WENT),
        kb(WENT_BYTES),
        n(FREE),
        kb(FREE_BYTES),
        n(CLASS),
        n(CLASS + 1),
        n(CLASS + 2),
        n(CLASS + 3),
        n(ALIASED),
        n(TITLE),
        n(KIND),
        n(KIND + 1),
        n(KIND + 2),
        n(KIND + 3),
        n(SIZE),
        n(SIZE + 1),
        n(SIZE + 2),
        n(COULD),
        n(WAITS_COULD),
        s[WAITS_COULD_NS] as f64 / 1e6 / f,
        n(CHECKED),
        n(MET),
        n(MET_LAND),
        n(NOT_MET),
        n(COMPARED),
        n(WROTE),
        s[WROTE_BYTES],
        s[OTHERS_BYTES],
        n(NOT_COMPARED),
        n(WENT_MET),
        n(WENT_WROTE),
        ALL[WENT_MET].load(Relaxed),
        ALL[WENT_WROTE].load(Relaxed),
        s[DROPPED],
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn changed_tells_the_landings_bytes_from_a_title_threads() {
        let title = [0u8; 20];
        let mut writer = title;
        let mut now = title;
        writer[3] = 5;
        now[3] = 5; // the landing's
        now[9] = 7; // another writer's
        writer[12] = 4; // the writer's, not put back
        assert_eq!(super::changed(&title, &writer, &now), (1, 1));
        assert_eq!(super::without(0, 10, &[(2, 4), (6, 7)]), vec![(0, 2), (4, 6), (7, 10)]);
        assert_eq!(super::without(0, 10, &[(0, 12)]), Vec::<(usize, usize)>::new());
    }
}
