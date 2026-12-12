//! mac (1 December): the refresh wait with `VICTORY_LANDER=2`, decided at the
//! flush (`lander::at_flush` -> [`super::refresh`] -> here).
//!
//! **Counts (always with `=2`, no switch: they change nothing).** Each
//! refresh wait that waited (`Why::Refresh`) is counted with its ms by what
//! the ranges that made the flush wait met: the cause (title-memory programs
//! of a flight not looked at, which may write every copy; memory that is not
//! tracked; another copy's range or a land; the title wrote the page since)
//! and the flight's write set there (looked at: exact; programs; a declared
//! range or land; a marked write's pages; the heaps' unordered views), and
//! whether the rule below could have taken every one of them. A wait is
//! counted under each cause it met ("any") and, where it met one only,
//! "alone": a rule for one cause removes the waits that met it alone.
//!
//! **The rule (`VICTORY_RELAY_REFRESH_AHEAD=1`, off by default).** Where the
//! only causes are the title's writes and the programs of flights not looked
//! at, the refresh goes ahead instead of waiting:
//!
//! - In a range a flight may write (its declared range, a marked write's
//!   pages, the heaps' unordered views), on the very copy it writes, a page
//!   the title wrote since is merged byte by byte (`Shadow::merge_ahead`):
//!   the bytes the title changed go into the copy and into the bytes from
//!   before (the declaration's snapshot, or the page's saved bytes where it
//!   is armed); the GPU's bytes stay. Pages the title did not write are left
//!   alone, as before (the copy holds the GPU's newer bytes).
//! - A changed page with no bytes from before, where every flight that may
//!   write it has it only through the heaps' unordered views (not looked at):
//!   refreshed as usual (whole). Their landing would keep the title's page
//!   there (a marked page the title wrote and nothing saved: the title's
//!   bytes, `Shadow::marked_pages`), so the copy ends as in the plain order,
//!   or with the GPU's bytes if they come after the refresh.
//! - Title-memory programs of a flight not looked at (every copy until its
//!   look): the range is refreshed as usual if it has no untracked part, and
//!   kept with that flight; at its landing the pages its programs wrote back
//!   (`crate::memory::bind`, [`by_table`]) are checked against it: an
//!   overlap is counted ("touched", expected 0). Such a page the title wrote
//!   is the title's after the plain landing too (`Shadow::copy_back_page`:
//!   "the title's bytes kept"); the overlap counts the one case the plain
//!   order does not have: the refresh put the title's page over bytes the
//!   programs wrote earlier in the same flight, which they may read again.
//!
//! Everything else waits as before: another copy's range or a land (the next
//! submission would read the copy without the flight's bytes, which reach it
//! only through title memory at the landing), untracked memory, a page with
//! no bytes from before under a declared range, a marked write or a looked
//! flight, and more than [`KEPT_MOST`] ranges kept for the check. (Another
//! copy's range is named and checked at its landing in
//! [`super::refresh_lands`], whose switch lets some of it go ahead.)
//!
//! Races (see `notes/relay.md`, "The refresh wait" of 1 December): the merge
//! stores only bytes the title changed, so a GPU write before or after it
//! stays; a byte both wrote is the title's if the GPU wrote it first (the
//! console's order: the flight's write, then the title's later one; counted
//! as "both", expected 0) and the GPU's if the GPU writes it after the merge
//! (its copy-back sees it differ from the bytes from before). The merge and
//! the copy-backs hold the copy's `widened_source`. A later flight reads the
//! copy after the earlier one on the GPU queue: it sees the title's bytes
//! and the earlier flight's, as after the plain landing.

use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use super::{Flight, KIND_HEAPS, KIND_MARKED, MERGE, REFRESH_UPTO, STATS, Why, in_air, join, lander, line, touches};
use crate::shadow::Shadow;

/// Tests: 1 on, 2 off, else the environment.
#[cfg(test)]
pub(crate) static FORCED: AtomicU64 = AtomicU64::new(0);

