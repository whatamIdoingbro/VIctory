//! mac (`VICTORY_LANDER=2`; 1 December, helper prep126): the relay's
//! timeline by flight, log only. Nothing here changes what waits or lands.
//!
//! Why: counting waits by reason showed the waiting moving from reason to
//! reason while the frame stayed as long (about 110 ms of waiting in a
//! 250 ms frame, about as long as the GPU's whole work). Whether the CPU
//! waits for a few heavy flights while only the light ones overlap needs
//! the picture by flight.
//!
//! What is recorded (always with the relay; a mutex of its own, a leaf: it
//! takes no other lock): per flight its fence value, the time it was given
//! ([`super::fly`]), the first time its fence value was seen reached and the
//! last time it was seen not reached ([`fence`], from the fence queries the
//! relay makes anyway: the relay thread's `Host::relay_wait_gpu`, the
//! looks' `Host::relay_looks`; plus one query at a hand-over, a landing
//! and a present while a flight is not seen run), its look and its landing;
//! per wait counted on the `lander:` line its reason, start, end, thread and
//! the last flight it waited for ([`waited`]). A frame is from one present
//! to the next (`queue.rs` `present`, after its settle: [`presented`]).
//!
//! "GPU run finished" is the first fence query that saw the flight's value,
//! or its look (which runs only once the GPU has run it), whichever came
//! first: an upper bound. The last query that saw it not reached is the
//! lower bound; their mean distance is printed (`finish seen within`). A
//! flight's GPU run is from the later of its hand-over and the previous
//! flight's finish to its own finish (one host queue runs them in order).
//! Work on the GPU that is not a flight (the present's copy) is not in it.
//!
//! Printed:
//! - always, on the `=2` relay line ([`line_part`]): per frame the GPU busy
//!   ms, the true overlap (a flight on the GPU and no thread waiting), the
//!   GPU idle ms, the ms a thread waited, both at once, and how exact the
//!   finish times were; and per frame of the line the value-wait settles
//!   ("a value wait no flight's write meets") and those after which the
//!   queue's head still did not hold ([`value_settled`]: the settle waited
//!   for flights that did not write what the title waits for);
//! - with `VICTORY_RELAY_TIMELINE=1` (off by default), one frame every
//!   `VICTORY_RELAY_TIMELINE_EVERY` seconds (5): a `relay timeline frame`
//!   line and one `relay timeline flight` line per flight
//!   (`notes/tools/timeline.py` reads them). The frame's numbers are known
//!   once its flights have landed and one more frame has passed, so the
//!   block comes about two frames late.
//!
//! Its own file and log part so the relay's long format strings stay as
//! other changes left them.

use std::collections::VecDeque;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use super::super::lander::Why;

/// Tests: 1 on, 2 off; 0 the switch.
pub(crate) static FORCED: AtomicU8 = AtomicU8::new(0);

/// Whether the per-flight block is on (`VICTORY_RELAY_TIMELINE=1`, relay
/// on). The counts on the relay line do not need it.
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
    *ON.get_or_init(|| std::env::var("VICTORY_RELAY_TIMELINE").is_ok_and(|v| v.trim() == "1"))
}

/// One frame sampled every this many ns (`VICTORY_RELAY_TIMELINE_EVERY`,
/// seconds, 5).
fn every() -> u64 {
    static EVERY: OnceLock<u64> = OnceLock::new();
    *EVERY.get_or_init(|| {
        let s = std::env::var("VICTORY_RELAY_TIMELINE_EVERY")
            .ok()
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|s| *s > 0.0)
            .unwrap_or(5.0);
        (s * 1e9) as u64
    })
}

/// Times are ns since the first use, never 0 (0: not known).
fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

fn ns(at: Instant) -> u64 {
    (at.saturating_duration_since(epoch()).as_nanos() as u64).max(1)
}

fn now() -> u64 {
    ns(Instant::now())
}

thread_local! {
    static THREAD: std::cell::Cell<u16> = const { std::cell::Cell::new(0) };
}
static THREADS: AtomicU64 = AtomicU64::new(0);

