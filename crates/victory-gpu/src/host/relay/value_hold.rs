//! mac (`VICTORY_LANDER=2`, 1 December, prep127): a queue's head held at a
//! value wait that no flight's bottom-of-pipe write meets, while a flight in
//! the air may write the word some other way, stays held instead of
//! settling everything in the air (`VICTORY_RELAY_VALUE_HOLD=1`, off by
//! default).
//!
//! **The settle it replaces** ([`super::value_waits`], after notmytempo's
//! `late_met`): where a flight in the air may write a waited word (its
//! declared ranges or landing, or title-memory programs not looked at yet,
//! which count as "every copy"), the pumping thread waited until every
//! flight in the air had landed (`Why::Value`, "a value wait no flight's
//! write meets"), then the pump tested the waits again. In the runs of 1
//! December every such settle met only title-memory programs not looked at,
//! and after every one the waits still did not hold [run 13-20-59: 0.9
//! settles a frame, 29 ms, all of them unmet]: the settle freed nothing.
//!
//! **Why holding keeps the order.** The head goes to the GPU only once its
//! waits hold in title memory (or a flight's known bottom-of-pipe value
//! meets them, [`super::met_ahead`]); the settle does not change that test,
//! only when it is made. A flight's writes reach title memory at its landing
//! (copy-back, then its Signals) with or without a settle. Held, the head is
//! tested again at every pump (the title's submissions and fence polls, the
//! queues' 2 ms timer), so a word a landing writes is seen within about 2 ms
//! of that landing and the head goes to the host queue behind that flight,
//! as after the settle; one the title writes is seen as without flights. A
//! wait that never holds is held as before, until the queues' valve (10 s).
//!
//! **What can differ** (counted, [`line_part`]): after the settle the waits
//! were tested with every flight given before it landed. Held, the head can
//! go while some of those are still in the air (the title met the wait
//! meanwhile, or an earlier landing did); if one of them then changes the
//! word, the head went on a value the settle would not have tested ("a word
//! changed after its head went by a flight given before its last test",
//! must be 0). A landing that changes a held word before its head goes is
//! what the settle would have found (counted; "then it held": the settle's
//! frees, which the timeline's "value-wait settles ..., after which the wait
//! still did not hold" counts as their difference).
//!
//! **Counts in both arms** (without the switch the settle is made and the
//! same book is kept): from the first test of a head to its waits seen to
//! hold in title memory (around the landing of a flight that may write them,
//! else at landings and tests at most once a millisecond, and at the line:
//! about a landing's spacing after the pump lets it go), and what in the air
//! could write the word: a flight's write set, title-memory programs inside
//! their reach (or with no table found), or such programs outside their
//! reach (only "every copy": what testing the reach alone would have
//! spared). Each word read is a call to the Wine server
//! (`crate::host::read_into`), so only held heads are read, none under the
//! line's lock.
//!
//! Its own file and log part ([`line_part`]) so the relay's long format
//! strings and counter arrays stay as other changes left them.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use super::{Flight, line, programs, touches};
use crate::hold::ValueWait;

/// Tests: 1 on, 2 off, else the environment.
#[cfg(test)]
pub(crate) static FORCED: AtomicU64 = AtomicU64::new(0);

/// `VICTORY_RELAY_VALUE_HOLD=1` with `VICTORY_LANDER=2`.
fn switch() -> bool {
    #[cfg(test)]
    match FORCED.load(Relaxed) {
        1 => return true,
        2 => return false,
        _ => {}
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_RELAY_VALUE_HOLD").is_ok_and(|v| v.trim() == "1");
        if on && super::on() {
            tracing::info!(
                "VICTORY_RELAY_VALUE_HOLD=1: a value wait a flight in the air may write and no bottom-of-pipe write \
                 meets holds its queue's head (tested again at every pump) instead of settling everything in the air"
            );
        }
        on
    })
}

/// A queue's head tested here: its waits that did not hold.
struct Entry {
    id: u64,
    waits: Vec<ValueWait>,
    /// Its first test here.
    first: Instant,
    /// The last flight given at its last test here: the settle would have
    /// landed every flight up to it before testing the waits again.
    upto: u64,
    /// When its waits were first seen to hold in title memory (the pump lets
    /// the head go then, at the latest at its next look).
    released: Option<Instant>,
    /// Its words read just after its first test: "before" for a landing
    /// that was under way then ([`landing`]).
    words: Option<Vec<Option<u64>>>,
}

struct Book {
    entries: Vec<Entry>,
    next: u64,
    /// The last look at whether held heads hold ([`check`]).
    checked: Option<Instant>,
}

static BOOK: Mutex<Book> = Mutex::new(Book { entries: Vec::new(), next: 0, checked: None });
/// [`BOOK`] is not empty (asked without the lock, at every landing).
static ANY: AtomicBool = AtomicBool::new(false);