/// `VICTORY_RELAY_REFRESH_AHEAD=1` with `VICTORY_LANDER=2`.
fn switch() -> bool {
    #[cfg(test)]
    match FORCED.load(Relaxed) {
        1 => return true,
        2 => return false,
        _ => {}
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_RELAY_REFRESH_AHEAD").is_ok_and(|v| v.trim() == "1");
        if on && super::on() {
            tracing::info!(
                "VICTORY_RELAY_REFRESH_AHEAD=1: a refresh under a flight's writes where the title wrote is merged byte by \
                 byte, and one met only by title-memory programs goes ahead (checked at their landing)"
            );
        }
        on
    })
}

// What the ranges that made a flush wait met (bits of [`ROUND`]).
const C_PROGRAMS: u64 = 1;
const C_UNTRACKED: u64 = 1 << 1;
const C_OTHER: u64 = 1 << 2;
const C_TITLE: u64 = 1 << 3;
const CAUSES: [u64; 4] = [C_PROGRAMS, C_UNTRACKED, C_OTHER, C_TITLE];
const K_LOOKED: u64 = 1 << 8;
const K_PROGRAMS: u64 = 1 << 9;
const K_DECLARED: u64 = 1 << 10;
const K_MARKED: u64 = 1 << 11;
const K_HEAPS: u64 = 1 << 12;
const KINDS: [u64; 5] = [K_LOOKED, K_PROGRAMS, K_DECLARED, K_MARKED, K_HEAPS];
/// A range that waited which the rule could not have taken.
const NOT_COULD: u64 = 1 << 16;

/// The bits of the ranges that said "later" since the last wait or decision
/// (the flush's decisions run on one thread, as [`REFRESH_UPTO`]).
static ROUND: AtomicU64 = AtomicU64::new(0);

// Counters (per line, and over the run for tests).
const WAITS: usize = 0;
const WAIT_NS: usize = 1;
/// Per cause: waits that met it, their ns; waits that met it alone, their ns.
const ANY: usize = 2;
const ANY_NS: usize = 6;
const ALONE: usize = 10;
const ALONE_NS: usize = 14;
/// Per kind: waits that met it, their ns.
const KIND: usize = 18;
const KIND_NS: usize = 23;
/// Waits whose every range the rule could have taken, their ns.
const COULD: usize = 28;
const COULD_NS: usize = 29;
/// The rule: ranges with a merge, pages merged, bytes merged, of them bytes
/// the GPU wrote first; ranges gone ahead of programs; pieces with no bytes
/// from before refreshed whole; ranges the rule could take that waited all
/// the same (a merge undone, too many kept).
const MERGED: usize = 30;
const MERGED_PAGES: usize = 31;
const MERGED_BYTES: usize = 32;
const BOTH: usize = 33;
const AHEAD_PROGRAMS: usize = 34;
const PLAIN: usize = 35;
const STILL: usize = 36;
/// The check at the landing of a flight with programs: ranges checked,
/// touched, pages touched; the same for ranges refreshed after its look
/// (which went on before this rule too).
const CHECKED: usize = 37;
const TOUCHED: usize = 38;
const TOUCHED_PAGES: usize = 39;
const CHECKED_LOOKED: usize = 40;
const TOUCHED_LOOKED: usize = 41;
/// Ranges not kept for the check (too many kept; after the look only).
const UNCHECKED: usize = 42;
const N: usize = 43;
static STATS2: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
static ALL: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];

fn add(i: usize, n: u64) {
    STATS2[i].fetch_add(n, Relaxed);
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
    pub(crate) const WAITS: usize = super::WAITS;
    /// Causes: programs, untracked, another copy, the title wrote.
    pub(crate) const ANY: usize = super::ANY;
    pub(crate) const ALONE: usize = super::ALONE;
    /// Kinds: looked, programs, declared, marked, heaps.
    pub(crate) const KIND: usize = super::KIND;
    pub(crate) const COULD: usize = super::COULD;
    pub(crate) const MERGED: usize = super::MERGED;
    pub(crate) const MERGED_BYTES: usize = super::MERGED_BYTES;
    pub(crate) const BOTH: usize = super::BOTH;
    pub(crate) const AHEAD_PROGRAMS: usize = super::AHEAD_PROGRAMS;
    pub(crate) const CHECKED: usize = super::CHECKED;
    pub(crate) const TOUCHED: usize = super::TOUCHED;
}

