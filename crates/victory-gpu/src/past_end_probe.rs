//! mac: what the host (D3DMetal under Wine) does with a store through an
//! unordered buffer view past the view's end (`NumElements`), when the view
//! lies inside a larger buffer: is the store dropped, or does it land in
//! the buffer's bytes after the view? `notes/relay.md`, "Stores past a
//! view's end on the host" (helper prep124): the boat's 89 pages outside
//! the relay's plan are marks past a declared view's end, and the marks are
//! set for every store whether the host drops it or not.
//!
//! One buffer of 1 MiB per case, filled with a known word per dword; a
//! view of 4 KiB from byte 64 KiB; eight lanes store at elements 0, n - 1
//! (inside), n, n + 1, 2n, 8n, 32n and 200n - 1 (past the end, all inside
//! the buffer); then the whole buffer is read back and every dword
//! compared. Cases: a raw view (`RWByteAddressBuffer`), a typed view
//! (`RWBuffer<uint>`, R32_UINT), a structured view (stride 8), all three
//! through a descriptor table, atomics through the raw and the typed view,
//! and a root view at the same first byte (D3D12 root views have no size:
//! the control that the probe sees a store past the end when it lands).
//!
//! The shader is HLSL compiled by Wine's compiler (`cs_5_1`, DXBC), not a
//! translated title program (DXIL with heap handles); the host converts
//! both to Metal and reads a view's size from its descriptor either way
//! [guess: not measured for DXIL here].
//!
//! Each case prints a line `    past_end_probe:<case>:<verdict>` straight
//! to stdout (so `notes/tools/relay-checks.sh` shows it), the details to
//! stderr and to `$CARGO_TARGET_DIR/past-end-probe.txt`. The test asserts
//! the outcome measured on 1 December 2026 (see [`MEASURED`]), so a host
//! that changes it fails here.
//!
//! Measured [run]: raw, typed and typed-atomic stores past the view's end
//! are dropped, at every distance tried (just past the end to 200 times the
//! view), and no other byte of the buffer changes; inside the view they
//! land; through the root view at the same first byte all land. The host
//! bounds a table view by its own `NumElements`, not by its buffer.

use std::fmt::Write as _;
use std::io::Write as _;
use std::time::Instant;

use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_R32_TYPELESS, DXGI_FORMAT_R32_UINT, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{Interface, s};

use crate::compute::{Param, uav};

/// Each case's buffer.
const BUFFER: usize = 1 << 20;
/// The view's first byte in it.
const VIEW_AT: usize = 64 << 10;
/// The view's bytes.
const VIEW_BYTES: usize = 4096;
/// Lanes, one store each.
const LANES: usize = 8;
/// What the buffer holds before the dispatch at dword `w`.
const fn fill(w: usize) -> u32 {
    0xA500_0000 | w as u32
}

/// A case's shader: its one access ([`Case::access`]) at lane `i`'s element
/// `e` of the view's `n`. The views it does not use are declared all the
/// same (the root signature names them).
fn shader(access: &str) -> String {
    format!(
        r"
RWByteAddressBuffer raw : register(u0);
RWBuffer<uint> typed : register(u1);
RWStructuredBuffer<uint2> structured : register(u2);
RWByteAddressBuffer root : register(u3);
cbuffer Params : register(b0) {{ uint n; uint seed; uint unused0; uint unused1; }};
[numthreads(8, 1, 1)]
void main(uint3 id : SV_DispatchThreadID)
{{
    uint i = id.x;
    uint e = 200 * n - 1;
    if (i == 0) e = 0;
    else if (i == 1) e = n - 1;
    else if (i == 2) e = n;
    else if (i == 3) e = n + 1;
    else if (i == 4) e = 2 * n;
    else if (i == 5) e = 8 * n;
    else if (i == 6) e = 32 * n;
    uint v = seed | i;
    {access}
}}
"
    )
}