/// This thread's number (1, 2, ... in the order they first did something
/// the timeline notes); with the block on, the first time logged with the
/// thread's name.
fn thread() -> u16 {
    THREAD.with(|t| {
        if t.get() == 0 {
            let n = (THREADS.fetch_add(1, Relaxed) + 1).min(u64::from(u16::MAX)) as u16;
            t.set(n);
            if on() {
                let me = std::thread::current();
                tracing::info!(
                    thread = n,
                    name = me.name().unwrap_or("-"),
                    "relay timeline: a thread's number (VICTORY_RELAY_TIMELINE)"
                );
            }
        }
        t.get()
    })
}

#[derive(Clone, Default)]
struct Flight {
    seq: u64,
    /// Its value on the host fence (`u64::MAX`: a flight made by hand in
    /// tests, never run).
    value: u64,
    /// Host lists.
    lists: u32,
    /// What it is, in a sampled frame ([`signature`]); else empty.
    sig: String,
    given: u64,
    /// The thread that gave it.
    giver: u16,
    /// The last time its value was seen not reached (0: never).
    unran: u64,
    /// The first time its value was seen reached, or its look (0: not yet).
    ran: u64,
    looked: u64,
    /// mac (prep129): its landing handed to the relay's thread (the look's
    /// end), and the landing's start there.
    handed: u64,
    landing: u64,
    landed: u64,
}

#[derive(Clone, Copy)]
struct Wait {
    why: u8,
    /// The last flight it waited for.
    seq: u64,
    start: u64,
    end: u64,
    thread: u16,
    /// The thread held the submission lock.
    lock: bool,
}

struct Mark {
    /// The frame counted at the present that starts it.
    frame: u64,
    start: u64,
    sampled: bool,
}

/// Since the last line, over the frames measured: their ns, GPU busy, true
/// overlap, both (busy and a thread waiting), GPU idle, a thread waiting;
/// the finish brackets' ns and count; frames given up (a flight that did
/// not land in [`MARKS_MOST`] frames).
#[derive(Default, Clone, Copy)]
struct Sums {
    frames: u64,
    frame: u64,
    busy: u64,
    overlap: u64,
    both: u64,
    idle: u64,
    waiting: u64,
    bracket: u64,
    brackets: u64,
    skipped: u64,
}

const SUMS: Sums = Sums {
    frames: 0,
    frame: 0,
    busy: 0,
    overlap: 0,
    both: 0,
    idle: 0,
    waiting: 0,
    bracket: 0,
    brackets: 0,
    skipped: 0,
};

/// Frames not yet measured are kept up to this many.
const MARKS_MOST: usize = 64;
/// Records are kept at most this many (then the oldest go).
const MOST: usize = 4096;
/// What lies this long before the oldest frame not measured is let go.
const KEEP: u64 = 2_000_000_000;

struct Book {
    flights: VecDeque<Flight>,
    /// The run's end of the last flight let go (the next one's run starts
    /// no earlier).
    prev_ran: u64,
    waits: VecDeque<Wait>,
    marks: VecDeque<Mark>,
    last_sample: u64,
    /// Flights (not made by hand) whose finish is not seen yet.
    unran: usize,
    sums: Sums,
}

impl Book {
    const fn new() -> Self {
        Book {
            flights: VecDeque::new(),
            prev_ran: 0,
            waits: VecDeque::new(),
            marks: VecDeque::new(),
            last_sample: 0,
            unran: 0,
            sums: SUMS,
        }
    }

    fn given(&mut self, f: Flight) {
        if f.value != u64::MAX {
            self.unran += 1;
        }
        self.flights.push_back(f);
        self.trim();
    }

    /// The host fence has reached `done` (seen at `t`).
    fn fence(&mut self, done: u64, t: u64) {
        for f in self.flights.iter_mut().rev() {
            if f.value == u64::MAX {
                continue;
            }
            if f.ran != 0 {
                break;
            }
            if f.value <= done {
                f.ran = t;
                self.unran = self.unran.saturating_sub(1);
            } else {
                f.unran = t;
            }
        }
    }

    fn at(&mut self, seq: u64) -> Option<&mut Flight> {
        self.flights.iter_mut().rev().find(|f| f.seq == seq)
    }

    /// Flight `seq`'s look started at `t` (the GPU had run it).
    fn looked(&mut self, seq: u64, t: u64) {
        let mut ran = false;
        if let Some(f) = self.at(seq) {
            if f.ran == 0 {
                f.ran = t;
                ran = f.value != u64::MAX;
            }
            f.looked = t;
        }
        if ran {
            self.unran = self.unran.saturating_sub(1);
        }
    }