/// Ranges refreshed while a flight with title-memory programs was in the air
/// (its number, the range, whether it was looked at then), checked at its
/// landing; at most [`KEPT_MOST`].
static KEPT: Mutex<Vec<(u64, usize, usize, bool)>> = Mutex::new(Vec::new());
/// The same, of the flush being decided (kept once it does not wait).
static ROUND_KEPT: Mutex<Vec<(u64, usize, usize, bool)>> = Mutex::new(Vec::new());
/// The pages the programs of the flight landing now wrote back.
static PAGES: Mutex<Vec<usize>> = Mutex::new(Vec::new());
const KEPT_MOST: usize = 4096;

/// A flight in the air whose write set meets the range.
struct Met {
    looked: bool,
    /// Its write set in the range.
    written: Vec<(usize, usize)>,
    /// Which part of its plan each range is, in the range (not looked at).
    kinds: Vec<(usize, usize, u8)>,
}

impl Met {
    fn of(f: &Flight, from: usize, to: usize) -> Met {
        let near = |a: usize, b: usize| a < to && b > from;
        Met {
            looked: f.looked,
            written: f.written.iter().copied().filter(|&(a, b)| near(a, b)).collect(),
            kinds: if f.looked { Vec::new() } else { f.plan.kinds.iter().copied().filter(|&(a, b, _)| near(a, b)).collect() },
        }
    }

    /// The kind bits of its write set at `[a, b)` (none if it does not meet).
    fn kinds_at(&self, a: usize, b: usize) -> u64 {
        if !touches(&self.written, a, b) {
            return 0;
        }
        if self.looked {
            return K_LOOKED;
        }
        let mut bits = 0;
        for &(x, y, k) in &self.kinds {
            if x < b && a < y {
                bits |= match k {
                    KIND_MARKED => K_MARKED,
                    KIND_HEAPS => K_HEAPS,
                    _ => K_DECLARED,
                };
            }
        }
        // Plans made without kinds (tests): as `super::kind_of`.
        if bits == 0 { K_DECLARED } else { bits }
    }
}

