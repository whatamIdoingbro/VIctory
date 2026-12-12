//! mac (`VICTORY_LANDER=2` with `VICTORY_RELAY_TABLES_AHEAD=1`, off by
//! default; 1 December): a list's `Step::Memory` no longer waits for every
//! flight with title-memory programs ("title-memory tables").
//!
//! Why it waited (`relay::memory_tables`): `crate::memory::prepare` may
//! rewrite the heap's page table in place (`Shared::rewrite`: the dwords,
//! view pairs made for new copies, those of copies gone made null and given
//! back), which the shaders of a flight in the air read, and the landing of
//! such a flight (`memory::bind`'s work for after) reads the table's layout
//! as it stands then to put the marked pages back into their copies. Both
//! only matter when the table is rewritten, which happens only when copies
//! came or went since (`crate::shadow::generation`): 0.2 times a frame at
//! the cell against 1.5 waits (run 2026-12-01_09-07-08, `title memory this
//! frame` lines).
//!
//! With the switch: the table is rewritten only while no flight in the air
//! may read it ([`prepare`], `crate::memory::prepare_guarded`, decided under
//! the table's lock, so a copy made meanwhile cannot slip a rewrite past
//! the test); a step with no rewrite due goes ahead. The flights that may
//! read a table: those whose plan holds its reach (`Plan::programs`, made
//! from the layout as it stands at the hand-over, after the preparation's
//! rewrite; one table, one layout, one reach until the next rewrite, which
//! waits for them), and every flight with programs whose table was not
//! found (`Plan::programs` `None`). Such a flight is waited for up to its
//! landing, as before (the landing reads the layout).
//!
//! Must read 0 in both arms: a flight landed after its table was rewritten
//! ([`landed`]: its number not above the last flight given before the
//! rewrite). Counted at the landing of every list with title memory.
//!
//! Its own file and log part ([`line_part`]) so the relay's long format
//! strings and counter arrays stay as other changes left them.

use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicU8, AtomicU64};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use super::super::lander::Why;
use super::{Flight, line};

/// A table's reach (`crate::memory::reach`).
type Reach = Arc<Vec<(usize, usize)>>;

/// Tests: 1 on, 2 off; 0 the switch.
pub(crate) static FORCED: AtomicU8 = AtomicU8::new(0);