fn book() -> MutexGuard<'static, Book> {
    BOOK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Heads kept at most (the oldest leaves, counted).
const MOST: usize = 32;
/// As the queues' valve (`crate::queue`): a head held this long runs anyway.
const VALVE: Duration = Duration::from_secs(10);
/// Held heads are looked at (their words read: a call to the Wine server
/// each) at most this often at landings and tests ([`check`]).
const CHECK_EVERY: Duration = Duration::from_millis(1);

// Counters (per line, and over the run for tests).
/// Tests of a head a flight in the air may write (each would have settled),
/// the heads among them (first tests).
const TESTS: usize = 0;
const HEADS: usize = 1;
/// The heads by what in the air could write the word: a flight's write set
/// (declared, landed, or its exact set once looked at); title-memory
/// programs not looked at, inside their reach or with no table found; such
/// programs outside their reach (only "every copy").
const IN_WRITTEN: usize = 2;
const IN_REACH: usize = 3;
const OUTSIDE_REACH: usize = 4;
/// Landings that changed a held word (one they may write) before its head
/// went; of them, those after which its waits held.
const CHANGED: usize = 5;
const FREED: usize = 6;
/// Heads seen to hold, the microseconds from their first test (summed) and
/// the longest.
const RELEASED: usize = 7;
const HELD_US: usize = 8;
const HELD_MAX_US: usize = 9;
/// Heads held past the valve without holding; heads dropped as the book was
/// full (must be 0).
const NEVER: usize = 10;
const FULL: usize = 11;
/// A landing of a flight given before a head's last test changed its word
/// after the head went (must be 0). Only the words a landing may write are
/// read around it (its write set, what it lands, its programs' reach).
const AFTER: usize = 12;
const N: usize = 13;
static STATS: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
static ALL: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
/// Sample lines logged (heads, words changed after the head went).
static SAMPLES: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
const SAMPLES_MOST: u64 = 4;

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

/// Tests: the book emptied (heads a test left held).
#[cfg(test)]
pub(crate) fn reset() {
    book().entries.clear();
    ANY.store(false, Relaxed);
}

/// A wait's bytes in title memory.
fn place(w: &ValueWait) -> (usize, usize) {
    (w.address as usize, w.address as usize + usize::from(w.bytes))
}

/// Whether `waits` hold in title memory (as the pump tests them: a
/// comparison not known counts as holding).
fn holds(waits: &[ValueWait]) -> bool {
    let read = |at: u64, bytes: u8| super::read_word(at as usize, usize::from(bytes));
    waits.iter().all(|w| w.holds(&read) != Some(false))
}

/// The words `waits` read, now.
fn words(waits: &[ValueWait]) -> Vec<Option<u64>> {
    waits.iter().map(|w| super::read_word(w.address as usize, usize::from(w.bytes))).collect()
}

/// Whether `waits` hold for the `words` read ([`holds`]'s test).
fn met(waits: &[ValueWait], words: &[Option<u64>]) -> bool {
    waits.iter().zip(words).all(|(w, v)| match v {
        Some(v) => w.holds_for(*v) != Some(false),
        None => true,
    })
}

/// What in the air could write `ranges` (a class of [`IN_WRITTEN`],
/// [`IN_REACH`], [`OUTSIDE_REACH`], the first that any flight meets), as
/// [`super::value_waits`] tests "may write".
fn class<'a>(flights: impl Iterator<Item = &'a Flight>, ranges: &[(usize, usize)]) -> Option<usize> {
    flights
        .filter_map(|f| {
            if ranges.iter().any(|&(a, b)| touches(&f.written, a, b)) {
                Some(IN_WRITTEN)
            } else if !f.everywhere {
                None
            } else if ranges.iter().any(|&(a, b)| programs::meet(f, a, b)) {
                Some(IN_REACH)
            } else {
                Some(OUTSIDE_REACH)
            }
        })
        .min()
}

/// Whether flight `f`'s landing may write a word `e` waits on.
fn may_land(f: &Flight, e: &Entry) -> bool {
    e.waits.iter().any(|w| {
        let (a, b) = place(w);
        lands_in(f, a, b)
    })
}

/// Whether flight `f`'s landing may write `[a, b)`: its write set, what it
/// lands, its title-memory programs' reach (with no table found, anywhere).
fn lands_in(f: &Flight, a: usize, b: usize) -> bool {
    touches(&f.written, a, b)
        || touches(&f.landing, a, b)
        || match &f.plan.programs {
            Some(reach) => reach.iter().any(|r| touches(r, a, b)),
            None => f.plan.memory,
        }
}