    /// Flight `seq`'s landing handed to the relay's thread at `t`.
    fn handed(&mut self, seq: u64, t: u64) {
        if let Some(f) = self.at(seq) {
            f.handed = t;
        }
    }

    /// Flight `seq`'s landing started at `t`.
    fn landing(&mut self, seq: u64, t: u64) {
        if let Some(f) = self.at(seq) {
            f.landing = t;
        }
    }

    fn landed(&mut self, seq: u64, t: u64) {
        if let Some(f) = self.at(seq) {
            f.landed = t;
        }
        if self.marks.is_empty() && self.flights.len() > 256 {
            // No frames yet (loading, tests): only the latest are kept.
            while self.flights.len() > 128 && self.flights.front().is_some_and(|f| f.landed != 0) {
                self.drop_front();
            }
        }
    }

    fn waited(&mut self, w: Wait) {
        self.waits.push_back(w);
        self.trim();
    }

    /// A present at `t` (frame `frame` counted): a frame starts, sampled if
    /// `sample`. The frames now complete are measured; the lines of the
    /// sampled ones returned.
    fn presented(&mut self, frame: u64, t: u64, sample: bool) -> Vec<String> {
        self.marks.push_back(Mark { frame, start: t, sampled: sample });
        let mut out = Vec::new();
        // A frame is measured once the next has ended too (a wait that began
        // in it has been noted) and every flight given in it or before has
        // landed.
        while self.marks.len() >= 3 {
            let (s, e) = (self.marks[0].start, self.marks[1].start);
            let ready = self.flights.iter().all(|f| f.given >= e || f.landed != 0 || f.value == u64::MAX);
            if !ready {
                if self.marks.len() < MARKS_MOST {
                    break;
                }
                self.sums.skipped += 1;
                self.marks.pop_front();
                continue;
            }
            let m = measure(&self.flights, self.prev_ran, &self.waits, s, e, self.marks[0].frame + 1);
            let sums = &mut self.sums;
            sums.frames += 1;
            sums.frame += e - s;
            sums.busy += m.busy;
            sums.overlap += m.overlap;
            sums.both += m.both;
            sums.idle += m.idle;
            sums.waiting += m.waiting;
            sums.bracket += m.bracket;
            sums.brackets += m.brackets;
            if self.marks[0].sampled {
                out.extend(m.block());
            }
            self.marks.pop_front();
            self.prune();
        }
        out
    }

    /// Lets go of what lies well before the oldest frame not measured.
    fn prune(&mut self) {
        let Some(keep) = self.marks.front().map(|m| m.start.saturating_sub(KEEP)) else { return };
        while self.flights.front().is_some_and(|f| f.landed != 0 && f.landed < keep) {
            self.drop_front();
        }
        while self.waits.front().is_some_and(|w| w.end < keep) {
            self.waits.pop_front();
        }
    }

    fn trim(&mut self) {
        while self.flights.len() > MOST {
            self.drop_front();
        }
        while self.waits.len() > MOST {
            self.waits.pop_front();
        }
    }

    fn drop_front(&mut self) {
        if let Some(f) = self.flights.pop_front() {
            let from = f.given.max(self.prev_ran);
            self.prev_ran = ran_of(&f).max(from);
            if f.ran == 0 && f.value != u64::MAX {
                self.unran = self.unran.saturating_sub(1);
            }
        }
    }
}

static BOOK: Mutex<Book> = Mutex::new(Book::new());
/// [`Book::unran`], read without the lock.
static UNRAN: AtomicU64 = AtomicU64::new(0);
/// The frame being given is sampled (signatures are taken).
static SAMPLING: AtomicBool = AtomicBool::new(false);

fn book() -> MutexGuard<'static, Book> {
    BOOK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs `f` on the book, then publishes how many flights are not seen run.
fn with_book<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    let mut b = book();
    let r = f(&mut b);
    UNRAN.store(b.unran as u64, Relaxed);
    r
}

/// A flight's finish as known: seen, else its look, else its landing, else
/// its hand-over (a flight made by hand).
fn ran_of(f: &Flight) -> u64 {
    [f.ran, f.looked, f.landed, f.given].into_iter().find(|&t| t != 0).unwrap_or(0)
}