/// Wine's compiler's messages for `source`, for the report when a
/// pipeline cannot be made.
fn compile_messages(source: &str) -> String {
    use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
    use windows::Win32::Graphics::Direct3D::ID3DBlob;
    let (mut code, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
    // SAFETY: the source lives through the call; out pointers ours.
    let compiled = unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            s!("past-end probe"),
            None,
            None,
            s!("main"),
            s!("cs_5_1"),
            0,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    let text = errors.map_or(String::new(), |e| {
        // SAFETY: the blob's own bytes.
        let bytes = unsafe { std::slice::from_raw_parts(e.GetBufferPointer().cast::<u8>(), e.GetBufferSize()) };
        String::from_utf8_lossy(bytes).trim().to_owned()
    });
    match compiled {
        Ok(()) => format!("compiled ({} bytes); the pipeline failed. {text}", code.map_or(0, |c| unsafe { c.GetBufferSize() })),
        Err(e) => format!("{e:?}: {text}"),
    }
}

/// The element lane `i` stores at, of a view of `n` elements (as the
/// shaders compute it).
fn lane_element(i: usize, n: usize) -> usize {
    [0, n - 1, n, n + 1, 2 * n, 8 * n, 32 * n, 200 * n - 1][i]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Raw,
    Typed,
    Structured,
    Root,
    RawAtomic,
    TypedAtomic,
}

impl Case {
    const ALL: [Case; 6] = [
        Case::Raw,
        Case::Typed,
        Case::Structured,
        Case::Root,
        Case::RawAtomic,
        Case::TypedAtomic,
    ];

    fn name(self) -> &'static str {
        match self {
            Case::Raw => "raw",
            Case::Typed => "typed",
            Case::Structured => "structured",
            Case::Root => "root",
            Case::RawAtomic => "raw_atomic",
            Case::TypedAtomic => "typed_atomic",
        }
    }

    /// The shader's `kind`.
    fn kind(self) -> u32 {
        match self {
            Case::Raw | Case::RawAtomic => 0,
            Case::Typed | Case::TypedAtomic => 1,
            Case::Structured => 2,
            Case::Root => 3,
        }
    }

    fn atomic(self) -> bool {
        matches!(self, Case::RawAtomic | Case::TypedAtomic)
    }

    /// Its shader's one access.
    fn access(self) -> &'static str {
        match self {
            Case::Raw => "raw.Store(e * 4, v);",
            Case::Typed => "typed[e] = v;",
            Case::Structured => "structured[e] = uint2(v, v ^ 0xffffu);",
            Case::Root => "root.Store(e * 4, v);",
            Case::RawAtomic => "raw.InterlockedOr(e * 4, v);",
            Case::TypedAtomic => "InterlockedOr(typed[e], v);",
        }
    }

    /// Bytes per element.
    fn element(self) -> usize {
        if self == Case::Structured { 8 } else { 4 }
    }

    /// The value lane `i` writes (or ORs) at dword `k` of its element.
    fn value(self, i: usize, k: usize) -> u32 {
        let v = 0xC0DE_0000 | (self.kind() << 8) | u32::from(self.atomic()) << 12 | i as u32;
        if k == 0 { v } else { v ^ 0xFFFF }
    }
}

/// The outcome measured on this Mac (1 December 2026, D3DMetal of
/// `shared/wine-cx`), per case; `None` where nothing was measured (the test
/// then only prints). Wine's compiler refuses the structured store ("E5017:
/// Structured buffers store is not implemented") and `InterlockedOr` on a
/// raw buffer ("E5005: not defined on type 'RWByteAddressBuffer'").
const MEASURED: [(Case, Option<&str>); 6] = [
    (Case::Raw, Some("dropped")),
    (Case::Typed, Some("dropped")),
    (Case::Structured, None),
    (Case::Root, Some("written")),
    (Case::RawAtomic, None),
    (Case::TypedAtomic, Some("dropped")),
];

/// What a case's read-back shows.
#[derive(Debug, Default, PartialEq)]
struct Found {
    /// Per lane, whether every dword of its element holds what it wrote.
    landed: [bool; LANES],
    /// Dwords that changed but no lane wrote there (the first 8), and how
    /// many in all.
    others: Vec<(usize, u32)>,
    other_count: usize,
}

impl Found {
    /// `written` (every store landed), `dropped` (only the two inside the
    /// view landed, nothing else changed), `moved` (only those two landed
    /// and other bytes changed: the host clamped or wrapped the index),
    /// `mixed` (some stores past the end landed), `inside_lost` (a store
    /// inside the view did not land: the rig is wrong).
    fn verdict(&self) -> &'static str {
        let past = &self.landed[2..];
        if !(self.landed[0] && self.landed[1]) {
            "inside_lost"
        } else if past.iter().all(|&l| l) && self.other_count == 0 {
            "written"
        } else if past.iter().all(|&l| !l) && self.other_count == 0 {
            "dropped"
        } else if past.iter().all(|&l| !l) {
            "moved"
        } else {
            "mixed"
        }
    }
}