fn release(e: &mut Entry, now: Instant) {
    e.released = Some(now);
    let us = now.saturating_duration_since(e.first).as_micros() as u64;
    add(RELEASED, 1);
    add(HELD_US, us);
    STATS[HELD_MAX_US].fetch_max(us, Relaxed);
    ALL[HELD_MAX_US].fetch_max(us, Relaxed);
}

/// Held heads whose waits hold now are released (unless looked at less than
/// `every` ago).
fn check(b: &mut Book, now: Instant, every: Duration) {
    if b.checked.is_some_and(|at| now.saturating_duration_since(at) < every) {
        return;
    }
    b.checked = Some(now);
    for e in b.entries.iter_mut().filter(|e| e.released.is_none()) {
        if holds(&e.waits) {
            release(e, now);
        }
    }
}

/// Released heads leave once every flight the settle would have landed has
/// landed (`landed`); held ones past the valve leave (counted).
fn prune(b: &mut Book, landed: u64, now: Instant) {
    b.entries.retain(|e| match e.released {
        Some(_) => e.upto > landed,
        None => {
            let old = now.saturating_duration_since(e.first) >= VALVE;
            if old {
                add(NEVER, 1);
            }
            !old
        }
    });
    ANY.store(!b.entries.is_empty(), Relaxed);
}

/// [`super::value_waits`]: a queue's head at `waits` (none holds now; their
/// bytes `ranges`), no bottom-of-pipe write in the air meets them, and a
/// flight in the air may write them otherwise. Kept in the book (both arms);
/// whether to hold it instead of settling (the switch).
pub(super) fn held(waits: &[ValueWait], ranges: &[(usize, usize)]) -> bool {
    let on = switch();
    let (given, landed, class, in_air) = {
        let l = line();
        (l.given, l.landed, class(l.flights.iter(), ranges), l.flights.len())
    };
    add(TESTS, 1);
    let now = Instant::now();
    let fresh: Option<u64> = {
        let mut b = book();
        check(&mut b, now, CHECK_EVERY);
        prune(&mut b, landed, now);
        match b.entries.iter_mut().find(|e| e.released.is_none() && e.waits == waits) {
            Some(e) => {
                e.upto = e.upto.max(given);
                None
            }
            None => {
                if b.entries.len() >= MOST {
                    b.entries.remove(0);
                    add(FULL, 1);
                }
                let id = b.next;
                b.next += 1;
                b.entries.push(Entry { id, waits: waits.to_vec(), first: now, upto: given, released: None, words: None });
                ANY.store(true, Relaxed);
                Some(id)
            }
        }
    };
    if let Some(id) = fresh {
        // (Read outside the book's lock: a call to the Wine server.)
        let read = words(waits);
        if let Some(e) = book().entries.iter_mut().find(|e| e.id == id) {
            e.words = Some(read);
        }
        add(HEADS, 1);
        if let Some(class) = class {
            add(class, 1);
        }
        if SAMPLES[0].fetch_add(1, Relaxed) < SAMPLES_MOST {
            let class = match class {
                Some(IN_WRITTEN) => "a flight's write set",
                Some(IN_REACH) => "title-memory programs' reach (or no table)",
                Some(_) => "title-memory programs outside their reach (every copy)",
                None => "landed meanwhile",
            };
            tracing::info!(
                ?waits,
                class,
                in_air,
                held = on,
                "VICTORY_LANDER=2: a value wait a flight in the air may write (sample; held if VICTORY_RELAY_VALUE_HOLD=1, \
                 else settled)"
            );
        }
    }
    on
}