/// Asks the host fence, if a flight's finish is not seen yet.
fn poll() {
    if UNRAN.load(Relaxed) == 0 {
        return;
    }
    let Some(host) = crate::host::host() else { return };
    // SAFETY: a plain query of the host's fence.
    let done = unsafe { host.fence.GetCompletedValue() };
    fence(done);
}

/// What [`super::fly`] notes of a plan before it moves it: host lists, and in
/// a sampled frame its signature.
pub(crate) struct Noted {
    lists: u32,
    sig: String,
}

/// Before flight `value` joins the line (under the submission lock).
pub(crate) fn noted(value: u64, plan: &super::Plan) -> Noted {
    let sig = if super::on() && value != u64::MAX && SAMPLING.load(Relaxed) { signature(plan) } else { String::new() };
    Noted { lists: plan.host_lists as u32, sig }
}

/// A short signature: the host lists' pipelines (distinct per list,
/// summed), their dispatches, buffer copies, clears and immediate writes
/// (`HostList::writes`), `M` title-memory programs, `K` it may mark, `U` an
/// upload list; after `:` the smallest pipeline name (sorted, not the first
/// bound; the same set gives the same name), spaces made `_`.
fn signature(plan: &super::Plan) -> String {
    let (mut pipelines, mut writes) = (0usize, 0u64);
    let mut first: Option<String> = None;
    for &list in &plan.lists {
        // SAFETY: `plan.lists` are the `Arc<HostList>` pointers of the title
        // lists being given (`Host::relay_plan`); `Host::leave`, which calls
        // `fly`, holds them (`title`) for the whole call.
        let list = unsafe { &*(list as *const crate::host::HostList) };
        writes += list.writes();
        let names = list.pipelines.lock().unwrap_or_else(|e| e.into_inner());
        pipelines += names.len();
        if let Some(name) = names.first()
            && first.as_ref().is_none_or(|f| name < f)
        {
            first = Some(name.clone());
        }
    }
    let name: String = first
        .map(|n| {
            let kept = n.chars().filter(|c| !matches!(c, '[' | ']' | ','));
            kept.map(|c| if c == ' ' { '_' } else { c }).take(48).collect()
        })
        .unwrap_or_else(|| "-".into());
    format!(
        "p{pipelines}/w{writes}{}{}{}:{name}",
        if plan.memory { "/M" } else { "" },
        if plan.marks { "/K" } else { "" },
        if plan.uploads { "/U" } else { "" },
    )
}

/// Flight `seq` (fence value `value`) given ([`super::fly`], after it joined).
pub(crate) fn given(seq: u64, value: u64, noted: Noted) {
    if !super::on() {
        return;
    }
    poll();
    let (t, giver) = (now(), thread());
    with_book(|b| {
        b.given(Flight { seq, value, lists: noted.lists, sig: noted.sig, given: t, giver, ..Default::default() })
    });
}

/// The host fence was seen at `done` (`Host::relay_wait_gpu`,
/// `Host::relay_looks`, [`poll`]).
pub(crate) fn fence(done: u64) {
    if UNRAN.load(Relaxed) == 0 || !super::on() {
        return;
    }
    let t = now();
    with_book(|b| b.fence(done, t));
}

/// Flight `seq`'s look, started at `started` ([`super::looked`]).
pub(crate) fn looked(seq: u64, started: Instant) {
    if !super::on() {
        return;
    }
    let (t, handed) = (ns(started), now());
    with_book(|b| {
        b.looked(seq, t);
        b.handed(seq, handed);
    });
}

/// Flight `seq`'s landing starts ([`super::land`], on the relay's thread).
pub(crate) fn landing(seq: u64) {
    if !super::on() {
        return;
    }
    let t = now();
    with_book(|b| b.landing(seq, t));
}

/// Flight `seq` has landed ([`super::land`], on the relay's thread).
pub(crate) fn landed(seq: u64) {
    if !super::on() {
        return;
    }
    let t = now();
    with_book(|b| b.landed(seq, t));
    poll();
}

