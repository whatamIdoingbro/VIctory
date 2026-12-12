//! §15.37: how a draw's `s0+8` texture table entry becomes a host table
//! slot (`Draw::tables`, `Draw::table_entry`, `HostHeap::mirror`), logged for
//! the frames `VICTORY_TABLE_TRACE_FRAMES` names (diagnostics builds only).
//!
//! One line per `s0+8` shader-resource table entry of a draw recorded in one
//! of those frames: the title descriptor the entry names, the view record it
//! holds (its index and generation), the host slot that record is made in,
//! whether that slot held it already, and what it holds after the entry's own
//! make. Reads only: nothing here makes a descriptor, clears one or writes a
//! heap.

#![cfg_attr(not(windows), allow(dead_code))]

use std::cell::RefCell;
use std::sync::OnceLock;

use victory_shader::ResourceType;

thread_local! {
    /// The stage `Draw::tables` is making entries for, set by the stage loop.
    static STAGE: RefCell<(&'static str, String)> = RefCell::new(("", String::new()));
}

/// The frames whose `s0+8` entries are logged (`VICTORY_TABLE_TRACE_FRAMES`,
/// comma separated; unset: none).
fn frames() -> &'static [u64] {
    static FRAMES: OnceLock<Vec<u64>> = OnceLock::new();
    FRAMES.get_or_init(|| {
        let Some(value) = std::env::var("VICTORY_TABLE_TRACE_FRAMES").ok() else {
            return Vec::new();
        };
        let frames: Vec<u64> = value
            .split(',')
            .filter_map(|frame| frame.trim().parse::<u64>().ok())
            .collect();
        if !frames.is_empty() {
            tracing::info!(
                ?frames,
                "§15.37 table trace: a draw's s0+8 texture table entry is logged in these frames"
            );
        }
        frames
    })
}

/// Whether an entry is the composite's shape (`s0+8`, a shader resource
/// view) in a frame being logged.
pub(crate) fn wanted(slot: u8, dwords: u32, kind: ResourceType) -> bool {
    if slot != 0 || dwords != 8 || kind != ResourceType::Srv {
        return false;
    }
    let frames = frames();
    !frames.is_empty() && frames.contains(&(crate::queue::presented() + 1))
}

/// The stage the tables are made for, set before `Draw::tables`.
pub(crate) fn stage(kind: &'static str, shader: &str) {
    STAGE.with(|stage| *stage.borrow_mut() = (kind, shader.to_string()));
}

/// What a watched entry's slot held before the entry was made: its record
/// (`None`: the source is not a view of ours), the view in a few words, the
/// slot's `(made, kept, ready)` and `describe_slot`.
pub(crate) struct Watched {
    pub(crate) record: Option<u64>,
    pub(crate) view: Option<String>,
    pub(crate) state: (u64, bool, u64),
    pub(crate) desc: Option<String>,
}

/// One watched entry: where it is recorded, the title descriptor and the
/// host slot, the slot before and after the entry's own make.
pub(crate) struct Line {
    pub(crate) list: u64,
    pub(crate) frame: u64,
    pub(crate) pipeline: usize,
    pub(crate) handle: u64,
    pub(crate) heap: u64,
    pub(crate) start: u64,
    pub(crate) count: u32,
    pub(crate) index: u32,
    pub(crate) before: Watched,
    pub(crate) after: (u64, bool, u64),
    pub(crate) after_desc: Option<String>,
}

/// §15.37: the line for one watched entry, with the branch its state and the
/// view record it names say it took (`Draw::table_entry` -> `HostHeap::mirror`).
pub(crate) fn entry(line: Line) {
    let (stage, shader) = STAGE.with(|stage| {
        let stage = stage.borrow();
        (stage.0, stage.1.clone())
    });
    let (made, kept, ready) = line.before.state;
    let (after_made, after_kept, after_ready) = line.after;
    let key = line.before.record.unwrap_or(0);
    let branch = if line.before.record.is_none() {
        "no view at the source: null"
    } else if after_kept && ready != 0 && ready == key {
        "ready: made already"
    } else if after_kept && kept && made == key {
        "made from this record already"
    } else if after_kept {
        "made now: prepare and make"
    } else if kept {
        "held a view, holds nothing now: nulled"
    } else {
        "still null: nothing made"
    };
    let text = format!(
        "§15.37 entry: frame {} list {} pipeline {:#x} {} {} s0+8 Srv \
         handle {:#x} heap {:#x} {:#x}+{} -> slot {} record {:?} view {} | \
         before ready {} made {} kept {} desc {} | after ready {} made {} kept {} desc {} | branch {}",
        line.frame,
        line.list,
        line.pipeline,
        stage,
        shader,
        line.handle,
        line.heap,
        line.start,
        line.count,
        line.index,
        line.before.record,
        line.before.view.as_deref().unwrap_or("none"),
        ready,
        made,
        kept,
        line.before.desc.as_deref().unwrap_or("none"),
        after_ready,
        after_made,
        after_kept,
        line.after_desc.as_deref().unwrap_or("none"),
        branch,
    );
    tracing::info!("{text}");
}
