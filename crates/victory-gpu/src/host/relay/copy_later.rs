//! mac (`VICTORY_LANDER=2` with `VICTORY_RELAY_GPU_COPIES=1` and
//! `VICTORY_RELAY_COPY_LATER=1`, off by default; 1 December): the title
//! copies that `gpu_copies` left on the CPU for the reason "a landing
//! writes it", named and counted (always, with GPU copies on), and those of
//! them whose destination every flight in the air writes in place sent to
//! the GPU after all, with the source read now (`notes/relay.md`, "Title
//! copies a flight writes later").
//!
//! Why they stayed on the CPU [read]: `relay::copy_in_air` asks of both
//! sides that every flight that may write them does so on the GPU in place.
//! A GPU copy at the front of the next submission runs after those flights'
//! shaders on the queue, but before their landings on the CPU (copy-backs of
//! copies that are not aliased, what they land, bottom-of-pipe words): a
//! landing that writes the destination would put the flight's bytes over the
//! copy's (the console has the copy's), and a GPU copy that reads its source
//! in place would read it before a landing that writes the source.
//!
//! The source half of that test is too strict where the source is not read
//! in place: a source outside aliased memory is staged into upload memory at
//! the copy, after `relay::title_copy_from`'s gate (the wait for the flights
//! that write it, or `VICTORY_RELAY_READ_AHEAD`'s read, checked at their
//! landing), exactly as the CPU copy reads it. So with the switch a copy
//! whose destination's writers are all in place, and whose source a landing
//! or a copy not aliased writes, goes to the GPU with its source staged
//! (also when the source is aliased): the destination's bytes are ordered
//! behind the flights on the queue (the console's order), the source's are
//! the CPU copy's. A copy whose destination a landing writes stays on the
//! CPU (that needs the landing to leave the copied range alone: not built).
//!
//! Its own file and log part ([`line_part`]) so the relay's long format
//! strings and counter arrays stay as other changes left them.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::AtomicU64;
use std::sync::{Mutex, OnceLock};

use super::{Flight, KIND_HEAPS, KIND_MARKED, line, touches, writes};

/// `VICTORY_RELAY_COPY_LATER=1` (with the relay and GPU copies on).
pub(crate) fn on() -> bool {
    #[cfg(test)]
    if let n @ 1..=2 = FORCED.load(Relaxed) {
        return n == 2;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_RELAY_COPY_LATER").is_ok_and(|v| v.trim() == "1");
        if on && super::on() {
            tracing::info!(
                "VICTORY_RELAY_COPY_LATER=1: a title copy whose destination the flights in the air write in place and whose \
                 source a landing writes goes to the GPU behind them, its source read now"
            );
        }
        on
    })
}

/// Tests: 1 off, 2 on (0: the environment).
#[cfg(test)]
pub(crate) static FORCED: AtomicU64 = AtomicU64::new(0);

/// What meets one side of a copy that a flight does not write in place.
const LANDS: u8 = 1;
/// A bottom-of-pipe write.
const VALUES: u8 = 2;
/// A copy that is not aliased: a declared range (or a land in a plan made
/// without kinds).
const DECLARED: u8 = 4;
/// A copy not aliased: a marked declaration's pages.
const MARKED: u8 = 8;
/// A copy not aliased: the heaps' unordered views.
const HEAPS: u8 = 16;
/// A copy not aliased: a looked flight's exact write set.
const LOOKED: u8 = 32;
const NAMES: [&str; 6] = ["lands", "bottom-of-pipe", "declared (not aliased)", "marked (not aliased)", "heaps (not aliased)", "exact (not aliased)"];

fn names(bits: u8) -> String {
    let n: Vec<&str> = (0..6).filter(|i| bits & (1 << i) != 0).map(|i| NAMES[i]).collect();
    if n.is_empty() { "in place".into() } else { n.join("+") }
}

/// What of flight `f` writes `[a, b)` not in place: its landing (what it
/// lands, bottom-of-pipe words) or a copy of its plan that is not aliased.
fn not_in_place(f: &Flight, (a, b): (usize, usize)) -> u8 {
    let mut bits = 0;
    let values = |x: usize, y: usize| f.plan.values.iter().any(|&(at, _, n)| at < y && x < at.saturating_add(n));
    if values(a, b) {
        bits |= VALUES;
    }
    for &(x, y) in f.landing.iter().filter(|&&(x, y)| x < b && a < y) {
        let (x, y) = (x.max(a), y.min(b));
        if !f.plan.values.iter().any(|&(at, _, n)| at <= x && y <= at.saturating_add(n)) {
            bits |= LANDS;
        }
    }
    for (_, r) in f.plan.copies.iter().filter(|(c, _)| !c.is_aliased()) {
        for &(x, y) in r.iter().filter(|&&(x, y)| x < b && a < y) {
            let (x, y) = (x.max(a), y.min(b));
            bits |= if f.looked {
                LOOKED
            } else {
                match f.plan.kinds.iter().find(|&&(p, q, _)| p < y && x < q).map(|k| k.2) {
                    Some(KIND_HEAPS) => HEAPS,
                    Some(KIND_MARKED) => MARKED,
                    _ => DECLARED,
                }
            };
        }
    }
    bits
}