/// [`super::land`]: flight `seq`'s landing (`work`: its copy-back, work for
/// after, bottom-of-pipe writes and Signals), with the held words it may
/// write read before and after it (none read under the line's lock).
pub(super) fn landing(seq: u64, work: Box<dyn FnOnce() + Send>) {
    // Heads tested from now on (ids from `first_late`) are compared with the
    // words read at their first test, also when none is held now.
    let (first_late, any) = {
        let b = book();
        (b.next, !b.entries.is_empty())
    };
    // The heads held now whose words this landing may write.
    let watched: Vec<(u64, Vec<ValueWait>)> = if any {
        let l = line();
        match l.flights.iter().find(|f| f.seq == seq) {
            Some(f) => book()
                .entries
                .iter()
                .filter(|&e| e.id < first_late && may_land(f, e))
                .map(|e| (e.id, e.waits.clone()))
                .collect(),
            None => Vec::new(),
        }
    } else {
        Vec::new()
    };
    let before: Vec<Vec<Option<u64>>> = watched.iter().map(|(_, waits)| words(waits)).collect();
    let now = Instant::now();
    if any {
        let mut b = book();
        // Those that hold before it were let go before it.
        for ((id, waits), was) in watched.iter().zip(&before) {
            if let Some(e) = b.entries.iter_mut().find(|e| e.id == *id && e.released.is_none())
                && met(waits, was)
            {
                release(e, now);
            }
        }
        check(&mut b, now, CHECK_EVERY);
    }
    // Released at or after this: not before this landing.
    let started = Instant::now();
    work();
    if !ANY.load(Relaxed) {
        return;
    }
    // Heads first tested while it was under way (their test found the waits
    // unmet): their words read then stand for "before".
    let late: Vec<(u64, Vec<ValueWait>, Vec<Option<u64>>)> = {
        let l = line();
        match l.flights.iter().find(|f| f.seq == seq) {
            Some(f) => book()
                .entries
                .iter()
                .filter(|&e| e.id >= first_late && may_land(f, e))
                .filter_map(|e| Some((e.id, e.waits.clone(), e.words.clone()?)))
                .collect(),
            None => Vec::new(),
        }
    };
    let compared: Vec<(u64, Vec<ValueWait>, Vec<Option<u64>>)> =
        watched.into_iter().zip(before).map(|((id, waits), was)| (id, waits, was)).chain(late).collect();
    let after: Vec<Vec<Option<u64>>> = compared.iter().map(|(_, waits, _)| words(waits)).collect();
    let now = Instant::now();
    let mut b = book();
    for ((id, waits, was), is) in compared.iter().zip(&after) {
        if was == is {
            continue;
        }
        let Some(e) = b.entries.iter_mut().find(|e| e.id == *id) else { continue };
        let released = e.released;
        match released {
            Some(at) if at <= started => {
                if seq <= e.upto {
                    add(AFTER, 1);
                    if SAMPLES[1].fetch_add(1, Relaxed) < SAMPLES_MOST {
                        tracing::warn!(
                            ?waits,
                            ?was,
                            ?is,
                            seq,
                            upto = e.upto,
                            "VICTORY_LANDER=2: a held word changed by a flight's landing after its head went (sample; \
                             the settle would have landed it first)"
                        );
                    }
                }
            }
            // Not let go before this landing (or only during it).
            _ => {
                add(CHANGED, 1);
                if met(waits, is) {
                    add(FREED, 1);
                    if e.released.is_none() {
                        release(e, now);
                    }
                }
            }
        }
    }
    // This flight has landed: released heads whose flights all have leave.
    prune(&mut b, seq, now);
}

/// The `=2` relay line's part, per frame since the last line.
pub(crate) fn line_part(frames: f64) -> String {
    let f = frames.max(1.0);
    let still = {
        let landed = line().landed;
        let now = Instant::now();
        let mut b = book();
        check(&mut b, now, Duration::ZERO);
        prune(&mut b, landed, now);
        b.entries.iter().filter(|e| e.released.is_none()).count()
    };
    let s: Vec<u64> = STATS.iter().map(|a| a.swap(0, Relaxed)).collect();
    let n = |i: usize| s[i] as f64 / f;
    format!(
        "; value waits a flight in the air may write and no bottom-of-pipe write meets (VICTORY_RELAY_VALUE_HOLD {}): \
         {:.2} tests ({:.2} heads; the word in a flight's write set {:.2}, in title-memory programs' reach or with no \
         table {:.2}, only every copy outside the reach {:.2}), landings that changed a held word {:.2} (then it held \
         {:.2}: what the settle frees), heads seen to hold {:.2} after {:.1} ms held (mean; longest {:.1}), held now {}, \
         past the valve {}, book full {} (must be 0); a held word changed after its head went by a flight given before \
         its last test {} (must be 0; since the start {})",
        if switch() { "on: held" } else { "off: settled, counted the same" },
        n(TESTS),
        n(HEADS),
        n(IN_WRITTEN),
        n(IN_REACH),
        n(OUTSIDE_REACH),
        n(CHANGED),
        n(FREED),
        n(RELEASED),
        s[HELD_US] as f64 / 1000.0 / s[RELEASED].max(1) as f64,
        s[HELD_MAX_US] as f64 / 1000.0,
        still,
        s[NEVER],
        s[FULL],
        s[AFTER],
        ALL[AFTER].load(Relaxed),
    )
}

/// Tests: indices into [`counts`].
#[cfg(test)]
pub(crate) mod at {
    pub(crate) const TESTS: usize = super::TESTS;
    pub(crate) const HEADS: usize = super::HEADS;
    pub(crate) const IN_WRITTEN: usize = super::IN_WRITTEN;
    pub(crate) const IN_REACH: usize = super::IN_REACH;
    pub(crate) const OUTSIDE_REACH: usize = super::OUTSIDE_REACH;
    pub(crate) const CHANGED: usize = super::CHANGED;
    pub(crate) const FREED: usize = super::FREED;
    pub(crate) const RELEASED: usize = super::RELEASED;
    pub(crate) const AFTER: usize = super::AFTER;
}