/// Whether the rule is on (`VICTORY_RELAY_TABLES_AHEAD=1`, relay on).
pub(crate) fn on() -> bool {
    if !super::on() {
        return false;
    }
    match FORCED.load(Relaxed) {
        1 => return true,
        2 => return false,
        _ => {}
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_RELAY_TABLES_AHEAD").is_ok_and(|v| v.trim() == "1"))
}

/// Since the last line: tables steps with a flight in the air, of them gone
/// ahead with no rewrite due, rewritten with no flight in the air that
/// reads the table, waited (and its µs); gone ahead or rewritten while a
/// flight with programs not looked at was in the air (its refreshes may
/// wait under "refresh" instead); flights landed after their table was
/// rewritten (must be 0).
static COUNTS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
const ASKED: usize = 0;
const NO_REWRITE: usize = 1;
const FREE: usize = 2;
const WAITED: usize = 3;
const WAITED_US: usize = 4;
const UNLOOKED: usize = 5;
const LATE: usize = 6;
/// [`LATE`] since the start.
static LATE_ALL: AtomicU64 = AtomicU64::new(0);

/// By table (view heap key): the last flight given before its last rewrite.
static REWRITTEN: Mutex<Option<HashMap<usize, u64>>> = Mutex::new(None);

/// Whether flight `f` may read the table whose reach is `reach` (`None`: no
/// flight asked for the current layout's reach yet).
fn reads(f: &Flight, reach: Option<&Reach>) -> bool {
    f.plan.memory
        && match &f.plan.programs {
            None => true,
            Some(held) => reach.is_some_and(|r| held.iter().any(|h| Arc::ptr_eq(h, r))),
        }
}

/// Whether a flight in the air may read the table whose reach is `reach`.
fn read_in_air(reach: Option<&Reach>) -> bool {
    super::in_air() && line().flights.iter().any(|f| reads(f, reach))
}

/// `Step::Memory(key)` with the rule on: `crate::memory::prepare`, the
/// table rewritten only once no flight in the air may read it (waited for,
/// up to its landing, as `relay::memory_tables`).
pub(crate) fn prepare(key: usize, mut add: impl FnMut(&Arc<crate::shadow::Shadow>, usize, usize)) {
    let asked = super::in_air();
    let unlooked = asked && line().flights.iter().any(|f| f.plan.memory && !f.looked);
    let mut waited = false;
    let mut rewrote = false;
    loop {
        let refused = crate::memory::prepare_guarded(
            key,
            |reach| {
                let free = !read_in_air(reach);
                rewrote |= free;
                free
            },
            &mut add,
        );
        let Err(reach) = refused else { break };
        let started = Instant::now();
        if super::wait_for(Why::Memory, |f| reads(f, reach.as_ref())) {
            waited = true;
            COUNTS[WAITED_US].fetch_add(started.elapsed().as_micros() as u64, Relaxed);
        }
    }
    if asked {
        COUNTS[ASKED].fetch_add(1, Relaxed);
        let at = if waited {
            WAITED
        } else if rewrote {
            FREE
        } else {
            NO_REWRITE
        };
        COUNTS[at].fetch_add(1, Relaxed);
        COUNTS[UNLOOKED].fetch_add(u64::from(unlooked && !waited), Relaxed);
    }
}

/// Table `key` was rewritten (`crate::memory::prepare`, both arms): the
/// flights given so far ran with the layout before.
pub(crate) fn rewritten(key: usize) {
    if !super::on() {
        return;
    }
    let given = line().given;
    REWRITTEN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, given);
}

/// The landing of a list using table `key` (`crate::memory::bind`'s work
/// for after, on the relay's thread): counted if its flight was given
/// before the table's last rewrite (it reads a layout it did not run with;
/// must be 0).
pub(crate) fn landed(key: usize) {
    if !super::on() {
        return;
    }
    let seq = super::declare_all::landing_now();
    if seq == 0 {
        return;
    }
    let before = REWRITTEN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(&key).copied())
        .unwrap_or(0);
    if seq <= before {
        COUNTS[LATE].fetch_add(1, Relaxed);
        LATE_ALL.fetch_add(1, Relaxed);
    }
}

/// Tests: (asked, no rewrite, rewritten free, waited, landed late since
/// the start).
#[cfg(test)]
pub(crate) fn counts() -> (u64, u64, u64, u64, u64) {
    let c = |i: usize| COUNTS[i].load(Relaxed);
    (c(ASKED), c(NO_REWRITE), c(FREE), c(WAITED), LATE_ALL.load(Relaxed))
}

/// The `=2` relay line's part (appended after the others), per frame. The
/// must-be-0 count is there in both arms.
pub(crate) fn line_part(frames: f64) -> String {
    let f = frames.max(1.0);
    let c = COUNTS.each_ref().map(|n| n.swap(0, Relaxed));
    let late = format!(
        "flights landed after their title-memory table was rewritten {:.2} (must be 0; since the start {})",
        c[LATE] as f64 / f,
        LATE_ALL.load(Relaxed)
    );
    if !on() {
        return format!("; tables: {late}");
    }
    format!(
        "; tables ahead (VICTORY_RELAY_TABLES_AHEAD): {:.1} title-memory steps with a flight in the air, {:.1} went \
         ahead (no rewrite due), {:.1} rewrote with no flight reading the table in the air, {:.1} waited ({:.1} ms); \
         {:.1} went ahead of a flight with programs not looked at (its refreshes may wait under refresh); {late}",
        c[ASKED] as f64 / f,
        c[NO_REWRITE] as f64 / f,
        c[FREE] as f64 / f,
        c[WAITED] as f64 / f,
        c[WAITED_US] as f64 / 1000.0 / f,
        c[UNLOOKED] as f64 / f,
    )
}