/// One side of flight `f` for the sample: what of it may write `[a, b)`.
fn describe(f: &Flight, (a, b): (usize, usize)) -> String {
    let mut parts = vec![names(not_in_place(f, (a, b)))];
    for (c, r) in &f.plan.copies {
        if touches(r, a, b) {
            let (start, len) = c.range();
            parts.push(format!(
                "copy {start:#x}+{len:#x}{}{}",
                if c.is_aliased() { " aliased" } else { "" },
                if c.marked() { " marked" } else { "" }
            ));
        }
    }
    let kinds: Vec<u8> = f.plan.kinds.iter().filter(|&&(p, q, _)| p < b && a < q).map(|k| k.2).collect();
    if !kinds.is_empty() {
        parts.push(format!("kinds {kinds:?}"));
    }
    if super::programs::meet(f, a, b) {
        parts.push("programs".into());
    }
    parts.join(", ")
}

/// Since the last line: copies [`decide`] was asked about (a side not in
/// place); of them the destination not in place, by what (lands,
/// bottom-of-pipe, a copy not aliased); only the source, of them with a
/// destination that waits (a flight writes it in place or reads it, or a
/// split's cut); gone to the GPU with the source staged, their bytes; GPU
/// copies noted for the check at the look, found written by a landing
/// (must be 0).
static COUNTS: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];
const ASKED: usize = 0;
const DST: usize = 1;
const DST_LANDS: usize = 2;
const DST_VALUES: usize = 3;
const DST_COPY: usize = 4;
const SRC_ONLY: usize = 5;
const SRC_ONLY_WAITS: usize = 6;
const STAGED: usize = 7;
const STAGED_BYTES: usize = 8;
const FOUND: usize = 9;
/// [`COUNTS`] since the start (tests; `FOUND` on the line).
static ALL: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];

fn count(at: usize, n: u64) {
    COUNTS[at].fetch_add(n, Relaxed);
    ALL[at].fetch_add(n, Relaxed);
}

/// Sample lines: the distinct cases seen (one line each, at most
/// [`SAMPLES_MOST`] a run).
static SEEN: Mutex<Vec<u64>> = Mutex::new(Vec::new());
const SAMPLES_MOST: usize = 24;

/// `gpu_copies::take`, a copy that `relay::copy_in_air` found not in place
/// (`split`: the cut copy of a split's later part, something in the air):
/// whether it goes to the GPU with its source staged (`true`) or keeps the
/// old path ("a landing writes it"). Counted and sampled with the switch
/// off too.
pub(crate) fn decide(dst: usize, src: usize, len: usize, split: bool) -> bool {
    let (d, s) = ((dst, dst.saturating_add(len)), (src, src.saturating_add(len)));
    let (mut dst_bits, mut src_bits, mut dst_waits) = (0u8, 0u8, split);
    let mut met: Vec<String> = Vec::new();
    let (in_air, sample) = {
        let l = line();
        let sample = SEEN.lock().unwrap_or_else(|e| e.into_inner()).len() < SAMPLES_MOST;
        for f in l.flights.iter() {
            let (dw, sw) = (writes(f, d), writes(f, s));
            if dw {
                dst_bits |= not_in_place(f, d);
                dst_waits = true;
            }
            if sw {
                src_bits |= not_in_place(f, s);
            }
            dst_waits |= touches(&f.plan.reads, d.0, d.1);
            if sample && (dw || sw) {
                met.push(format!(
                    "{}{}{}: dst [{}] src [{}]",
                    f.seq,
                    if f.looked { " looked" } else { "" },
                    if f.plan.marks { " K" } else { "" },
                    if dw { describe(f, d) } else { "-".into() },
                    if sw { describe(f, s) } else { "-".into() },
                ));
            }
        }
        (l.flights.len(), sample)
    };
    count(ASKED, 1);
    let go = if dst_bits != 0 {
        count(DST, 1);
        count(DST_LANDS, u64::from(dst_bits & LANDS != 0));
        count(DST_VALUES, u64::from(dst_bits & VALUES != 0));
        count(DST_COPY, u64::from(dst_bits & !(LANDS | VALUES) != 0));
        false
    } else {
        count(SRC_ONLY, 1);
        count(SRC_ONLY_WAITS, u64::from(dst_waits));
        // Only the source not in place and nothing to wait for at the
        // destination: the CPU copy (its source read as staging would).
        dst_waits && on()
    };
    if go {
        count(STAGED, 1);
        count(STAGED_BYTES, len as u64);
    }
    if sample {
        sample_line(dst, src, len, dst_bits, src_bits, dst_waits, go, in_air, met);
    }
    go
}