/// A wait for `why` that began at `started` and ended now, for flights up
/// to `seq` (counted on the `lander:` line as well).
pub(crate) fn waited(why: Why, seq: u64, started: Instant) {
    if !super::on() {
        return;
    }
    let (end, thread, lock) = (now(), thread(), crate::host::holds_submissions());
    let w = Wait { why: why as u8, seq, start: ns(started), end, thread, lock };
    with_book(|b| b.waited(w));
}

/// A present (`queue.rs`, frame `frame` counted): a frame ends and one
/// starts. Logs the block of a sampled frame now measured.
pub(crate) fn presented(frame: u64) {
    if !super::on() {
        return;
    }
    poll();
    let t = now();
    let block = on();
    let lines = with_book(|b| {
        let sample = block && (b.last_sample == 0 || t.saturating_sub(b.last_sample) >= every());
        if sample {
            b.last_sample = t;
        }
        SAMPLING.store(sample, Relaxed);
        b.presented(frame, t, sample)
    });
    for line in lines {
        tracing::info!("{line}");
    }
}

/// Reason names for the block, by [`Why`] (the `lander:` line's in
/// `notes/tools/timeline.py`).
const TAGS: [&str; 19] = [
    "refresh", "copy", "texture", "give", "sync", "signal", "present", "declare", "other", "copyread", "readonly",
    "list", "marks", "cap", "uploads", "memory", "evict", "value", "split",
];

fn tag(why: u8) -> String {
    TAGS.get(usize::from(why)).map_or_else(|| format!("why{why}"), |t| (*t).to_string())
}

