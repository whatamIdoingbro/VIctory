//! mac (`VICTORY_LANDER=2` with `VICTORY_RELAY_EVICT_AHEAD=1`, off by
//! default; 1 December): the eviction pass (`crate::resource::evict_unused`,
//! once a presented frame, at the start of a preparation) no longer waits
//! for every flight to land before it knows it gives anything up ("eviction
//! or views made again").
//!
//! Why it waited: the pass gives up host textures (their heap slots made
//! null, `crate::descriptor::evict`) chosen by the read marks taken so far,
//! and with `VICTORY_RELEASE_COPIES` host copies of title memory. A flight
//! in the air may read a texture whose marks are not in yet (it would read
//! a null view); what it reads is not freed under it either way (given-up
//! textures are retired, `crate::host::retire`, and released only with
//! nothing later in the air; a copy a page table names is held by its
//! layout). Most passes give up nothing: then only use stamps change.
//!
//! With the switch (`crate::resource::evict_unused_ahead`): the pass takes
//! the marks, stamps and chooses with the flights in the air; nothing
//! chosen and no copy to give up (`release_copies::want` 0) ends the pass
//! there, with no wait (the copies' pass waits for the next frame); else it
//! settles as before and chooses again with the marks the flights left. The
//! pass ahead's choice is compared with that one ([`again`], log only:
//! textures a flight in the air was reading). Views made again (the second
//! settle under this reason, once a run) are unchanged.
//!
//! Must read 0 in both arms: textures given up or copies released while a
//! flight was in the air ([`acted`]).
//!
//! Its own file and log part ([`line_part`]) so the relay's long format
//! strings and counter arrays stay as other changes left them.

use std::sync::OnceLock;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicU8, AtomicU64};

/// Tests: 1 on, 2 off; 0 the switch.
pub(crate) static FORCED: AtomicU8 = AtomicU8::new(0);

/// Whether the rule is on (`VICTORY_RELAY_EVICT_AHEAD=1`, relay on).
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
    *ON.get_or_init(|| std::env::var("VICTORY_RELAY_EVICT_AHEAD").is_ok_and(|v| v.trim() == "1"))
}

/// Since the last line: passes with a flight in the air, of them gone ahead
/// (nothing to give up), settled (and the textures chosen ahead summed);
/// textures chosen ahead and kept after the settle (a flight in the air
/// read them), chosen only after it; given up or released with a flight in
/// the air (must be 0).
static COUNTS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
const PASSES: usize = 0;
const AHEAD: usize = 1;
const SETTLED: usize = 2;
const KEPT: usize = 3;
const LATER: usize = 4;
const EARLY: usize = 5;
/// [`EARLY`] since the start.
static EARLY_ALL: AtomicU64 = AtomicU64::new(0);

/// The pass with the rule on: `choose` (the read marks taken, the textures
/// read stamped; nothing given up) with the flights in the air; nothing
/// chosen and no host copies wanted (`copies`): `None`, no wait. Else
/// `settle`, `choose` again (the marks the flights left are in) and
/// `give_up` that choice: what it returns.
pub(crate) fn pass<T>(
    choose: impl Fn() -> Vec<T>,
    id: impl Fn(&T) -> usize,
    copies: bool,
    settle: impl FnOnce(),
    give_up: impl FnOnce(&[T]) -> u64,
) -> Option<u64> {
    let ahead: Vec<usize> = choose().iter().map(&id).collect();
    if !decided(ahead.len(), copies) {
        return None;
    }
    settle();
    let chosen = choose();
    again(&ahead, &chosen.iter().map(&id).collect::<Vec<_>>());
    Some(give_up(&chosen))
}

/// The pass ahead chose `textures` and wants host copies given up
/// (`copies`): whether it settles and goes on (else it ends, no wait).
/// Counted with a flight in the air.
fn decided(textures: usize, copies: bool) -> bool {
    let settles = textures > 0 || copies;
    if super::in_air() {
        COUNTS[PASSES].fetch_add(1, Relaxed);
        COUNTS[if settles { SETTLED } else { AHEAD }].fetch_add(1, Relaxed);
    }
    settles
}

/// The textures chosen ahead (`ahead`) and after the settle (`after`), as
/// pointers: those only ahead were read by a flight in the air (kept now).
fn again(ahead: &[usize], after: &[usize]) {
    let kept = ahead.iter().filter(|a| !after.contains(a)).count();
    let later = after.iter().filter(|a| !ahead.contains(a)).count();
    COUNTS[KEPT].fetch_add(kept as u64, Relaxed);
    COUNTS[LATER].fetch_add(later as u64, Relaxed);
}

/// The pass gave up `textures` and released `copies` (both arms): counted
/// if a flight was in the air (must be 0).
pub(crate) fn acted(textures: u64, copies: u64) {
    if !super::on() || textures + copies == 0 || !super::in_air() {
        return;
    }
    COUNTS[EARLY].fetch_add(1, Relaxed);
    EARLY_ALL.fetch_add(1, Relaxed);
}

/// Tests: (passes, gone ahead, settled, given up early since the start).
#[cfg(test)]
pub(crate) fn counts() -> (u64, u64, u64, u64) {
    let c = |i: usize| COUNTS[i].load(Relaxed);
    (c(PASSES), c(AHEAD), c(SETTLED), EARLY_ALL.load(Relaxed))
}

/// The `=2` relay line's part (appended after the others), per frame. The
/// must-be-0 count is there in both arms.
pub(crate) fn line_part(frames: f64) -> String {
    let f = frames.max(1.0);
    let c = COUNTS.each_ref().map(|n| n.swap(0, Relaxed));
    let early = format!(
        "eviction passes that gave up textures or copies with a flight in the air {:.2} (must be 0; since the start {})",
        c[EARLY] as f64 / f,
        EARLY_ALL.load(Relaxed)
    );
    if !on() {
        return format!("; eviction: {early}");
    }
    format!(
        "; eviction ahead (VICTORY_RELAY_EVICT_AHEAD): {:.2} passes with a flight in the air, {:.2} went ahead \
         (nothing to give up), {:.2} settled; textures chosen ahead and kept after the settle (read in the air) {:.2}, \
         chosen only after it {:.2}; {early}",
        c[PASSES] as f64 / f,
        c[AHEAD] as f64 / f,
        c[SETTLED] as f64 / f,
        c[KEPT] as f64 / f,
        c[LATER] as f64 / f,
    )
}