/// Compares the read-back `after` (the whole buffer, dwords) with the fill.
fn found(case: Case, after: &[u32]) -> Found {
    let element = case.element();
    let n = VIEW_BYTES / element;
    let mut expected = std::collections::BTreeMap::new();
    for i in 0..LANES {
        let first = (VIEW_AT + lane_element(i, n) * element) / 4;
        for k in 0..element / 4 {
            let w = first + k;
            let want = if case.atomic() { fill(w) | case.value(i, k) } else { case.value(i, k) };
            expected.insert(w, (i, want));
        }
    }
    let mut out = Found {
        landed: [true; LANES],
        ..Found::default()
    };
    for (w, &got) in after.iter().enumerate() {
        match expected.get(&w) {
            Some(&(i, want)) => out.landed[i] &= got == want,
            None if got != fill(w) => {
                out.other_count += 1;
                if out.others.len() < 8 {
                    out.others.push((w, got));
                }
            }
            None => {}
        }
    }
    out
}

fn buffer_desc(size: usize, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size as u64,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    }
}

/// The probe's queue, list, fence and descriptor heap.
struct Rig {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    done: u64,
    event: HANDLE,
    views: ID3D12DescriptorHeap,
    step: u32,
}

impl Drop for Rig {
    fn drop(&mut self) {
        // SAFETY: our event.
        unsafe {
            let _ = CloseHandle(self.event);
        }
    }
}

/// Root parameters: a table of the three views (u0-u2), the root view
/// (u3), four constants.
const PARAMS: [Param; 3] = [
    Param::Table(&[uav(0, 3)]),
    Param::Uav { register: 3 },
    Param::Constants { register: 0, count: 4 },
];