/// Sorted, joined intervals.
fn merge(mut v: Vec<(u64, u64)>) -> Vec<(u64, u64)> {
    v.retain(|&(a, b)| b > a);
    v.sort_unstable();
    let mut out: Vec<(u64, u64)> = Vec::with_capacity(v.len());
    for (a, b) in v {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// Joined intervals cut to `[s, e)`.
fn clip(v: &[(u64, u64)], s: u64, e: u64) -> Vec<(u64, u64)> {
    v.iter().map(|&(a, b)| (a.max(s), b.min(e))).filter(|&(a, b)| b > a).collect()
}

fn total(v: &[(u64, u64)]) -> u64 {
    v.iter().map(|&(a, b)| b - a).sum()
}

/// How much of joined `a` joined `b` does not cover.
fn minus(a: &[(u64, u64)], b: &[(u64, u64)]) -> u64 {
    let mut left = 0;
    for &(from, to) in a {
        let mut at = from;
        for &(c, d) in b {
            if d <= at {
                continue;
            }
            if c >= to {
                break;
            }
            if c > at {
                left += c - at;
            }
            at = at.max(d);
            if at >= to {
                break;
            }
        }
        if at < to {
            left += to - at;
        }
    }
    left
}

struct Row {
    /// Its place among the frame's flights (1, 2, ...); 0 for one given
    /// before the frame that ran into it.
    place: u32,
    f: Flight,
    /// Its GPU run.
    from: u64,
    to: u64,
    /// Of its run, the ns no thread waited.
    free: u64,
    waits: Vec<Wait>,
}

struct Measured {
    frame: u64,
    s: u64,
    e: u64,
    rows: Vec<Row>,
    busy: u64,
    overlap: u64,
    both: u64,
    idle: u64,
    waiting: u64,
    /// Waiting with the GPU idle.
    idle_waiting: u64,
    /// The frame's flights' GPU runs summed.
    gpu: u64,
    bracket: u64,
    brackets: u64,
    /// The threads that gave the frame's flights.
    submit: Vec<u16>,
}

/// Frame `frame`, `[s, e)`, from the flights (in send order, the run before
/// the first ending at `prev_ran`) and the waits noted.
fn measure(flights: &VecDeque<Flight>, prev_ran: u64, waits: &VecDeque<Wait>, s: u64, e: u64, frame: u64) -> Measured {
    let all_waits = merge(waits.iter().map(|w| (w.start, w.end)).collect());
    let window_waits = clip(&all_waits, s, e);
    let (mut runs, mut rows) = (Vec::new(), Vec::new());
    let (mut prev, mut place) = (prev_ran, 0u32);
    for f in flights {
        if f.given >= e {
            break;
        }
        let from = f.given.max(prev);
        let to = ran_of(f).max(from);
        prev = to;
        runs.push((from, to));
        let inside = f.given >= s;
        if !inside && to <= s {
            continue;
        }
        if inside {
            place += 1;
        }
        rows.push(Row {
            place: if inside { place } else { 0 },
            f: f.clone(),
            from,
            to,
            free: minus(&[(from, to)], &all_waits),
            waits: waits.iter().filter(|w| w.seq == f.seq).copied().collect(),
        });
    }
    let busy = clip(&merge(runs), s, e);
    let (b, w) = (total(&busy), total(&window_waits));
    let overlap = minus(&busy, &window_waits);
    let inside = rows.iter().filter(|r| r.place > 0);
    let gpu: u64 = inside.clone().map(|r| r.to - r.from).sum();
    // A finish is known to within: seen run, less the last time seen not run
    // (or the hand-over).
    let brackets: Vec<u64> =
        inside.clone().filter(|r| r.f.ran != 0).map(|r| r.f.ran - r.f.ran.min(r.f.unran.max(r.f.given))).collect();
    let mut submit: Vec<u16> = inside.map(|r| r.f.giver).collect();
    submit.sort_unstable();
    submit.dedup();
    Measured {
        frame,
        s,
        e,
        busy: b,
        overlap,
        both: b - overlap,
        idle: (e - s) - b,
        waiting: w,
        idle_waiting: w - (b - overlap),
        gpu,
        bracket: brackets.iter().sum(),
        brackets: brackets.len() as u64,
        submit,
        rows,
    }
}

fn ms(ns: u64) -> String {
    format!("{:.2}", ns as f64 / 1e6)
}

impl Measured {
    /// A time from the frame's start, ms ("-": not known).
    fn at(&self, t: u64) -> String {
        if t == 0 { "-".into() } else { format!("{:.2}", (t as f64 - self.s as f64) / 1e6) }
    }

    /// The frame line, then one line per flight.
    fn block(&self) -> Vec<String> {
        let mut top: Vec<&Row> = self.rows.iter().filter(|r| r.place > 0).collect();
        top.sort_by_key(|r| std::cmp::Reverse(r.to - r.from));
        let top: Vec<String> = top
            .iter()
            .take(3)
            .map(|r| match r.waits.iter().min_by_key(|w| w.start) {
                Some(w) => format!(
                    "{}/{}/{}/{:.2}",
                    r.place,
                    ms(r.to - r.from),
                    tag(w.why),
                    (w.start as f64 - r.f.given as f64) / 1e6
                ),
                None => format!("{}/{}/-/-", r.place, ms(r.to - r.from)),
            })
            .collect();
        let n = self.rows.iter().filter(|r| r.place > 0).count();
        let submit: Vec<String> = self.submit.iter().map(|t| format!("t{t}")).collect();
        let mut out = vec![format!(
            "relay timeline frame (VICTORY_RELAY_TIMELINE): frame={} ms={} flights={} carried={} gpu_sum={} busy={} \
             overlap={} both={} waiting={} idle={} idle_waiting={} submit={} finish_within={} top={}",
            self.frame,
            ms(self.e - self.s),
            n,
            self.rows.len() - n,
            ms(self.gpu),
            ms(self.busy),
            ms(self.overlap),
            ms(self.both),
            ms(self.waiting),
            ms(self.idle),
            ms(self.idle_waiting),
            if submit.is_empty() { "-".into() } else { submit.join(",") },
            ms(self.bracket / self.brackets.max(1)),
            if top.is_empty() { "-".into() } else { top.join(",") },
        )];
        for r in &self.rows {
            let waits: Vec<String> = r
                .waits
                .iter()
                .map(|w| {
                    format!(
                        "{}@{}+{}/t{}{}{}",
                        tag(w.why),
                        self.at(w.start),
                        ms(w.end - w.start.min(w.end)),
                        w.thread,
                        if self.submit.contains(&w.thread) { "S" } else { "O" },
                        if w.lock { "L" } else { "" },
                    )
                })
                .collect();
            out.push(format!(
                "relay timeline flight: frame={} i={} seq={} value={} lists={} sig={} given={} unran={} ran={} \
                 looked={} handed={} landing={} landed={} gpu={} free={} waits={}",
                self.frame,
                r.place,
                r.f.seq,
                r.f.value,
                r.f.lists,
                if r.f.sig.is_empty() { "-" } else { r.f.sig.as_str() },
                self.at(r.f.given),
                self.at(r.f.unran),
                self.at(r.f.ran),
                self.at(r.f.looked),
                self.at(r.f.handed),
                self.at(r.f.landing),
                self.at(r.f.landed),
                ms(r.to - r.from),
                ms(r.free),
                if waits.is_empty() { "-".into() } else { waits.join(",") },
            ));
        }
        out
    }
}

/// Since the last line: value-wait settles ("a value wait no flight's write
/// meets"), and of them those after which a wait of the queue's head still
/// did not hold (the settle did not free it: what it waits for was not in the
/// air); over the run (tests).
static VALUE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static VALUE_ALL: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// After a value-wait settle (`unwaited::settle_waits`): every flight in the
/// air has landed and told the title; whether `waits` hold now (read from
/// title memory). Counted only.
pub(crate) fn value_settled(waits: &[crate::hold::ValueWait]) {
    let read = |at: u64, bytes: u8| {
        let mut word = [0u8; 8];
        crate::host::read_into(at as *const u8, &mut word[..usize::from(bytes.min(8))]).then(|| u64::from_le_bytes(word))
    };
    let unmet = waits.iter().any(|w| w.holds(&read) == Some(false));
    for counts in [&VALUE, &VALUE_ALL] {
        counts[0].fetch_add(1, Relaxed);
        counts[1].fetch_add(u64::from(unmet), Relaxed);
    }
}

/// Tests: [`VALUE_ALL`].
#[cfg(test)]
pub(crate) fn value_counts() -> (u64, u64) {
    (VALUE_ALL[0].load(Relaxed), VALUE_ALL[1].load(Relaxed))
}

/// The `timeline` part of the `=2` relay line: per frame measured since the
/// last line; the value-wait settles per frame of the line (`frames`).
pub(crate) fn line_part(frames: f64) -> String {
    let (settles, unmet) = (VALUE[0].swap(0, Relaxed), VALUE[1].swap(0, Relaxed));
    part(with_book(|b| std::mem::replace(&mut b.sums, SUMS)))
        + &format!(
            "; value-wait settles {:.1}, after which the wait still did not hold {:.1} (the settle did not free the \
             queue's head)",
            settles as f64 / frames.max(1.0),
            unmet as f64 / frames.max(1.0),
        )
}

fn part(s: Sums) -> String {
    let n = s.frames.max(1) as f64;
    let per = |ns: u64| ns as f64 / 1e6 / n;
    format!(
        "; timeline (from the host fence, per frame over {} frames measured): GPU busy {:.1} ms, true overlap (a \
         flight on the GPU and no thread waiting) {:.1} ms, GPU busy with a thread waiting {:.1} ms, GPU idle {:.1} \
         ms, a thread waiting {:.1} ms, frame {:.1} ms; a flight's finish seen within {:.2} ms (mean), frames not \
         measured {}",
        s.frames,
        per(s.busy),
        per(s.overlap),
        per(s.both),
        per(s.idle),
        per(s.waiting),
        per(s.frame),
        s.bracket as f64 / 1e6 / s.brackets.max(1) as f64,
        s.skipped,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    /// `x` ms after the frame's start (times are never 0).
    fn at(x: u64) -> u64 {
        (1000 + x) * MS
    }

    fn flight(seq: u64, value: u64, given: u64) -> Flight {
        Flight { seq, value, lists: 1, given: at(given), giver: 1, ..Default::default() }
    }

    /// Two flights and one wait: frame 11 is 100 ms from the present at 0.
    /// Flight 1 is given at 0 and seen run at 40 (not at 30); flight 2 is
    /// given at 10, so its GPU run is 40 to 70 (seen at 70, not at 40). A
    /// thread waits for flight 2 from 50 to 80 (value); it lands at 80.
    #[test]
    fn relay_timeline_two_flights_and_a_wait() {
        let mut b = Book::new();
        assert!(b.presented(10, at(0), true).is_empty());
        b.given(flight(1, 1, 0));
        b.given(flight(2, 2, 10));
        b.fence(0, at(30));
        b.fence(1, at(40));
        b.looked(1, at(41));
        b.landed(1, at(45));
        b.fence(2, at(70));
        b.looked(2, at(72));
        b.handed(2, at(74));
        b.landing(2, at(76));
        b.landed(2, at(80));
        b.waited(Wait { why: Why::Value as u8, seq: 2, start: at(50), end: at(80), thread: 1, lock: false });
        assert_eq!(b.unran, 0, "both seen run");
        assert!(b.presented(11, at(100), false).is_empty(), "measured only once the next frame has ended");
        let m = measure(&b.flights, b.prev_ran, &b.waits, at(0), at(100), 11);
        assert_eq!((m.busy, m.waiting, m.overlap, m.both, m.idle), (70 * MS, 30 * MS, 50 * MS, 20 * MS, 30 * MS));
        assert_eq!(m.gpu, 70 * MS, "40 + 30");
        assert_eq!(m.idle_waiting, 10 * MS, "70 to 80: the landing");
        assert_eq!(
            m.rows.iter().map(|r| (r.place, r.to - r.from, r.free)).collect::<Vec<_>>(),
            vec![(1, 40 * MS, 40 * MS), (2, 30 * MS, 10 * MS)]
        );
        assert_eq!(m.bracket, 10 * MS + 30 * MS, "40 - 30, then 70 - 40");
        let lines = b.presented(12, at(200), false);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(
            lines[0].starts_with("relay timeline frame (VICTORY_RELAY_TIMELINE): frame=11 ms=100.00 flights=2 carried=0"),
            "{}",
            lines[0]
        );
        for field in [
            "gpu_sum=70.00",
            "busy=70.00",
            "overlap=50.00",
            "both=20.00",
            "waiting=30.00",
            "idle=30.00",
            "idle_waiting=10.00",
            "submit=t1",
            "finish_within=20.00",
            "top=1/40.00/-/-,2/30.00/value/40.00",
        ] {
            assert!(lines[0].contains(field), "{field}: {}", lines[0]);
        }
        assert!(
            lines[2].contains(
                "i=2 seq=2 value=2 lists=1 sig=- given=10.00 unran=40.00 ran=70.00 looked=72.00 handed=74.00 \
                 landing=76.00 landed=80.00 gpu=30.00 free=10.00 waits=value@50.00+30.00/t1S"
            ),
            "{}",
            lines[2]
        );
        assert!(lines[1].contains("i=1 seq=1 ") && lines[1].ends_with("gpu=40.00 free=40.00 waits=-"), "{}", lines[1]);
        assert_eq!((b.sums.frames, b.sums.busy), (1, 70 * MS));
        // The next frame (100 to 200) gave no flight and the GPU ran
        // nothing: measured at the next present.
        assert!(b.presented(13, at(300), false).is_empty(), "not sampled");
        assert_eq!((b.sums.frames, b.sums.idle), (2, 130 * MS));
        let part = part(b.sums);
        assert!(
            part.contains(
                "over 2 frames measured): GPU busy 35.0 ms, true overlap (a flight on the GPU and no thread waiting) \
                 25.0 ms, GPU busy with a thread waiting 10.0 ms, GPU idle 65.0 ms, a thread waiting 15.0 ms, frame \
                 100.0 ms; a flight's finish seen within 20.00 ms"
            ),
            "{part}"
        );
    }

    /// A value-wait settle is counted, and apart when a wait of the head
    /// still does not hold after it.
    #[test]
    fn relay_timeline_value_settles_counted_by_whether_the_wait_holds() {
        let word = Box::new(5u64);
        let at = &*word as *const u64 as u64;
        let w = |reference| crate::hold::ValueWait { address: at, bytes: 8, comparison: 7, reference, mask: u64::MAX };
        let before = value_counts();
        value_settled(&[w(5)]);
        value_settled(&[w(5), w(6)]);
        let after = value_counts();
        assert_eq!((after.0 - before.0, after.1 - before.1), (2, 1), "5 >= 5 holds, 5 >= 6 does not");
    }

    #[test]
    fn relay_timeline_intervals() {
        let a = merge(vec![(0, 10), (5, 20), (30, 40), (40, 45), (50, 50)]);
        assert_eq!(a, vec![(0, 20), (30, 45)]);
        assert_eq!(minus(&a, &[(5, 8), (15, 35)]), 5 + 7 + 10);
        assert_eq!(minus(&a, &[]), 35);
        assert_eq!(clip(&a, 10, 35), vec![(10, 20), (30, 35)]);
    }
}