/// [`super::refresh`]: what a refresh of `[address, address + len)` of
/// `copy` may do with flights in the air. As before this rule: what lies in
/// a flight's ranges of this very copy, tracked, the title having written no
/// page of it since, is left alone (the copy holds the GPU's newer bytes);
/// anything else a flight may write there (and anything at all while a
/// flight with title-memory programs is not looked at) waits for it. With
/// the switch, the module note's cases go ahead.
pub(super) fn refresh(copy: &Arc<Shadow>, address: usize, len: usize) -> lander::Refresh {
    if !in_air() {
        return lander::Refresh::All;
    }
    let (from, to) = (address, address.saturating_add(len));
    let key = Arc::as_ptr(copy) as usize;
    let mut written: Vec<(usize, usize)> = Vec::new();
    let mut own: Vec<(usize, usize)> = Vec::new();
    let mut met: Vec<Met> = Vec::new();
    // Flights with programs not looked at (every copy), and looked at, not landed.
    let (mut programs, mut looked): (Vec<u64>, Vec<u64>) = (Vec::new(), Vec::new());
    let mut upto = 0;
    {
        let l = line();
        for f in l.flights.iter() {
            if f.everywhere {
                programs.push(f.seq);
                upto = f.seq;
                continue;
            }
            if f.plan.memory {
                looked.push(f.seq);
            }
            if touches(&f.written, from, to) {
                join(&mut written, f.written.iter().copied().filter(|r| r.0 < to && r.1 > from));
                if let Some(&i) = f.index.get(&key) {
                    join(&mut own, f.plan.copies[i].1.iter().copied().filter(|r| r.0 < to && r.1 > from));
                }
                met.push(Met::of(f, from, to));
                upto = f.seq;
            }
        }
    }
    let t = copy.tracker().filter(|_| !copy.is_aliased());
    if upto == 0 {
        if !looked.is_empty()
            && let Some(t) = t
        {
            keep(&[], &looked, &refreshed(t, from, to));
        }
        return lander::Refresh::All;
    }
    let anywhere = !programs.is_empty();
    let mut bits = if anywhere { C_PROGRAMS | K_PROGRAMS } else { 0 };
    // The old rule's first range that waits: the title's (a byte-merge
    // candidate, `super::MERGE`) or not.
    let mut first: Option<bool> = None;
    let mut title: Vec<(usize, usize, bool)> = Vec::new();
    let mut parts = Vec::new();
    let mut lands_ahead: Vec<(usize, usize)> = Vec::new();
    let mut at = from;
    for &(a, b) in written.iter() {
        let (a, b) = (a.max(from), b.min(to));
        if a >= b {
            continue;
        }
        let mut cause = 0;
        if !lander::covers(&own, a, b) {
            cause |= C_OTHER;
        }
        match t {
            Some(t) => {
                if !t.untracked(a, b).is_empty() {
                    cause |= C_UNTRACKED;
                }
                if !t.unchanged(a, b) {
                    cause |= C_TITLE;
                }
            }
            None => cause |= C_UNTRACKED,
        }
        // mac (`super::refresh_lands`): the parts no flight writes on this
        // copy, named and kept for the check; with its switch they may go
        // ahead, and this copy's own parts keep their causes.
        let mut pieces = vec![(a, b, cause)];
        if cause & C_OTHER != 0
            && cause & C_UNTRACKED == 0
            && let Some(t) = t
            && let Some((go, mine)) = super::refresh_lands::other(copy, t, (from, to), (a, b), &own)
        {
            lands_ahead.extend(go);
            pieces = mine.into_iter().map(|(x, y)| (x, y, if t.unchanged(x, y) { 0 } else { C_TITLE })).collect();
        }
        for (a, b, cause) in pieces {
            if cause != 0 {
                bits |= cause | met.iter().fold(0, |k, m| k | m.kinds_at(a, b));
                first.get_or_insert(cause & (C_OTHER | C_UNTRACKED) == 0);
            }
            if cause == C_TITLE {
                // No bytes from before: the ordinary refresh, where only the
                // heaps' unordered views of flights not looked at may write it.
                let plain = met.iter().all(|m| m.kinds_at(a, b) & !K_HEAPS == 0);
                title.push((a, b, plain));
            }
        }
        if at < a {
            parts.push((at, a - at));
        }
        at = b;
    }
    if at < to {
        parts.push((at, to - at));
    }
    if !lands_ahead.is_empty() {
        parts.extend(lands_ahead.iter().map(|&(x, y)| (x, y - x)));
        parts.sort_unstable();
    }
    if t.is_none() {
        bits |= C_UNTRACKED;
    }
    if bits & (C_PROGRAMS | C_UNTRACKED | C_OTHER | C_TITLE) == 0 {
        if !looked.is_empty()
            && let Some(t) = t
        {
            keep(&[], &looked, &refreshed(t, from, to));
        }
        lander::count_cut();
        return lander::Refresh::Parts(parts);
    }
    // Could the rule take it? Only the title's writes and programs.
    let could = t.is_some_and(|t| !anywhere || t.untracked(from, to).is_empty())
        && bits & (C_UNTRACKED | C_OTHER) == 0
        && title.iter().all(|&(a, b, plain)| copy.merge_ahead(a, b, true, plain).is_some());
    if could && switch() {
        if let Some(t) = t
            && let Some(parts) = ahead(copy, t, (from, to), &title, parts, &programs, &looked, anywhere)
        {
            return lander::Refresh::Parts(parts);
        }
        add(STILL, 1);
    }
    if !anywhere && t.is_some() && first == Some(true) {
        STATS[MERGE].fetch_add(1, Relaxed);
    }
    ROUND.fetch_or(bits | if could && !switch() { 0 } else { NOT_COULD }, Relaxed);
    REFRESH_UPTO.fetch_max(upto, Relaxed);
    lander::Refresh::Later
}