impl Rig {
    fn new(device: &ID3D12Device) -> windows::core::Result<Rig> {
        // SAFETY: plain creation of objects of our own.
        unsafe {
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                ..Default::default()
            })?;
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
            list.Close()?;
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 3,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            Ok(Rig {
                device: device.clone(),
                queue,
                allocator,
                list,
                fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?,
                done: 0,
                event: CreateEventW(None, false, false, None)?,
                views,
                step: device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV),
            })
        }
    }

    /// Records with `record`, runs it and waits (30 s at most).
    fn run(&mut self, record: impl FnOnce(&Rig)) -> windows::core::Result<()> {
        // SAFETY: our own list, queue, fence and event, one run at a time.
        unsafe {
            self.allocator.Reset()?;
            self.list.Reset(&self.allocator, None)?;
            record(self);
            self.list.Close()?;
            self.queue.ExecuteCommandLists(&[Some(self.list.cast()?)]);
            self.done += 1;
            self.queue.Signal(&self.fence, self.done)?;
            if self.fence.GetCompletedValue() < self.done {
                self.fence.SetEventOnCompletion(self.done, self.event)?;
                if WaitForSingleObject(self.event, 30_000).0 != 0 {
                    return Err(windows::core::Error::from_hresult(E_FAIL));
                }
            }
            self.device.GetDeviceRemovedReason()
        }
    }

    fn committed(&self, kind: D3D12_HEAP_TYPE, flags: D3D12_RESOURCE_FLAGS, state: D3D12_RESOURCE_STATES) -> windows::core::Result<ID3D12Resource> {
        let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
        let mut out = None;
        // SAFETY: plain creation.
        unsafe {
            self.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &buffer_desc(BUFFER, flags), state, None, &mut out)?;
        }
        out.ok_or_else(windows::core::Error::empty)
    }

    /// A buffer of shaders' that holds [`fill`].
    fn filled(&mut self) -> windows::core::Result<ID3D12Resource> {
        let buffer = self.committed(
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_COMMON,
        )?;
        let upload = self.committed(D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_GENERIC_READ)?;
        let mut data = std::ptr::null_mut();
        // SAFETY: the mapping holds `BUFFER` bytes until unmapped.
        unsafe {
            upload.Map(0, None, Some(&mut data))?;
            let words = std::slice::from_raw_parts_mut(data.cast::<u32>(), BUFFER / 4);
            for (w, x) in words.iter_mut().enumerate() {
                *x = fill(w);
            }
            upload.Unmap(0, None);
        }
        // SAFETY: two live buffers of `BUFFER` bytes.
        self.run(|rig| unsafe { rig.list.CopyBufferRegion(&buffer, 0, &upload, 0, BUFFER as u64) })?;
        Ok(buffer)
    }

    /// The buffer's dwords, by a copy to a read-back buffer.
    fn fetch(&mut self, buffer: &ID3D12Resource) -> windows::core::Result<Vec<u32>> {
        let back = self.committed(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST)?;
        // SAFETY: two live buffers of `BUFFER` bytes.
        self.run(|rig| unsafe { rig.list.CopyBufferRegion(&back, 0, buffer, 0, BUFFER as u64) })?;
        let mut data = std::ptr::null_mut();
        // SAFETY: the mapping holds `BUFFER` bytes until unmapped.
        unsafe {
            back.Map(0, None, Some(&mut data))?;
            let words = std::slice::from_raw_parts(data.cast::<u32>(), BUFFER / 4).to_vec();
            back.Unmap(0, None);
            Ok(words)
        }
    }

    /// Runs `case` on a fresh filled buffer; its read-back, or why its
    /// pipeline could not be made.
    fn probe(&mut self, case: Case) -> windows::core::Result<Result<Vec<u32>, String>> {
        let source = shader(case.access());
        let (root, pso) = match crate::compute::pipeline(&source, s!("past-end probe"), 0, &PARAMS) {
            Ok(made) => made,
            Err(e) => return Ok(Err(format!("{e:?}; {}", compile_messages(&source)))),
        };
        let buffer = self.filled()?;
        let n = VIEW_BYTES / case.element();
        let view = |format, first: usize, element: usize, stride: u32, flags| D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_UAV {
                    FirstElement: (first / element) as u64,
                    NumElements: (VIEW_BYTES / element) as u32,
                    StructureByteStride: stride,
                    CounterOffsetInBytes: 0,
                    Flags: flags,
                },
            },
        };
        let descs = [
            view(DXGI_FORMAT_R32_TYPELESS, VIEW_AT, 4, 0, D3D12_BUFFER_UAV_FLAG_RAW),
            view(DXGI_FORMAT_R32_UINT, VIEW_AT, 4, 0, D3D12_BUFFER_UAV_FLAG_NONE),
            view(DXGI_FORMAT_UNKNOWN, VIEW_AT, 8, 8, D3D12_BUFFER_UAV_FLAG_NONE),
        ];
        // SAFETY: three slots of our heap, views of a live buffer.
        unsafe {
            let cpu = self.views.GetCPUDescriptorHandleForHeapStart();
            for (k, desc) in descs.iter().enumerate() {
                let at = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + k * self.step as usize };
                self.device.CreateUnorderedAccessView(&buffer, None, Some(desc), at);
            }
        }
        let constants = [n as u32, case.value(0, 0), 0, 0];
        // SAFETY: live pipeline, heap and buffer; constants on this stack.
        self.run(|rig| unsafe {
            let list = &rig.list;
            list.SetDescriptorHeaps(&[Some(rig.views.clone())]);
            list.SetComputeRootSignature(&root);
            list.SetPipelineState(&pso);
            list.SetComputeRootDescriptorTable(0, rig.views.GetGPUDescriptorHandleForHeapStart());
            list.SetComputeRootUnorderedAccessView(1, buffer.GetGPUVirtualAddress() + VIEW_AT as u64);
            list.SetComputeRoot32BitConstants(2, 4, constants.as_ptr().cast(), 0);
            list.Dispatch(1, 1, 1);
        })?;
        self.fetch(&buffer).map(Ok)
    }
}

/// A case's report line and details.
fn describe(case: Case, f: &Found, ms: f64) -> String {
    let element = case.element();
    let n = VIEW_BYTES / element;
    let mut s = format!(
        "{}: {} (view {VIEW_BYTES} B from byte {VIEW_AT} of a {BUFFER} B buffer, {element} B elements, {ms:.1} ms)\n",
        case.name(),
        f.verdict()
    );
    for i in 0..LANES {
        let e = lane_element(i, n);
        let _ = writeln!(
            s,
            "  lane {i}: element {e} (byte {} of the view, {}): {}",
            e * element,
            if e < n { "inside" } else { "past the end" },
            if f.landed[i] { "landed" } else { "not there" }
        );
    }
    if f.other_count > 0 {
        let _ = writeln!(s, "  {} other dwords changed, first: {:x?}", f.other_count, f.others);
    }
    s
}