#[allow(clippy::too_many_arguments)]
fn sample_line(dst: usize, src: usize, len: usize, dst_bits: u8, src_bits: u8, dst_waits: bool, go: bool, in_air: usize, met: Vec<String>) {
    let copy = |at: usize| {
        let (a, b) = (at as u64, (at + len) as u64);
        match crate::shadow::find_aliased(a, b) {
            Some(c) => {
                let (start, n) = c.range();
                (start, format!("aliased {start:#x}+{n:#x}{}", if c.marked() { " marked" } else { "" }))
            }
            None => (0, "not aliased".to_string()),
        }
    };
    let ((dst_start, dst_copy), (src_start, src_copy)) = (copy(dst), copy(src));
    let key = (dst_start ^ src_start.rotate_left(17))
        ^ (len as u64).rotate_left(40)
        ^ (u64::from(dst_bits) << 56)
        ^ (u64::from(src_bits) << 48)
        ^ (u64::from(go) << 63);
    {
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        if seen.len() >= SAMPLES_MOST || seen.contains(&key) {
            return;
        }
        seen.push(key);
    }
    let own = |at: usize| crate::shadow::own_copy_over(at as u64, (at + len) as u64);
    tracing::info!(
        dst = %format!("{dst:#x}"),
        src = %format!("{src:#x}"),
        bytes = len,
        dst_copy,
        src_copy,
        own_over_dst = own(dst),
        own_over_src = own(src),
        dst_not_in_place = %names(dst_bits),
        src_not_in_place = %names(src_bits),
        dst_waits,
        to_gpu = go,
        in_air,
        ?met,
        "VICTORY_RELAY_COPY_LATER: a title copy a landing or a copy not aliased writes (one line per case)"
    );
}

/// A GPU copy into `[dst, dst + len)` was taken (behind the flights in the
/// air): the flights that may write it and are not looked at yet are noted;
/// at each one's look its exact write set is checked ([`looked`]).
struct Noted {
    d: (usize, usize),
    waiting: Vec<u64>,
}

static NOTED: Mutex<Vec<Noted>> = Mutex::new(Vec::new());
/// The most GPU copies kept for the check; past it the oldest go.
const NOTED_MOST: usize = 1024;

/// `gpu_copies::take` made a GPU copy into `[dst, dst + len)`.
pub(crate) fn went(dst: usize, len: usize) {
    let d = (dst, dst.saturating_add(len));
    let waiting: Vec<u64> = line().flights.iter().filter(|f| !f.looked && writes(f, d)).map(|f| f.seq).collect();
    if waiting.is_empty() {
        return;
    }
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    if noted.len() >= NOTED_MOST {
        noted.remove(0);
    }
    noted.push(Noted { d, waiting });
}

/// Flight `f`'s look is done (`relay::looked`, under the line's lock, its
/// exact write set in place): a GPU copy that went behind it while its
/// landing (or a copy of it not aliased) writes the copy's destination
/// would lose to that landing. Counted (must be 0).
pub(super) fn looked(f: &Flight) {
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    if noted.is_empty() {
        return;
    }
    let mut found = 0;
    noted.retain_mut(|n| {
        if !n.waiting.contains(&f.seq) {
            return true;
        }
        n.waiting.retain(|&s| s != f.seq);
        if not_in_place(f, n.d) != 0 {
            found += 1;
        }
        !n.waiting.is_empty()
    });
    drop(noted);
    if found > 0 {
        count(FOUND, found);
        if ALL[FOUND].load(Relaxed) == found {
            tracing::warn!(
                seq = f.seq,
                "VICTORY_RELAY_GPU_COPIES: a flight's landing writes where a GPU copy went behind it (the copy's bytes lose)"
            );
        }
    }
}

/// Tests: (asked, destination not in place, only the source, staged, found
/// at a look) since the start.
#[cfg(test)]
pub(crate) fn counts() -> [u64; 5] {
    [ASKED, DST, SRC_ONLY, STAGED, FOUND].map(|i| ALL[i].load(Relaxed))
}

/// The `=2` relay line's part (empty without GPU copies), per frame.
pub(crate) fn line_part(frames: f64) -> String {
    if super::gpu_copies::mode() == super::gpu_copies::Mode::Off {
        return String::new();
    }
    let f = frames.max(1.0);
    let c = COUNTS.each_ref().map(|n| n.swap(0, Relaxed) as f64 / f);
    format!(
        "; copy later (VICTORY_RELAY_COPY_LATER {}): title copies a landing or a copy not aliased writes {:.1}: the \
         destination {:.1} (lands {:.1}, bottom-of-pipe {:.1}, a copy not aliased {:.1}), only the source {:.1} (its \
         destination waits {:.1}); to the GPU with the source read now {:.1} ({:.1} KB); GPU copies whose destination \
         a landing writes, found at its look {:.2} (must be 0; since the start {})",
        if on() { "on" } else { "off: counts only" },
        c[ASKED],
        c[DST],
        c[DST_LANDS],
        c[DST_VALUES],
        c[DST_COPY],
        c[SRC_ONLY],
        c[SRC_ONLY_WAITS],
        c[STAGED],
        c[STAGED_BYTES] / 1024.0,
        c[FOUND],
        ALL[FOUND].load(Relaxed),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_later_names_join_the_bits() {
        assert_eq!(names(0), "in place");
        assert_eq!(names(LANDS | HEAPS), "lands+heaps (not aliased)");
        assert_eq!(names(LOOKED), "exact (not aliased)");
    }
}