/// The rule for a range it can take: the title's pieces merged, the rest
/// refreshed as `parts` (plus the merge's pieces with no bytes from before),
/// kept for the programs' check. `None`: it waits all the same.
#[allow(clippy::too_many_arguments)]
fn ahead(
    copy: &Arc<Shadow>,
    t: &crate::watch::Tracked,
    (from, to): (usize, usize),
    title: &[(usize, usize, bool)],
    mut parts: Vec<(usize, usize)>,
    programs: &[u64],
    looked: &[u64],
    anywhere: bool,
) -> Option<Vec<(usize, usize)>> {
    // Gone ahead of programs only while their check has room (after their
    // look the ranges are counted only, as before).
    let pages = if anywhere || !looked.is_empty() { refreshed(t, from, to) } else { Vec::new() };
    if anywhere {
        let round = ROUND_KEPT.lock().unwrap_or_else(|e| e.into_inner()).len();
        let kept = KEPT.lock().unwrap_or_else(|e| e.into_inner()).len();
        if kept + round + pages.len() * (programs.len() + looked.len()) > KEPT_MOST {
            return None;
        }
    }
    let (mut ranges, mut merged_pages, mut bytes, mut both, mut plain) = (0, 0, 0, 0, 0);
    for &(a, b, ok) in title {
        let merged = copy.merge_ahead(a, b, false, ok)?;
        ranges += u64::from(merged.pages > 0);
        merged_pages += merged.pages;
        bytes += merged.bytes;
        both += merged.both;
        plain += merged.plain.len() as u64;
        parts.extend(merged.plain.iter().map(|&(x, y)| (x, y - x)));
    }
    parts.sort_unstable();
    add(MERGED, ranges);
    add(MERGED_PAGES, merged_pages);
    add(MERGED_BYTES, bytes);
    add(BOTH, both);
    add(PLAIN, plain);
    add(AHEAD_PROGRAMS, u64::from(anywhere));
    if anywhere || !looked.is_empty() {
        keep(programs, looked, &pages);
    }
    Some(parts)
}

/// What a refresh (or merge) of `[from, to)` of a copy tracked by `t` takes
/// now: its changed pages and its untracked parts.
fn refreshed(t: &crate::watch::Tracked, from: usize, to: usize) -> Vec<(usize, usize)> {
    let page = crate::watch::PAGE;
    let mut out: Vec<(usize, usize)> =
        t.changed_pages(from, to).into_iter().map(|p| ((p * page).max(from), ((p + 1) * page).min(to))).collect();
    join(&mut out, t.untracked(from, to));
    out
}

/// Keeps `ranges` with the flights with programs in the air (`programs`:
/// not looked at, `looked`: looked at) for the check at their landing, once
/// the flush does not wait.
fn keep(programs: &[u64], looked: &[u64], ranges: &[(usize, usize)]) {
    let mut round = ROUND_KEPT.lock().unwrap_or_else(|e| e.into_inner());
    for (&seq, after) in programs.iter().map(|s| (s, false)).chain(looked.iter().map(|s| (s, true))) {
        for &(a, b) in ranges {
            if a < b {
                round.push((seq, a, b, after));
            }
        }
    }
}

/// `lander::at_flush`: the flush's refreshes are decided and none waits.
pub(crate) fn decided() {
    super::take_refresh_upto();
    ROUND.store(0, Relaxed);
    super::refresh_lands::decided();
    let mut round = std::mem::take(&mut *ROUND_KEPT.lock().unwrap_or_else(|e| e.into_inner()));
    if round.is_empty() {
        return;
    }
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let room = KEPT_MOST.saturating_sub(kept.len());
    if round.len() > room {
        add(UNCHECKED, (round.len() - room) as u64);
        round.truncate(room);
    }
    kept.extend(round);
}