/// Stores and atomics past an unordered buffer view's end, on the host.
#[test]
fn past_end_probe_host_stores_past_a_view_end() {
    let Some(device) = crate::host::host().map(|h| h.device.clone()) else {
        eprintln!("past-end probe skipped: no host GPU here");
        return;
    };
    let save = |report: &str| {
        eprint!("{report}");
        if let Some(dir) = std::env::var_os("CARGO_TARGET_DIR") {
            let _ = std::fs::write(std::path::Path::new(&dir).join("past-end-probe.txt"), report);
        }
    };
    let mut rig = match Rig::new(&device) {
        Ok(rig) => rig,
        Err(e) => {
            save(&format!("the probe's rig: {e:?}\n"));
            let _ = writeln!(std::io::stdout().lock(), "    past_end_probe:rig:failed");
            panic!("the probe's rig: {e:?}");
        }
    };
    let mut report = String::new();
    let mut verdicts = Vec::new();
    for case in Case::ALL {
        let started = Instant::now();
        let verdict = match rig.probe(case) {
            Err(e) => {
                let _ = writeln!(report, "{}: the host failed: {e:?}", case.name());
                "host_failed"
            }
            Ok(Err(why)) => {
                let _ = writeln!(report, "{}: no pipeline: {why}", case.name());
                "not_compiled"
            }
            Ok(Ok(words)) => {
                let f = found(case, &words);
                report.push_str(&describe(case, &f, started.elapsed().as_secs_f64() * 1e3));
                f.verdict()
            }
        };
        let _ = writeln!(std::io::stdout().lock(), "    past_end_probe:{}:{verdict}", case.name());
        verdicts.push((case, verdict));
        if verdict == "host_failed" {
            break;
        }
    }
    save(&report);
    for (case, verdict) in &verdicts {
        assert!(
            !matches!(*verdict, "inside_lost" | "host_failed"),
            "{}: {verdict}\n{report}",
            case.name()
        );
    }
    for (case, measured) in MEASURED {
        let got = verdicts.iter().find(|(c, _)| *c == case).map(|(_, v)| *v);
        if let (Some(want), Some(got)) = (measured, got) {
            assert_eq!(got, want, "{}: the host's outcome changed\n{report}", case.name());
        }
    }
}

/// The verdicts from read-backs made up here (no GPU).
#[test]
fn past_end_probe_reads_a_read_back() {
    let words = |case: Case, lanes: &[usize], other: Option<usize>| {
        let mut w: Vec<u32> = (0..BUFFER / 4).map(fill).collect();
        let element = case.element();
        for &i in lanes {
            let first = (VIEW_AT + lane_element(i, VIEW_BYTES / element) * element) / 4;
            for k in 0..element / 4 {
                w[first + k] = if case.atomic() { fill(first + k) | case.value(i, k) } else { case.value(i, k) };
            }
        }
        if let Some(o) = other {
            w[o] = 0;
        }
        w
    };
    let all: Vec<usize> = (0..LANES).collect();
    for case in Case::ALL {
        assert_eq!(found(case, &words(case, &all, None)).verdict(), "written", "{case:?}");
        assert_eq!(found(case, &words(case, &[0, 1], None)).verdict(), "dropped", "{case:?}");
        assert_eq!(found(case, &words(case, &[0, 1], Some(VIEW_AT / 4 + 3))).verdict(), "moved", "{case:?}");
        assert_eq!(found(case, &words(case, &[0, 1, 2], None)).verdict(), "mixed", "{case:?}");
        assert_eq!(found(case, &words(case, &[1, 2], None)).verdict(), "inside_lost", "{case:?}");
    }
    // The last lane's element is still inside the buffer.
    for case in Case::ALL {
        let e = lane_element(LANES - 1, VIEW_BYTES / case.element());
        assert!(VIEW_AT + (e + 1) * case.element() <= BUFFER, "{case:?}");
    }
}