/// `lander::at_flush`: a refresh must wait (the flights concerned land, then
/// it is decided again): waits, counted by what its ranges met.
pub(crate) fn wait() {
    let upto = super::take_refresh_upto();
    let bits = ROUND.swap(0, Relaxed);
    ROUND_KEPT.lock().unwrap_or_else(|e| e.into_inner()).clear();
    super::refresh_lands::waiting();
    let started = Instant::now();
    if !super::wait_upto(Why::Refresh, upto) {
        return;
    }
    let ns = started.elapsed().as_nanos() as u64;
    super::refresh_lands::waited(bits & (C_PROGRAMS | C_UNTRACKED) == 0, ns);
    add(WAITS, 1);
    add(WAIT_NS, ns);
    let causes = bits & CAUSES.iter().fold(0, |a, c| a | c);
    for (i, &c) in CAUSES.iter().enumerate() {
        if causes & c != 0 {
            add(ANY + i, 1);
            add(ANY_NS + i, ns);
            if causes == c {
                add(ALONE + i, 1);
                add(ALONE_NS + i, ns);
            }
        }
    }
    for (i, &k) in KINDS.iter().enumerate() {
        if bits & k != 0 {
            add(KIND + i, 1);
            add(KIND_NS + i, ns);
        }
    }
    if causes != 0 && bits & NOT_COULD == 0 {
        add(COULD, 1);
        add(COULD_NS, ns);
    }
}

/// `crate::memory::bind`, at a landing (our thread): the pages its
/// title-memory programs wrote back (or withheld).
pub(crate) fn by_table(pages: impl Iterator<Item = usize>) {
    if !super::on() || KEPT.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
        return;
    }
    PAGES.lock().unwrap_or_else(|e| e.into_inner()).extend(pages);
}

/// [`super::land`]: flight `seq` has landed: the ranges kept with it are
/// checked against the pages its programs wrote back.
pub(super) fn landed(seq: u64) {
    let mut pages = std::mem::take(&mut *PAGES.lock().unwrap_or_else(|e| e.into_inner()));
    let mine: Vec<(u64, usize, usize, bool)> = {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        if kept.is_empty() {
            return;
        }
        let (mine, rest) = kept.drain(..).partition(|k| k.0 <= seq);
        *kept = rest;
        mine
    };
    pages.sort_unstable();
    pages.dedup();
    let page = crate::watch::PAGE;
    for (s, a, b, after) in mine {
        // Kept with a flight landed before (its check ran then): dropped.
        if s != seq {
            continue;
        }
        let first = pages.partition_point(|&p| p + page <= a);
        let hit = pages[first..].iter().take_while(|&&p| p < b).count() as u64;
        add(if after { CHECKED_LOOKED } else { CHECKED }, 1);
        if hit > 0 {
            add(if after { TOUCHED_LOOKED } else { TOUCHED }, 1);
            if !after {
                add(TOUCHED_PAGES, hit);
            }
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| {
                tracing::warn!(
                    seq,
                    from = format_args!("{a:#x}"),
                    bytes = b - a,
                    pages = hit,
                    after_look = after,
                    "VICTORY_LANDER=2: a refresh made while a flight with title-memory programs was in the air met \
                     pages they wrote (logged once; counted on the relay line)"
                );
            });
        }
    }
}

/// The `=2` relay line's part, per frame since the last line.
pub(crate) fn line_part(frames: f64) -> String {
    let f = frames.max(1.0);
    let s: Vec<u64> = STATS2.iter().map(|a| a.swap(0, Relaxed)).collect();
    let n = |i: usize| s[i] as f64 / f;
    let ms = |i: usize| s[i] as f64 / 1e6 / f;
    let pair = |i: usize| format!("{:.1}/{:.1} ({:.1}/{:.1} ms)", n(ANY + i), n(ALONE + i), ms(ANY_NS + i), ms(ALONE_NS + i));
    let kind = |i: usize| format!("{:.1} ({:.1} ms)", n(KIND + i), ms(KIND_NS + i));
    format!(
        "; refresh waits by what they met (VICTORY_RELAY_REFRESH_AHEAD {}): {:.1} in {:.1} ms; causes, any/alone: \
         title-memory programs not looked at {}, untracked {}, another copy's range or a land {}, the title wrote the \
         page since {}; the write set there: looked at (exact) {}, programs {}, declared or land {}, marked pages {}, \
         heaps' unordered views {}; the rule could take {:.1} ({:.1} ms); ahead: {:.1} ranges merged ({:.1} pages, \
         {:.1} KB), {:.1} ranges gone ahead of programs, {:.1} pieces refreshed whole (no bytes from before, heaps' \
         views only), {:.1} waited all the same; bytes both the title and a flight wrote {} (the title's over the \
         GPU's; expected 0, since the start {}); programs' check at their landing: {:.1} ranges, {:.2} touched ({} \
         pages; expected 0, since the start {}); refreshed after their look (went on before too) {:.1}, touched {:.2}; \
         not kept {}",
        if switch() { "on" } else { "off: counts only" },
        n(WAITS),
        ms(WAIT_NS),
        pair(0),
        pair(1),
        pair(2),
        pair(3),
        kind(0),
        kind(1),
        kind(2),
        kind(3),
        kind(4),
        n(COULD),
        ms(COULD_NS),
        n(MERGED),
        n(MERGED_PAGES),
        s[MERGED_BYTES] as f64 / 1024.0 / f,
        n(AHEAD_PROGRAMS),
        n(PLAIN),
        n(STILL),
        s[BOTH],
        ALL[BOTH].load(Relaxed),
        n(CHECKED),
        n(TOUCHED),
        s[TOUCHED_PAGES],
        ALL[TOUCHED].load(Relaxed),
        n(CHECKED_LOOKED),
        n(TOUCHED_LOOKED),
        s[UNCHECKED],
    )
}

/// verify2 (`VICTORY_LANDER=verify2`, counts only): at the plain copy-backs,
/// pieces the GPU wrote where title memory differs from the bytes from
/// before too (where a merge ahead would have put the title's bytes in), and
/// bytes both changed (the merge's "both"; the plain copy-back keeps the
/// GPU's).
static VERIFY: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static VERIFY_ALL: AtomicU64 = AtomicU64::new(0);

/// verify2 (`Shadow::copy_back_or_not`, `Shadow::marked_pages`): a piece
/// about to go back: the copy's bytes (`host`), the bytes from before
/// (`old`) and title memory as read (`title`).
pub(crate) fn verify_both(host: &[u8], old: &[u8], title: &[u8]) {
    let n = host.len().min(old.len()).min(title.len());
    if title[..n] == old[..n] || host[..n] == old[..n] {
        return;
    }
    let both = (0..n).filter(|&i| host[i] != old[i] && title[i] != old[i]).count() as u64;
    VERIFY[0].fetch_add(1, Relaxed);
    VERIFY[1].fetch_add(both, Relaxed);
    VERIFY_ALL.fetch_add(both, Relaxed);
}

/// Tests: [`verify_both`]'s bytes over the run.
#[cfg(test)]
pub(crate) fn verify_counts() -> u64 {
    VERIFY_ALL.load(Relaxed)
}

/// The verify2 line's part, per frame since the last line.
pub(crate) fn verify_part(frames: f64) -> String {
    let f = frames.max(1.0);
    let [pieces, both] = VERIFY.each_ref().map(|a| a.swap(0, Relaxed));
    format!(
        "; refresh ahead (verify2: counts only, at the plain copy-backs): {:.1} pieces the GPU wrote where the title \
         changed bytes too (a merge ahead would take them), {} bytes both changed (expected 0; since the start {})",
        pieces as f64 / f,
        both,
        VERIFY_ALL.load(Relaxed),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn verify_both_counts_bytes_the_gpu_and_the_title_both_changed() {
        let before = super::verify_counts();
        let old = [0u8; 16];
        let (mut host, mut title) = (old, old);
        host[2] = 1; // the GPU's
        host[5] = 1; // both
        title[5] = 2;
        title[9] = 3; // the title's
        super::verify_both(&host, &old, &title);
        assert_eq!(super::verify_counts() - before, 1);
        // The title changed nothing: nothing counted.
        super::verify_both(&host, &old, &old);
        assert_eq!(super::verify_counts() - before, 1);
    }
}
