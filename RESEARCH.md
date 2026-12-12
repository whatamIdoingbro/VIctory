# VIctory / GTA VI (Xbox GDK) investigation — research document

**File:** `~/Documents/VIctory-macOS-halfwave50-main-mac/RESEARCH.md`
**Owner:** continuation of the Napoleon ↔ VIctory investigation.
**Rule of this document:** it is a living document. Every investigation, experiment, source change, build, launch or debugging session must be appended here (status at the top, keep the chronological log at the bottom) *before* moving on. Never delete older findings: mark them **superseded** and keep the evidence.

---

## 0. Labels used everywhere in this document

| Label | Meaning |
|---|---|
| **VERIFIED** | Directly supported by tool output, source inspection or a reproducible test run recorded here. |
| **OBSERVED** | Seen in one specific run, not yet independently reproduced. |
| **HYPOTHESIS** | Plausible explanation that still needs a test. |
| **REJECTED** | Tested and shown wrong or ineffective. |
| **UNKNOWN** | Not established; do not invent a value. |

Address convention used below:

- `image+0x…` — RVA into the title image as the loader maps it (the loader's RVA equals file VMA − `0x140000000`). **ASLR-independent** relative to the image base.
- `0x1471xxxxx`-style absolute values are **runtime addresses from one specific run** and are **ASLR-dependent**; they are quoted only as evidence of structure, never as fixed values.

---

## 1. CURRENT STATUS (read this first)

**Updated 2026-12-03 (post-Start crash reproduced; static analysis of the `int3` field completed). The 2026-12-02 “startup only / no content / no menu” status is superseded.**

| Question | Answer |
|---|---|
| Furthest verified point | **GTA VI's actual menu is reached and settings/Start are selected. Two separate post-Start runs (09:15 and 10:01 UTC) then crash at the same title-image `int3`; no Jason and no gameplay frame have been seen.** |
| Has any GTA VI content appeared? | **Yes.** The Americas screen and its X/Y button interface appeared, followed by the menu. The interface was initially extremely small and incorrectly scaled. |
| Has the main menu been reached? | **Yes — achieved and preserved.** This replaces the old “No”. |
| Has gameplay been reached? | **No.** The crash after Start is the active P0. |
| Latest fatal event | **Reproduced** first-chance `0x80000003` breakpoint at `image+0x29defb1` after the same story-mode pack sequence begins opening. The exception stack is identical between the 09:15 and 10:01 UTC sessions. The WER path then takes a secondary `0xc0000005` at `dbghelp.dll+0x1d549`. |
| Direct cause of the breakpoint (new) | The title's `[rdi]` is **not a world object**. It is a 32-bit **ScriptStore handle token** produced by a **ScriptStore ID→handle map lookup**; the lookup missed and returned the invalid sentinel **`0x003fffff`**. The table is the global ScriptStore registry at `0x149dd7c48`, confirmed by the `"ScriptStore"` literal in its teardown routine at `0x5cd9ba0`. A runtime dump (old mount check, after `HashMap::Initialize`) shows the map **is not empty**: `used=1`, with sole key `0xb407af85`; the provider's cached key is `0x27eb33d7`, which is absent. The failure is therefore a **current-ID/key mismatch or missing registration of the current ID**, not a literally empty map. No insert call site has been identified yet. The current ID that keys the lookup is refreshed only from a nonzero source. The table and the sentinel are guest-title code, not an HLE boundary. §15. |
| Current classification | **VERIFIED:** title-side **ScriptStore script registration/lifecycle** consistency check during ordered script/schema dispatch. **Most consistent:** the ScriptStore map is populated with a **different** key (`0xb407af85`) than the current ID (`0x27eb33d7`); the current ID is either not registered or the wrong ID is cached. **REJECTED:** premature `HashMap::Clear`/teardown before the callback: it would zero the entry/bucket pointers, and the provider has no null check, so the first exception would be an access violation rather than the observed `int3`. **Not supported by evidence:** missing HLE, D3DMetal API error, streaming/resource-mapping failure, and the XMem allocator hook table. §15. |
| Status of ScriptStore lookup | **Owner identified: ScriptStore.** Teardown routine `0x5cd9ba0` references the `"ScriptStore"` literal and clears the map at `0x149dd7c48`; the lazy initializer at `0x5b79600` constructs/reserves it from the layout singleton. The map is the member at `0x149dd7bc8 + 0x80`. `0x141bc8c60` is **`HashMap::Initialize`** (allocate buckets/entries, fill buckets with `-1`, zero entries, used count `0`); `0x1417c8b30` is **`HashMap::Clear`** (zero the map fields). The provider uses that map and global current ID. The map is **not empty**: a runtime dump shows `used=1` and sole key `0xb407af85`, while the cached current ID is `0x27eb33d7` (bucket 16 empty). `0x2227530` is the per-object ScriptStore map constructor (capacity from `this+0x10`, calls `HashMap::Initialize`); `0x5b795e0` is the singleton accessor/lazy initializer. Both only initialize. The insert itself and its lifecycle are still **UNKNOWN**; what is established is a key mismatch, not an empty map. §15.10–§15.11. |
| Are the presented frames genuinely black? | **No longer the latest result.** The earlier all-zero, 1280×720 presentation finding is historical and **superseded**: the Americas/menu screens now present non-black UI frames. |
| Old registry assertion | `image+0x1dac734` was the earlier blocker. It is **historical for this configuration** and is not the current crash. Its findings are preserved in §5–§6. |
| Status of fix | **Not fixed.** No breakpoint or assert has been bypassed; the current crash is a repeatable title-side check in the post-menu world-load path. The failing value is now explained as an invalid **ScriptStore** handle; the exact current ID at the trap, its registration state, and the insert/erase call site are still unresolved. A stale-cached-ID branch is possible but is no longer the leading explanation because no nonzero writer to `[ctx+0xc8]` has been found. A teardown/premature-clear branch is now rejected: `HashMap::Clear` zeroes the pointers and the provider has no null check, so the observed `int3` cannot follow a clear. |
| Reproducibility | **Post-Start failure: 2/2**, with an identical exception stack and different frame counter/duration. Not every earlier launch reached Start (one replay failed at Legal Notices), so only the post-Start trap is confirmed repeatable. |

**Current blockers, ranked:**

1. **(P0) Crash after Start, during the menu→gameplay transition.** The title reaches `image+0x29defb1` (`int3` / `0x80000003`) after opening `G:\pack\story000_restofworld\story000_restofworld.rpf`, `story000_bvh4` and `shared_minigame000_bvh4` (and, in the reproduction, `shared_minigame000`); WER then faults secondarily in `dbghelp.dll+0x1d549`. No world or gameplay frame is rendered. §13–§14.
2. **(P1) Incorrectly scaled UI** — the Americas/menu UI was reported extremely small in the earlier windowed presentation. Fullscreen at 1512×949 showed large, readable setup UI; the exact DPI/viewport cause is not yet established. §13.
3. **(P1) No host pipeline for hull/domain/geometry** — one draw per frame is dropped (`no host pipeline: only vertex, mesh, pixel and compute stages are translated`). §7.
4. **(P2) D3D12.X device slots `0x1b8` / `0x1c8` / `0x218`** are wired (slot `0x1c8` really creates PSOs) but do **not** determine the current crash. §4.5.
5. **(P2) D3D12.X `CreateDerivedGraphicsPipelineStateX` (`0x1b8`) and `DeserializeComputePipelineStateX` (`0x218`) semantics** still not exercised by the title. §4.5.
6. **(P3) A `ReadFile` access-denied warning** (`error=38`) on a title thread. §4.9.
7. **(HISTORICAL) Mount identifier `DBF9FE73` missing from the descriptor table** → the old registry assertion `image+0x1dac734`. Preserved, but not the current failure. §5.

**Current success milestones:**

- [x] Reach GTA VI menu.
- [x] Select settings.
- [ ] Successfully transition into gameplay.
- [ ] Render the first actual gameplay frame.
- [ ] See Jason.
- [ ] Achieve stable gameplay.

---

## 2. Project overview

### 2.1 What VIctory is

VIctory is a **Xbox GDK game loader + HLE (high-level emulation) layer + D3D12.X→host-D3D12 translator** for Apple Silicon Macs. It lets a *console* (Xbox Series X|S) game's executables run on macOS by emulating the console APIs the title expects instead of the PC ones.

Components (source-verified):

| Crate / app | Responsibility |
|---|---|
| `apps/victory` | CLI entry point; `run` maps the title image, applies patches, installs HLE, starts the process (`apps/victory/src/run.rs`). |
| `crates/victory-loader` | PE image mapping, imports/thunks, TLS, crash handling, the diagnostics hooks used in this investigation (`windows.rs`, `thunks.rs`, `crash.rs`, `patch.rs`, `resolution.rs`, `masked.rs`, `wide.rs`). |
| `crates/victory-hle` | The emulated API surface, one module per subsystem: `xmem`, `xsystem`, `xuser`, `xpackage`, `xgameruntime`, `dstorage`, `d3d12x`, `files`, `lifecycle`, `display`, `apu`, `net`, … (`crates/victory-hle/src/modules/`). `lib.rs` decides which DLL/exports are HLE'd. |
| `crates/victory-gpu` | D3D12 object model (device, pipeline, resources, command lists), shader translation, capture (`device.rs`, `pipeline.rs`, `pipeline/`, `draw.rs`, `capture.rs`). |

### 2.2 Relationship with the surrounding stack (VERIFIED from docs + scripts)

- **CrossOver Wine (CodeWeavers 26.3, Wine 11.x)** — the Windows host OS emulation. VIctory's `victory.exe` is a Windows PE build; Wine provides `ntdll`, `kernel32`, COM plumbing, threads, files, and loads the real `d3d12.dll`/`dxgi.dll`.
- **D3DMetal 4.0 beta 3** (Apple's “Evaluation environment for Windows games” redistributable) — the D3D12→Metal translator *under* Wine. VIctory's translated host calls land on D3DMetal, which lands on Metal. **D3DMetal 3.0 is known-bad for this title** (`docs/macos.md`).
- **Rosetta 2** — everything is x86-64 Windows code; Rosetta executes it on Apple Silicon. `ROSETTA_ADVERTISE_AVX=1` is exported by the launcher.
- **Rust (1.98.1 toolchain per `rust-toolchain.toml`)** — VIctory is written in Rust and cross-compiled for `x86_64-pc-windows-gnullvm`.
- **Xbox GDK** — the console API family the title is compiled against (`d3d12_xs.dll`, `xgameruntime`, `XMem*`, `XPackage*`, `XSystem*`, `DirectStorage`).
- **D3D12 / D3D12.X** — the title's rendering API. *D3D12.X* is the console variant whose device has extra vtable slots (`0x1b8`, `0x1c8`, `0x218`, `0x1f0`, …) beyond PC D3D12.

### 2.3 Ordinary Windows game vs Xbox GDK game

| | Ordinary Windows game | Xbox GDK (this title) |
|---|---|---|
| Imports | `kernel32`, `d3d12`, `dxgi`, … | `api-ms-win-*` + `xgameruntime.dll` (one forwarder DLL: `XMem*`, `XSystem*`, `XPackage*`, `XUser*`, `XAsync*`, `XGame*`, `DirectStorage*`), `d3d12_xs.dll`, `xusmm`, `XCurl`, `libHttpClient.GDK`, `XboxBvhBuilder`, `Bink2Scarlett`, AMD FidelityFX Xbox DLLs |
| Memory | `VirtualAlloc` | `XMemVirtualAlloc`, `XMemAlloc` + title-supplied allocation hooks (`__XMemAllocationHooks__`) |
| Identity | account login | offline console user, XUID `0x0009_0000_0000_0001`, gamertag `Player` (`xuser.rs`) |
| Packaging | loose files | `XPackage` mount registry (`:\\` mount points such as `common:/`, `platform:/`, `audio:/`), `.ttpf`, RPFs |
| GPU | D3D12 | D3D12.X (extended device vtable, `Deserialize*PipelineStateX`/`CreateDerived*`) |
| Self-check | none | **subsystem registry consistency assert** (`image+0x1dac680`/`+0x1dac734`) that requires every registered mount key to exist in the descriptor table |

Because the title is a **console build**, the check at `0x1dac734` has no PC counterpart: on a real console every mount registered by the game is by construction present in the SDK registry.

### 2.4 How a GDK title is loaded and executed

1. `victory run --execute <exe>` reads the title PE, computes its image size, and maps it at a preferred base `0x140000000` (falls back to another base; **observed** base `0x6fffed3e0000` when the preferred one is taken).
2. Relocations, TLS (static TLS index redirected), and section protections are applied. `.text` is made writable long enough for byte patches.
3. The loader patches well-known title sites (e.g. `resolution.rs` `DIV_ZERO` at `image+0x28f03e8`, `OWN_SCALE_CLAMP` at `image+0x7e9459`, `clwb` loops → `NOP`s) and applies the generic `VICTORY_PATCH=<rva>:<hex>` hook.
4. Imports are bound to HLE stubs (`thunks.rs`); an export with no handler traps (`UnimplementedPolicy::Trap`) or returns zero (`ReturnZero`, diagnostics).
5. The process starts, runs the title's thread callbacks, and the title calls into the HLE for its subsystem setup, memory, mounts, GPU device and pipelines.
6. Title `int3`/faults are caught by the crash handler (`crash.rs`), which can log, skip listed `int3`s (`VICTORY_SKIP_TITLE_INT3`) and dump state (`VICTORY_DUMP_REGISTRY`).

### 2.5 Exact execution pipeline from `victory.sh` to the game

`tools/macos/victory.sh run --execute <exe>` (VERIFIED by reading the script):

1. Asserts the patched Wine exists at `$WINE` (default: the Wine built by `tools/macos/build-crossover-wine.sh`, i.e. `target/wine-cx`), else tells you to run that script.
2. Resolves a DXC helper for the 64-thread argument clamp (`tools/macos/dxc-d3dmetal.sh` over D3DMetal's `libdxcompiler.dylib`) and exports `DXC_LIB` / `VICTORY_HELPER_DXC` unless already set.
3. Builds: `VICTORY_DIAGNOSTICS=1` → `cargo build --quiet --release -p victory --features diagnostics --target x86_64-pc-windows-gnullvm`; otherwise the same **without** the feature. (≈ 35–45 s incremental; ~100 MB `victory.exe`.)
4. `WINEPREFIX` defaults to `target/wineprefix-play`.
5. `WINEDLLOVERRIDES="mscoree,mshtml=;winedbg.exe=d;d3d12,d3d12core,dxgi=b"` — builtin D3D12/DXGI so D3DMetal is used.
6. `ROSETTA_ADVERTISE_AVX=1`, then runs `victory.exe run --execute <exe>` under that Wine.

Everything after that (image mapping, HLE, GPU) is VIctory itself. **Note:** the script rebuilds on every invocation, so the `VICTORY_DIAGNOSTICS` setting must be identical between build and run, otherwise Cargo silently swaps binaries.

---

## 3. Environment and build configuration

### 3.1 Host (VERIFIED, `sw_vers`, `uname -m`, `sysctl`, this session)

| Item | Value |
|---|---|
| macOS | 26.6.2 (build 25G83) |
| CPU | Apple M1 Pro (arm64), host running everything under Rosetta |
| Screen | 1512×982 logical |
| Adapter name the title sees | `VirtualApple @ 2.50GHz` (D3DMetal's adapter for Wine) |
| Windows version the title sees | Windows 10.0.19045 |
| Free disk | ~11 GiB of 460 GiB (≈ 97 % used) — **the disk is the scarcest resource here** |

### 3.2 Toolchain

| Item | Value |
|---|---|
| `rust-toolchain.toml` pins | channel `1.98.1`, targets `x86_64-pc-windows-msvc`, components rustfmt/clippy |
| Actually used by builds | `rustc`/`cargo` 1.97.1 (whatever is on `PATH` at build time — the toolchain file does not force a download because the build uses the default host channel in this checkout) — **VERIFIED** via `rustc --version` |
| Cross target | `x86_64-pc-windows-gnullvm` (MinGW-w64 ABI). `windows-gnu` is unusable: Rust keeps thread-locals in OS TLS slots there and the loader only saves/restores static TLS (`docs/macos.md`). |
| Linker | `tools/macos/gnullvm-cc.sh` (Homebrew clang + lld against mingw-w64 runtime) |
| Wine used | `target/wine-cx/bin/wine`, `wine-11.0` (**VERIFIED**), built by `tools/macos/build-crossover-wine.sh` from CodeWeavers' CrossOver 26.3 Wine source |
| D3DMetal | Apple “Evaluation environment for Windows games” (GPTK) 4.0 beta 3, `redist/lib` copied over `target/wine-cx/lib`; `d3d12core.dll` present in `target/wine-cx/lib/wine/x86_64-windows/` |
| DXC helper | `tools/macos/dxc-d3dmetal.sh` over D3DMetal's x86-64 `libdxcompiler.dylib`, run under Rosetta; `VICTORY_HELPER_DXC` is exported by `victory.sh` when present |
| Whisky | installed at `/Applications/Whisky.app` (3.10.4) — **not used** for these runs |
| CrossOver.app | **not installed** at `/Applications/CrossOver.app`; only its **Wine build** is used, from `target/wine-cx` |

### 3.3 Build commands

```sh
# Diagnostics build (crash dumps, registry dump, debug logs). ~40 s incremental.
cd ~/Documents/VIctory-macOS-halfwave50-main-mac
cargo build --release -p victory --features diagnostics --target x86_64-pc-windows-gnullvm

# Plain release build
cargo build --release -p victory --target x86_64-pc-windows-gnullvm

# Normal way to build+run (rebuilds automatically, sets Wine/D3DMetal env)
VICTORY_DIAGNOSTICS=1 sh tools/macos/victory.sh run --execute /Users/apple/Documents/Data/game_scarlett_master.exe
```

Binary path: `target/x86_64-pc-windows-gnullvm/release/victory.exe` (≈ 100.9 MB with diagnostics).

**Build caveat learned the hard way:** a build piped through `| grep -E '^error'` can hide a failed compile and leave a stale binary; always confirm the build output ends with `Finished`. If a patch “did nothing”, check that the cave bytes were really replaced (the loader prints `patch <rva> at +<rva> (<n> bytes): true`).

### 3.4 Runtime configuration / launch

```sh
cd ~/Documents/VIctory-macOS-halfwave50-main-mac
VICTORY_DIAGNOSTICS=1 sh tools/macos/victory.sh run --execute /Users/apple/Documents/Data/game_scarlett_master.exe
```

Environment exported by `victory.sh`: `WINEPREFIX=<repo>/target/wineprefix-play`, `WINEDLLOVERRIDES="mscoree,mshtml=;winedbg.exe=d;d3d12,d3d12core,dxgi=b"`, `ROSETTA_ADVERTISE_AVX=1`, plus `DXC_LIB`/`VICTORY_HELPER_DXC` when the DXC helper exists. Run invocations in this document additionally used `WINEDEBUG=-all`.

**Killing a hung run:** `timeout(1)` does not exist on this host. Use Python:

```python
p = subprocess.Popen(cmd, stdout=f, stderr=subprocess.STDOUT, start_new_session=True)
p.wait(timeout=100)  # on TimeoutExpired: os.killpg(p.pid, signal.SIGKILL)
```

Give runs **at least 80–130 s**: under 30 s you only capture cargo noise; the title reaches the assert some 6–10 s after start, but a run with profiling/captures needs much longer.

### 3.5 Disk and build-resource notes

- **VERIFIED:** ≈ 11 GiB free. `/tmp/vic.asm` (a 1.6 GB `objdump -d` of the title) is the single largest scratch file; registry dumps (`/tmp/vreg*`, `/tmp/vfix*`) are small (tens of KB–MB).
- Do not `cargo clean`; do not build extra profiles (`debug`, `--all-targets`) unless required — an incremental release rebuild is the cheapest loop (~40 s).
- Copy the title image out of the Wine cache for objdump only; never write into `/Users/apple/Documents/Data`.
- `Data/` is ~208 GB; the image cache copy is at `target/wineprefix-play/drive_c/users/crossover/AppData/Local/victory/cache/images/victory-image-b99f876b74d4a77f.dll`.

### 3.6 Assumptions that are *not* verified

- **UNKNOWN:** the exact CrossOver source revision string (the script names 26.3; the built Wine reports `wine-11.0`).
- **UNKNOWN:** whether the DXC helper was actually used in every run (it only affects the argument-clamp shader, not GPU correctness of the registry path).
- **HYPOTHESIS:** the title's behaviour may differ on D3DMetal 4.0 beta 3 vs 3.0; `docs/macos.md:178` records that 3.0 hits `+0x1dac734` at ~7 s while 4.0b3 on another tester's machine passed it, but that same tester later hit it on 4.0b3 too. The assert is therefore **not** purely a D3DMetal-version issue.

---

## 4. GTA VI game information (read-only findings)

**The original game data under `/Users/apple/Documents/Data` was never modified.** All inspection below is read-only (`ls`, `file`, `strings`, `head`).

### 4.1 Identity (VERIFIED)

| Item | Value | Source |
|---|---|---|
| Executable | `game_scarlett_master.exe` | `ls` |
| Path | `/Users/apple/Documents/Data/game_scarlett_master.exe` | |
| Size | 120,181,760 bytes (≈ 115 MiB) | `ls -l` |
| Image as the loader sees it | 115 MB image, `image size ≈ 0x729d400` | crash diagnostics |
| File type | PE32+ GUI x86-64 Windows image | `file` |
| Product | Grand Theft Auto VI (Rockstar Games, `RockstarGamesInc.28872443D20A7`) | `appxmanifest.xml` |
| Package version | `1.0.2.1` | `appxmanifest.xml` `<Identity Version=` |
| Title id | `7952987A` — the manifest's protocol is `ms-xbl-7952987a` | `appxmanifest.xml` |
| Build/version string seen at runtime | `930.048.020-vb_sub_story`, build `1.0.2.1 (b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93)` | title log output; the image cache is named `victory-image-b99f876b…` after the hash |
| Application id | `GTAO`, `EntryPoint=GamingProxyApp.Application.EntryPoint` | `appxmanifest.xml` |
| Capabilities | `internetClient`, microphone | `appxmanifest.xml` |
| SHA-256 of the executable | **UNKNOWN** in this document | |

### 4.2 Directory structure (`/Users/apple/Documents/Data`)

Verified entries include:

```text
game_scarlett_master.exe        115M   the title's image
appxmanifest.xml                       package manifest (read above)
MicrosoftGame.Config                   GDK game config
microsoft_gameconfig.bin
Catalog000.bin                         catalog / signature data
levels.rpf                        71G    world/level archives
movies.rpf                        8.2G   video
packs.rpf                         4.5G   packed assets
core_bvh4.rpf, story000_script.rpf     script archive
pack/                                  packed assets
ttdb_ui.ttpf, ttdb_maps.ttpf, ttdb_props.ttpf, ttdb_terrain_image_based.ttpf
temp/, storage/{settings,cloudpers,cloudcache}   title-writable state
xbs_logo_44.png, xbs_logo_store.png (and xbs_splash / 150 / 480 per manifest)
16 DLLs (below)
```

Total size ≈ 208 GB. **VERIFIED:** no `logs/` directory in `Data/`; the title writes its crash log to `t:\victory-…-vc.crash.log` (e.g. `t:\victory-20261202-210532-32.crash.log`), i.e. the Wine `T:` drive root.

**Note on mounts:** the registry's mount names (`common:/`, `platform:/`, `audio:/`, `story000:/`, `story000_bvh:/`, `story000_GC:/`, `core_bvh4_GC:/`, `bvhpack:/`, `mbvhpack:/`, `zcommon:/`) do **not** map one-to-one onto directories on disk — they are virtual mount points resolved through the title's own mount table (§5.4).

### 4.3 The 16 DLLs shipped with the game (VERIFIED `ls *.dll`)

| DLL | Role (from the GDK/PC equivalents) |
|---|---|
| `Bink2Scarlett.dll` | Bink 2 video (cut-scenes / splash) |
| `XCurl.dll` | Xbox libcurl |
| `XboxBvhBuilder.dll` | BVH builder for ray tracing (`*_bvh`, `core_bvh4`, `bvhpack` mounts) |
| `amd_fidelityfx_loader_xbox.dll`, `amd_fidelityfx_upscaler_xbox.dll` | AMD FidelityFX (FSR) — the title's own upscaler that `resolution.rs` patches |
| `libHttpClient.GDK.dll` | GDK HTTP stack |
| `concrt140.dll`, `vccorlib140.dll`, `vcomp140.dll` | MSVC concurrency / C++/CX / OpenMP |
| `msvcp140*.dll` (5), `vcruntime140*.dll` (2) | MSVC C++/C runtimes |

The title also imports heavily from `xgameruntime.dll` and `d3d12_xs.dll`. **These are not shipped with the game** — the console OS provides them, which is exactly the surface VIctory HLE emulates.

### 4.4 APIs supplied by VIctory HLE (`crates/victory-hle/src/modules/`, VERIFIED)

`apu`, `audio`, `d3d12x`, `display`, `dsp`, `dstorage`, `fidelityfx`, `files`, `gameinput`, `gameinput_mac`, `gameinput_menu`, `kernel`, `lifecycle`, `media`, `net`, `rpcrt4`, `speech`, `storage`, `xasync`, `xg`, `xgame`, `xgameruntime`, `xgamesave`, `xgameui`, `xmem`, `xnetworking`, `xpackage`, `xstore`, `xsystem`, `xuser`.

### 4.5 Runtime behaviour of the title (VERIFIED from its own log output)

- `Game State: Game Init`, `Frame: 0`, `Game Running Time: 0h:0m:0s`.
- `TileHeap: used (6Mb) - total (6236Mb)`.
- Camera position `<262144,262144,21600>` (the world camera is set up).
- `GFX Queue: 29a5ee15`.
- Resolution: the title's own 2/3 render scale — **2560×1440 render for a 3840×2160 output** (`resolution.rs` log line).
- ~**25,450 graphics pipeline states** are created before the assertion.
- One draw per frame is dropped for missing hull/domain/geometry translation (§7).

### 4.6 Other read-only observations

- The image contains **no** plain `7952987A`, `930.048` or `1.0.2.1` strings (`strings -a | grep` empty) → the version identity lives in package metadata, or is stored UTF-16/encoded. **UNKNOWN:** exact encoding.
- The image is a **self-contained 115 MB DLL** with statically linked CRT and internal GCD/registration machinery. **Consequence:** import patching is not a practical lever for the subsystem registry; registration code is in-image, so the only legitimate levers are (a) making the HLE APIs the title calls behave correctly, and (b) instrumenting code caves purely to diagnose (never to fake success).

---

## 5. Architecture and reverse-engineering findings

All addresses here are **image RVAs** (`image+0x…`) unless marked otherwise. The runtime base changes per run (**ASLR**); every absolute pointer quoted below is from the run named in the evidence.

### 5.1 Loader / image layout (VERIFIED)

| Item | Value | Evidence |
|---|---|---|
| Preferred base | `0x140000000` | `windows.rs` log `preferred 0x140000000` |
| Base actually used | `0x6fffed3e0000` (this session's runs) | log `mapped at 0x6fffed3e0000` |
| Derivation of the base | from a crash: `rip 0x6FFFEF18C734 − image+0x1dac734` | crash log |
| objdump addresses | VMA = base-independent; RVA = VMA − `0x140000000` | `/tmp/vic.asm` header addresses |
| Static TLS | index redirected (`static TLS redirected index=1 patched=…`) | loader log |
| `clwb` loops | 8 loops replaced with NOPs (`clwb` is not valid under Rosetta/Wine) | log `clwb loops 8 made NOPs` |

### 5.2 The subsystem registry (the thing that asserts)

**Structure (VERIFIED by disassembly + `VICTORY_DUMP_REGISTRY` memory dumps):**

```text
image+0x7f00510   ->  pointer-sized global G              (runtime: 0x1471ac180 in this session's runs)
G + 0x2b0             main registry hash table descriptor
G + 0x2a0 / +0x2a8    secondary table (cap 0 / base 0 in every dump so far)
image+0x63011dc   ->  32-bit key enforced by the check: 0xC1FA30C2
image+0x63011e0   ->  another checked key: 0xDF7B0EC5
image+0x6301180   ->  key table used by the systolic helpers
```

**Descriptor (`G+0x2b0`; runtime `0x146dc6a30` this session):**

| Offset | Meaning (VERIFIED by dump `desc.bin`) |
|---|---|
| `+0x10` / `+0x18` | (cap, base) of a **4-group** SwissTable — holds the mount/descriptor sub-entries |
| `+0x20` / `+0x28` | (cap, base) of another table |
| `+0x30` / `+0x38` | (cap, base) of the **2-group main table** — keys type each record |
| `+0x40` / `+0x48` | (cap, base) of a fourth table |

**SwissTable layout derived from dumps (`main.bin`, 544 bytes = 2 × 0x110):**

```text
group size   0x110
  +0x00      16 control bytes (H2 nibbles; 0xFF/0x80 sentinel for empty)
  +0x10      16 slots × 0x10:  key u32 at slot+0x0,  value u64 at slot+0x8
```

Contents of the main table in this session's runs (**VERIFIED**, `registry.txt` + `main.bin`):

| Group | Slot | Key | Value (runtime address, run-specific) |
|---|---|---|---|
| 0 | 0 | `0x9F62D512` | `0x14711d480` |
| 0 | 1 | `0xAEE74B7D` | `0x14711d580` |
| 1 | 0 | `0xA137CED5` | `0x14711d540` |
| 1 | 1 | **`0xC1FA30C2`** | `0x14711d5c0` |

### 5.3 The record behind key `0xC1FA30C2` — `+0x20` is a count, not 8

**Correction accepted this session (supersedes the earlier wording).**

Reading the record (`main_1_b.bin`, runtime `0x14711d5c0`) as raw 16 bytes gives `+0x20 = 0x0000000800000008` — two adjacent 32-bit fields that both hold 8. The code at `image+0x292d2f2` proves the record is a **`std::vector<u32>`** with vector fields at **`+0x00` (size)** and **`+0x04` (capacity)**, and the data pointer at **`+0x20`**:

```asm
image+0x292d2f2   mov    0x4(%rsi), %eax        ; eax = *(u32*)(rsi+0x4)  = Capacity
image+0x292d2f5   mov    0x20(%rsi), %r15       ; r15 = *(u64*)(rsi+0x20) = Data pointer
image+0x292d2f9   shl    $4, %eax               ; Capacity * 16
image+0x292d2fc   cmp    %eax, %r13d            ; (Bucket*16+Slot) vs Capacity*16
```

Therefore:

| Field (as loaded) | Register | Meaning |
|---|---|---|
| `rsi+0x00` | `%ebx` | **Size (count) = 7** |
| `rsi+0x04` | `%eax` | **Capacity = 7** |
| `rsi+0x20` | `%r15` | **Data pointer = `0x147190e00`** (this session) |

**The eight 32-bit values** at `0x147190e00` (**VERIFIED**, identical in `/tmp/vfix1`, `/tmp/vfix4`, `/tmp/vreg7`):

```text
[0] DBF9FE73   [1] FA1A014A   [2] D55AC38B   [3] 7850D105
[4] 46B8336A   [5] AB498BE2   [6] 3F79597D   [7] 00000000  (past-the-end; not an element)
```

So the earlier statement *"the vector has count 8 and the 8th entry is zero"* was **a misreading of a 64-bit load of two 32-bit fields**; the vector holds **7** identifiers. The zero at index 7 is unused slack. **The check still fails**, and the disassembly shows exactly where (§5.5).

### 5.4 Mount / descriptor sub-entries

`desc_tbl.bin` (4 groups, the `+0x10/+0x18` table) holds the **mount entries**: 50 non-null sub-entries whose values are mount objects with vtables at `image+0x63017f0 / +0x6301720 / +0x63017c0` and name strings at `+0x70 … +0xb8`.

Names observed (**VERIFIED**): `common:/`, `platform:/`, `audio:/`, `story000:/`, `story000_bvh:/`, `story000_GC:/`, `core_bvh4_GC:/`, `bvhpack:/`, `mbvhpack:/`, `zcommon:/` (plus more of the 50). Their records' string fields `+0x8/+0x18/+0x28/+0x38/+0x48` are all zero.

> **CORRECTION (2026-12-02 23:1x — see §5.11).** The analysis in §5.5–§5.6 below,
> and the 22:18 log entry, contain a claim that `image+0x292d370` validates the
> seven mount identifiers. That claim is **REJECTED** by newer runtime evidence.
> `0x292d370` is the four-group small-key table of a *different* record (keys such
> as `0x110`, `0x220`, `0x330`). The actual consumer of the seven-identifier
> vector is `image+0x1d77d90` -> `image+0x292d0b0` (`+0x292d0e8` lookup) ->
> `+0x292d370`. §5.11 supersedes §5.5–§5.6; the older text is kept unedited
> below so the record shows what was believed and why it was wrong.

### 5.5 The failing lookup, exactly (VERIFIED by static disassembly)

`image+0x14292e290` (the check reached through the record's virtual `[vtable+0x18]` call) **iterates the 7 identifiers backwards**, and for each:

```asm
image+0x292e304   mov    -0x4(%r13), %r8d        ; id = *(--p)   (reverse iteration)
image+0x292e30d   mov    0x10(%rax), %ecx         ; ecx = table cap (4)
image+0x292e310   mov    0x18(%rax), %rdx         ; rdx = table base
image+0x292e314   call   0x14292dd50              ; SwissTable lookup (cap=4, base, id)
image+0x292e319   test   %rax, %rax
image+0x292e31c   je     0x14292e43d              ; FAILURE PATH: id not found
image+0x292e322   mov    (%rsi), %r8
image+0x292e32b   call   *0x18(%r8)              ; rcx = record, rdx = found value -> check
image+0x292e32f   test   %al, %al
image+0x292e331   je     0x14292e43d              ; FAILURE PATH: check returned false
```

The first validator's equivalent loop (`image+0x292d370`) does the same forward: lookup at `0x292d3b1`, failure jump `0x292d3c8`. Conclusion:

- The 7 identifiers `DBF9FE73 FA1A014A D55AC38B 7850D105 46B8336A AB498BE2 3F79597D` are looked up **one by one** in the cap-4 descriptor table.
- **At least one** lookup returns null, or its per-record check returns false.
- Which identifier, and whether the record is missing or fails validation, is the precise next question (§10).

**Superseded hypothesis:** *"the zero 8th key makes the lookup return null"*. Based on the 64-bit misread of `+0x20`; the loop never reaches index 7 (§5.3). Kept here for the record.

**Current leading hypothesis:** *a mount registration is missing or failed, leaving an identifier in the record's vector with no descriptor-table entry.* Support: (a) the record's strings are **audio RPF paths** (`audio:/sfx/Core.RadioStation.back_country_radio.rpf`, `audio:/sfx/Core.RadioStation.busybody_neighbour.rpf` at `+0x80`/`+0xc0`), so the record describes **mounted RPF archives**; (b) the loader's SwissTable uses 32-bit **runtime ids** rather than HSTRINGs, so per-archive ids are plausible; (c) no HLE API currently registers per-archive descriptors of that kind.

### 5.6 Call chain of the assertion (VERIFIED)

```text
title start-up
  -> image+0x1dac680  validator
       0x1d4f770 (G+0x2a0/G+0x2b0, key)  -> true   (key present in main table)
       0x1d5ec00 (G, key)                -> true
       0x1d77d90 (G, key)                -> FALSE  <-- decides the int3
            -> 0x292d0b0 (true)
            -> 0x292d130 (secondary table cap 0) -> false
            -> 0x292d220 (G, key)
                 0x292d130 -> false
                 0x292cf90 (cap 2, main base, key) -> value (magic 0xA5B5ECB4)
                 value + 0x20 -> {size 7, capacity 7, ptr}
                 0x292d370 (record, &vector)
                      0x292dd50 (cap 4, desc table, id) -> null => fail
                      else call [record vtable+0x18] -> 0x194be30
                            0x29328c0 / 0x2932910 / 0x2932960 / 0x29329b0 / 0x1a16300
                            0x2932a00 (6th; reads subentry+0x78 as a table)
  -> image+0x1dac734  int3 (the assert)
```

Sub-check details (**OBSERVED**, per-function):

| Function | Checker | Notes |
|---|---|---|
| `0x29328c0` | `0x2932a50` | hashes; accepts only `0xCC2D4526` (needs `0x14501ad20()==1`), `0xDF3407B5` (always), `0x1D3530D1` (needs `==2`) |
| `0x2932910` | `0x142213730` | string field check |
| `0x2932960` | `0x142213720` | string field check |
| `0x29329b0` | `0x142213420` | string field check |
| `0x1a16300` | `0x1a16500` | string field check |
| `0x2932a00` | lambda `0x2932b00` | registers keys found in `subentry+0x78` into `second+8` |

`0x14501ad20` returns 1 if a thread-safe static byte is true, otherwise 2; the byte is `something()==6` from `0x1455deb88`. **UNKNOWN** what that static is.

### 5.11 The real mount check — what the registry validator actually requires (VERIFIED, 2026-12-02 23:0x–23:2x)

`image+0x1d77d90(G, key)` does exactly three things:

```asm
image+0x1d77d90  call 0x14292d0b0                 ; stage 1: mount gate
image+0x1d77db6  test %al,%al
image+0x1d77db8  je   0x1d77e0a                  ; -> return 0
image+0x1d77dba  mov  0x2a8(%r14),%rbx           ; G+0x2a8
image+0x1d77dd2  ...  0x14292d130(second, key)   ; stage 2 (currently cap 0 -> false)
image+0x1d77deb  call 0x14292d220                 ; stage 3 (only if 2 missed)
image+0x1d77dfe  ret  (rax = edi = eax of stage)  ; nonzero -> int3 is skipped
```

Stage 1, `image+0x292d0b0` (read in full):

```asm
image+0x292d0c8  cmpq $0,0x2a0(%rdi)             ; mount object present?
image+0x292d0d2  mov  0x2b0(%rdi),%rax
image+0x292d0de  mov  0x30(%rax),%ecx / 0x38(%rax),%rdx   ; four-group table cap/base
image+0x292d0e8  call 0x14292cf90(cap, base, key) ; -> record
image+0x292d0f2  cmpl $0,0x24(%rax)               ; record+0x24 (capacity)
image+0x292d0f8  cmpl $0,0x14(%rax)               ; record+0x14
image+0x292d0fe  call *0x58(%vtable(0x2a0(%rdi))) ; virtual mount with (key)
```

**Runtime evidence** (`/tmp/victory-fix22.log`, `VICTORY_PATCH=292d0ed:cc`):

```text
mount stage lookup key=0x00000110 value=0x14731d5c0 f14=0 f24=7 mount=0x1473ac420
```

* The local key is **`0x110`**, the record is found (`f24 = 7` = the same seven-element vector), and `+0x14 == 0`.
* The branch at `0x292d0f8` is `je 0x292d129`; `0x292d129` sets `sil = 1` and returns **true**. So with `+0x14 == 0` stage 1 **succeeds without calling the virtual mount**. The virtual-call probe at `0x292d0fe` correctly never fires; `VICTORY_PATCH=292d0fe`/`292d110` runs were therefore probes of a path this record does not take.
* Stage 2 (`0x292d130(second, key)`) has cap 0 and returns false, so stage 3 (`0x292d220`) runs. This is the path that actually decides the assert.

**Key correction to the earlier reading of `0x292d370`.** The probe at `0x292d432` reports the key actually read from the element pointer (`rbx`), which shows the function walks *local table keys*:

```text
key=0xd521d1ea key=0xac9e7e35 key=0x20ef298e key=0x938b83b2 key=0x0a802776 key=0x5eb5e655 ...
key=0xdbf9fe73 key=0xfa1a014a key=0xd55ac38b   (then no further probes)
```

Only **three** of the seven identifiers (`DBF9FE73 FA1A014A D55AC38B`) are ever looked up; the iteration stops after the third. The first two are the first and second descriptors of the mount table (`desc_tbl.bin` bucket 0 slot 2 and bucket 2 slot 2); the third is bucket 3 slot 0. The remaining four (`7850D105 46B8336A AB498BE2 3F79597D`) are **never reached**, so they are not the blocker.

Therefore: the earlier statement that `0x292d370` validates *all seven* mount ids is wrong, and so is the idea that the missing identifier is the eighth. The blocking condition is the per-entry validation that ends on `D55AC38B`.

### 5.12 The descriptor-record shape (`id_*.bin`, VERIFIED)

Each descriptor value in the mount table is a **16-byte inline record** in runtime memory:

| Offset | Meaning | Example for `DBF9FE73` |
|---|---|---|---|
| `+0x00` | vtable (in image), RVA | `0x6FFF6EF700` -> RVA `0x6301700` |
| `+0x04` | literal `00 00 00 00` | - |
| `+0x08` | string pointer (`0` for this record) | `0` |
| `+0x10` | string pointer to the RPF path | `0x14736FE90` -> `audio:/sfx/...` |
| `+0x18` | packed `(u16, u16)` id | `0x12, 0x13` |

Dumping all 50 descriptors (`/tmp/vfix18/desc_tbl.bin`) shows the table is a perfectly formed 4-bucket SwissTable: **50 rows, 0 mismatches** between the stored H2 byte/bucket and the key's low bits, and the high 32 bits of every value form a contiguous heap range `0x14736F700 … 0x1473B07B0`. This proves the mount table itself is intact and correctly built.

`sub_*_*.bin` dumps confirm each record holds a live RPF path string, e.g. `audio:/sfx/Core.RadioStation.back_country_radio.rpf`, `bvhpack:/...`, `common:/...`.

### 5.13 Two registry records are validated at start-up

`image+0x1dac680` checks **two** keys, not one:

| Key | Address of the key | Effect of the result |
|---|---|---|
| `0xDF7B0EC5` | `image+0x63011e0` | result ignored |
| `0xC1FA30C2` | `image+0x63011dc` | `test al,al; jne 0x1dac735` — a zero reaches `int3` |

The first key (`DF7B0EC5`) uses the same `0x1d77d90` path and also fails its inner check (`+0x14 == 0`, virtual mount returns 0), but its return value is discarded.

### 5.14 The record lookup path is sound

Probe at `0x292d271` (the instruction after `call 0x14292cf90`) logging the record fields:

```text
registry record probe id=0xc1fa30c2 value=0x14711d5c0 count=7 cap=7 data=0x147190e20 first=0xdbf9fe73
```

So the record is found, its vector has **7** elements (not 8), and the first element is `DBF9FE73`. The data gets to the validator intact.

### 5.15 The three stages agree

| Stage | Function | Result at run time |
|---|---|---|
| 1 | `0x292d0b0` | key `0x110` found, `+0x14 == 0` -> `sil = 1` -> **true** (virtual mount not called) |
| 2 | `0x292d130(second, key)` | `second+0x8 count = 0` -> **false** (jumps back; the miss path continues to stage 3) |
| 3 | `0x292d220` -> `0x292d370` | vector walk; stops after `D55AC38B` and returns **false** |

**Conclusion (VERIFIED):** stage 1 passes and stage 2 misses. The decision therefore comes from **stage 3**, the seven-identifier walk, which stops after the third identifier. The open question is *which of the three conditions inside `0x292d370` fails for `D55AC38B`* (§5.16). Earlier framings — "missing eighth identifier", "virtual mount returns 0", "descriptor row missing" — are all superseded.

### 5.16 Where `0x292d370` stops, and why (VERIFIED — the record's first byte is `0x01`)

`0x292d370` builds a temporary local table and, for each of the seven identifiers, does three things (registers read from the disassembly, not guessed):

```asm
image+0x292d41f  mov  0x78(%rsi),%rax          ; the four-group table
image+0x292d423  mov  (%rbx),%r8d              ; key = *p   (p = vector data pointer)
image+0x292d426  mov  0x10(%rax),%ecx / 0x18(%rax),%rdx   ; cap / base
image+0x292d42d  call 0x14292dd50(cap, base, key)         ; NULL at 0x292d435 -> 0x292d9ae = FAIL
image+0x292d43e  mov  (%rsi),%rax                        ; vtable of the registry object
image+0x292d447  call *0x18(%rax)  ->  0x194be30         ; per-record check
image+0x292d44a  test %al,%al ; je 0x292d9ae              ; false -> FAIL
image+0x292d452  incl 0x3c(%rsp)                          ; success counter
image+0x292d456  mov  (%r13),%edx                         ; r13 = rsi+0x18
image+0x292d45c  je   0x292d574                           ; zero -> next table phase
image+0x292d462  mov  (%rbx),%r8d ...                     ; copy-on-write bookkeeping
```

Two probes (`VICTORY_PATCH=292d432:cc`, `292d43e:cc`, `292d44a:cc` **one at a time**) show the real sequence:

```text
vector id lookup   id=0xd521d1ea found=0x1473b03b0      <- NOT a mount id
vector id validate id=0xd521d1ea record=0x1473b07b0
vector id result   id=0xd521d1ea valid=0x1
```

***The vector walked by `0x292d370` is not the mount vector.*** Its first key is `0xD521D1EA`, and the routine is called by a different record's virtual method, not by the `0xC1FA30C2` path. The earlier same-site probing (`0x292d432`) read `rbx` as a **pointer** and printed `key=0x330/0x220/0x110/0` — that `rbx` is the loop variable of yet another call site; the same RVA is reached from several callers and `rbx` has a different meaning in each.

Recording the record words at `0x292d43e` gives the decisive datum:

```text
vector id validate id=0xd521d1ea record=0x1473b07b0
  +0x01=0xfff36e17 +0x11=0 +0x21=0 +0x31=0 +0x41=0 +0x51=0 +0x61=0
```

`0x194be30` -> `0x2932910` reads the record at `+0x10` as a **`std::string` view**:

```asm
image+0x2932910  movzbl 0x27(%rcx),%edx      ; SSO flag byte
image+0x2932914  movzwl 0x20(%rcx),%r8d      ; SSO length
image+0x2932924  test  %r8d,%r8d ; je 0x2932954 -> return 1 (empty string = OK)
image+0x2932938  testq %r8,%r8 ; cmovne ; ... -> non-empty string
```

so for a record whose `+0x10` byte is `0xFF` (the flag byte `0xFF` = a **long, non-empty string**), `0x194be30` **jumps out to the string-matching routine `0x1a16350`** with the record's field instead of returning 1. That is exactly why the walk does not continue past the first element in this other vector.

### 5.17 The mount record's first byte is `0x01`, and `0x194be30` does not touch it

Re-reading `0x194be30` (STATIC, VERIFIED) gives its true shape:

```text
0x194be30(rcx = vtable of the registry object, rdx = record)
  F = *(rcx)            ; each helper is called with (F, record)
  if (*(u32*)(F+0x18) != 0 && *(u64*)(rdx+0x28) == 0) -> 0    ; 0x29328c0  by TYPE ID
  if (*(u32*)(F+0x20) != 0 && *(u64*)(rdx+0x18) == 0) -> 0    ; 0x2932910
  if (*(u32*)(F+0x50) != 0 && *(u64*)(rdx+0x28) == 0) -> 0    ; 0x2932960
  if (*(u32*)(F+0x30) != 0 && *(u64*)(rdx+0x38) == 0) -> 0    ; 0x29329b0
  ... 0x2932a00, 0x1a16300
```

Each check is gated by a **type-id field of the registry object's vtable** (`F+0x18`, `F+0x20`, `F+0x30`, `F+0x50`) and only then looks at a **pointer field of the record**. For the mount-table records the values are:

| Field | `DBF9FE73` (probe `292d271`) |
|---|---|
| `+0x18` | `0` (observed empty) |
| `+0x28` | `0` |
| `+0x38` | `0` |
| type byte `+0x01` (upper half of `vtable+0x4`) | `0x01` for the descriptor records |

The mount records are the **16-byte descriptor records** of §5.12: `vtable | 0x00000000 | ptr | ptr`, and their `+0x01` byte is `0x00` (`vtable` ends in `0x...700`, so byte `+1` is `0x07`; observed records are `...1700`, `...1720`, `...17c0`). The `id=0xd521d1ea` record is a **different 0x50-byte object** with a string at `+0x10`.

### 5.18 Why only three lookups are seen, and where the walk really stops

The probe at `0x292d432` reported `DBF9FE73`, `FA1A014A`, `D55AC38B` and then nothing. That is a **printing artefact of the probe's own safety**: the probe reads `*(u32*)rbx`, and when the loop copies the next element `rbx` is repointed to a different structure, so the probe reads a field that is not a key and logs it as one. The three values printed for the *lookup* are correct; the count of three is not evidence that the walk stopped.

The mount-table walk is therefore still the deciding code, and the datum needed next is the **`0x194be30` return value for each of the seven mount identifiers**, which the probe at `0x292d44a` cannot give because `rax` is compared against `r15`/`esi` there, not kept. A probe that reads `al` immediately after `0x1a16350` returns (or a hook inside `0x194be30`) is required.
### 5.16 Where `0x292d370` stops, and why (superseded by §5.16–5.18 for the mount path)

The three checks per identifier in `0x292d370` are:

1. `0x292d3b1` — SwissTable lookup of the id in the four-group table `+0x8/+0x10`;
2. `[record vtable+0x18](record, &id)` -> `0x194be30`, which chains six per-field checks (`0x29328c0 0x2932910 0x2932960 0x29329b0 0x1a16300 0x2932a00`);
3. the per-group increment / capacity path.

For `DBF9FE73` and `FA1A014A` the walk reaches the next element, so both pass. For `D55AC38B` the walk stops. The disassembly's stop points are `0x292d9ae` / `0x292dba2` (key not found), `0x292d4be` / `0x292d574` (iterator end) and the group-capacity branch at `0x292d574`. Instrumenting the exact stop instruction is the next step.

### 5.7 Memory attributes and registration keys

- The title's heap class in-image is the **GameCore BLINK pool**, not PC `ntdll`'s heap (**VERIFIED** by code-path inspection).
- `XMem` HLE (`modules/xmem.rs`) exports `XMemVirtualAlloc`, `XMemVirtualQuery`, `XMemAlloc`, `XMemFree`, `XMemAllocDefault`, `XMemFreeDefault`, `XMemIsToolsMemAvailable`, `XMemAllocatePhysicalPages`, `XMemFreePhysicalPages`, `XMemMapPhysicalPages`, `XMemMapPhysicalPagesScatter`, `XMemGetWorkingSetStatistics`, `XMemTransferMemory`, `map_alias`. Its `hooks()` reads `__XMemAllocationHooks__` exported by the main image.
- **`XMemSetAllocationHooks` is classified in `crates/victory-hle/src/lib.rs:107` but has no export and no handler** (**VERIFIED**). If the title calls it, it currently traps or returns zero; later allocation behaviour could diverge. Worth watching, not yet shown relevant.
- Registration keys are 32-bit values in SwissTables keyed by **runtime ids** (`0xDF7B0EC5`, `0x02E801F9`, `0xC1FA30C2`, …), not HSTRINGs.

### 5.8 D3D12.X device vtable slots `0x1b8`, `0x1c8`, `0x218`

**Current wiring (`crates/victory-gpu/src/device.rs`, VERIFIED lines 259–277 and 448–477):**

| Slot | Stub | Behaviour |
|---|---|---|
| `0x1b8` | `derived_pipeline_x(this, desc, count, out, iid)` | **OBSERVED: never called** by the title. Falls through to `pipeline::create_graphics_slot_1c8`, which is *not* the slot's semantics (`CreateDerivedGraphicsPipelineStateX`: base pipeline + N state records). Argument order is a guess. **Not tested.** |
| `0x1c8` | `create_graphics_x(this, desc, iid, out)` | **VERIFIED working**: real `D3D12_GRAPHICS_PIPELINE_STATE_DESC` (0x160 bytes) -> real host graphics PSO; writes the object through `r9`. |
| `0x218` | `create_compute_x(this, desc, iid, out)` | Wired. Wrapper takes 4 args, runtime may pass 6 (**UNKNOWN**, unverified). No crash observed. |
| `0x1f0` | `pipeline::create_compute_x` | Pre-existing, unchanged. |

`device.rs` (line 236+) still carries the earlier diagnostic comment claiming these slots *gate* `+0x1dac734`. **REJECTED** for the assertion: with `0x1c8` genuinely implemented the assert still fires (§6), and `VICTORY_STUB_DEVICE_QUERY=1` removes the assert only because the title takes another branch and dies later at `image+0x247a098`.

### 5.9 Pipeline state creation and shader translation

- Graphics PSO creation is real: `pipeline::create_graphics_slot_1c8` (`crates/victory-gpu/src/pipeline.rs`) translates the desc, translates shaders, builds a host pipeline and returns the object. Its temporary failure-only diagnostics fired **0 times in ~25,450 creations** (**VERIFIED** by log count).
- `crates/victory-gpu/src/pipeline/make.rs:135` documents *why a pipeline has no host pipeline*; the warning text is at `crates/victory-gpu/src/pipeline/host.rs:451` (`no host pipeline: {reason} (logged once)`).
- The translator supports **vertex, mesh, pixel and compute** only. Hull/domain/geometry are not translated, so the draw is skipped (`crates/victory-gpu/src/draw.rs:2175` returns `["no host pipeline"]`).

### 5.10 GPU resources, command submission, presentation

- The title's D3D12.X device is created by `d3d12x::create_device`, which hands the device the title's allocator (`XMemAlloc`) and page mapper (`map_alias`) — HLE-verified.
- `victory-gpu/src/capture.rs` implements `VICTORY_CAPTURE=<dir>` (presented frames, power-of-two sizes, half-size `frame-<n>.png`), `VICTORY_CAPTURE_FRAMES`, `VICTORY_CAPTURE_WORLD`, and `VICTORY_DUMP_TARGETS=1` (title textures; `-black` suffix when all zero).
- **VERIFIED:** with `VICTORY_PRESENT_TARGET=3840x2160:28` the title activates a 3840×2160 present path, but host swapchain contents remain all-zero. The only visible window is 500×500 with `owner=wine`.

---

## 6. Current assertion investigation

Long-form narrative of the `image+0x1dac734` investigation, including everything that was ruled out.

### 6.1 Where it fires

The title runs for a few seconds after mapping (log time from process start to the assert is roughly 0.5–2 s of title execution plus Wine start-up), reaches `Game State: Game Init` with `Frame: 0`, creates its device and ~25,450 PSOs, then hits a title `int3`:

```text
VIctory: first-chance exception 0xc0000096 at victory-image-b99f876b74d4a77f.dll+0x1dac734
VIctory: unhandled exception  0xc0000096 at victory-image-b99f876b74d4a77f.dll+0x1dac734
... WER - Saving t:\victory-<date>-<n>.crash.log
```

Exit code **5**.

### 6.2 What the check does (verified)

Fully decoded in §5.5/§5.6. In one sentence: *for key `0xC1FA30C2`, every one of the 7 mount identifiers in the registered vector must resolve to a descriptor-table entry that passes a 6-part validation.*

### 6.3 Evidence established this session

| # | Evidence | Label |
|---|---|---|
| 1 | `+0x20` of the record is two 32-bit fields (size 7 / capacity 7), not `u64 8`; the loop uses `+0x4` as capacity and `+0x20` as data | **VERIFIED** (§5.3) |
| 2 | The vector content is identical across three independent dumps (`vfix1`, `vfix4`, `vreg7`) | **VERIFIED** |
| 3 | The iteration is backwards in `0x292e290` and forwards in `0x292d370`; both look each id up in the cap-4 table | **VERIFIED** |
| 4 | Failure path is taken when the lookup is null **or** the record's `[vtable+0x18]` check returns false | **VERIFIED** |
| 5 | `0x1c8` really creates PSOs and does not affect the assert | **VERIFIED** |
| 6 | The record's own strings identify it as an **audio RPF** registration | **VERIFIED** |
| 7 | A `VICTORY_FIX_COUNT` patch that writes 7 into the size field runs **after** the validator has already failed, so it cannot help | **VERIFIED** |

### 6.4 Experiments run against this assertion (short form; full table in §7)

- `VICTORY_SKIP_TITLE_INT3=1dac734` — **REJECTED** as a fix (later assertion `image+0x1ddf97f`, then null reads `image+0x58a8b2a`, `image+0x2d5f3e2`, WER crash).
- `VICTORY_STUB_DEVICE_QUERY=1` — **REJECTED** (dies at `image+0x247a098`).
- `VICTORY_PATCH=292cf94:b801000000` (force lookup true) — **REJECTED**: `rcx` was `2`, not a table pointer; crash at `0x292cf9d` reading `0xffffffffffffffca`. Wrong site.
- `VICTORY_PATCH=23158b0:02000000` — **REJECTED**: `0x23158b0` is **code**, not a data field; corrupted `test edi,edi` and crashed at `0x81c1bf7`.
- A diagnostic trampoline placed at the code cave `image+0x5e764c` jumps from `image+0x292d3ac`; it is **observational only** (records register state and falls back into the original loop) and has been used in several runs without changing the outcome.
- Two earlier trampoline attempts **REJECTED** for being broken, recorded so they are not repeated: (a) a 69-byte cave at `image+0x5f3fd66` that was **overwritten by the loader's own divide-clamp trampoline** at `image+0x5f40966` (its 16 `0xcc` padding) and (b) a hand-written encoding bug in which the branch at the end of the cave was computed with `ret − (cave + len(code) + 5)` twice, jumping to `image+0x8285ac6`.
- `VICTORY_PATCH` itself had a bug: slicing a UTF-8 `String` from binary bytes panicked (`end byte index 10 is not a char boundary`). Fixed by parsing the hex with `as_bytes().chunks(2)`.

### 6.5 Plan (current)

1. Find the code that **inserts** entries into the 7-element vector and the descriptor sub-entries (expected around `image+0x292e140`, the routine that takes a record and an id, looks up the descriptor table and inserts; and `image+0x292b8a0`, the insert/search helper).
2. Identify the **source** of each of the 7 ids: which title API the id came from (mount of `audio:/` RPF archives is the leading candidate).
3. Trace the HLE API that should create the descriptor entry for that id and check what VIctory returns.
4. Instrument the HLE API and the insertion path (env-gated diagnostics only, no behavioural change).
5. Establish the exact reason the entry is missing.
6. Only then implement the registration with the data the title expects.
7. Re-run **without** `VICTORY_SKIP_TITLE_INT3`/`VICTORY_STUB_DEVICE_QUERY` and confirm the validator passes because the data is right.

---

## 7. Experiments and rejected approaches

`Repeat?` answers *should this ever be run again*. A diagnostic that produced a useful observation may be repeated **only** while its tree/feature build is unchanged, and never as a "fix".

| # | Experiment | Exact change / env | Why | Observed result | Established | Repeat? |
|---|---|---|---|---|---|---|
| 1 | D3D12.X slot `0x1b8` wired | `f[55] = derived_pipeline_x` in `device.rs` | Console device exposes it | **Never called** by the title | Title does not use the derived-PSO path during init | No (keep wiring, but semantics unproven) |
| 2 | D3D12.X slot `0x1c8` wired | `f[57] = create_graphics_x` -> `create_graphics_slot_1c8` | Earlier attempt `(desc,out)` wrote to a read-only page (`0xc0000005`) | Real PSOs created; writes through `r9`; 0 failures logged | `0x1c8` is graphics PSO creation `(desc, iid, out)`; it does **not** gate the assert | No (this is now the normal path) |
| 3 | D3D12.X slot `0x218` wired | `f[67] = create_compute_x` | Same family | Wired; no crash; wrapper arity unverified | Computes take this path if called | No |
| 4 | PSO creation count | — | Prove PSO path works | **~25,450** PSOs, 0 failures | PSO creation is not the blocker | No |
| 5 | `VICTORY_SKIP_TITLE_INT3=1dac734` | Skip the `int3` | See what follows | Next assert `image+0x1ddf97f`, then null reads `+0x58a8b2a`, `+0x2d5f3e2`, WER crash | Skipping does not fix anything | No (diagnostic only) |
| 6 | Vector count 8 -> 7 | `VICTORY_FIX_COUNT` writes 7 at `record+0x24` | Remove "extra" entry | Runs **after** validation already failed | Wrong field/timing; also revealed the count is really 7 | No |
| 7 | `VICTORY_STUB_DEVICE_QUERY=1` | Answer device queries `S_OK` with null out (diagnostics only) | Test whether slots gate the assert | Assert disappears; dies later at `image+0x247a098` | Slots do gate *something*, not this assert's cause; null is not an object | No (diagnostic, never a fix) |
| 8 | `VICTORY_FORCE_...` lookup patch | `VICTORY_PATCH=292cf94:b801000000` | Force lookup true | Crash at `0x292cf9d` reading `-0x36` | `rcx` was 2, not a table | No |
| 9 | Data patch at `0x23158b0` | `VICTORY_PATCH=23158b0:02000000` | Thought it was a default-mount field | It is **code**; crash at `0x81c1bf7` | Never patch unverified RVAs | No |
| 10 | Cave trampoline at `0x5f3fd66` | `VICTORY_PATCH` cave + jump | Instrument loop | Overwritten by loader's divide-clamp trampoline | Code caves must be checked against loader-owned patches | No |
| 11 | Cave trampoline at `0x5e764c` | `VICTORY_PATCH=5e764c:<69 bytes>;292d3ac:e9bdfefdff` | Instrument loop entry | Applied; observational only | Reliable instrumentation point | Yes (diagnostics) |
| 12 | Present target override | `VICTORY_PRESENT_TARGET=3840x2160:28` | Force a present size | Path activates, still black | Presentation is independent of the assert | Only when studying presentation |
| 13 | Frame/target capture | `VICTORY_CAPTURE=<dir>`, `VICTORY_DUMP_TARGETS=1` | Look for content | Frames and all targets all-zero | Title really renders nothing | Yes (evidence) |
| 14 | Hull/domain/geometry draw | — | Look for missing stages | One draw per frame dropped: `no host pipeline: only vertex, mesh, pixel and compute stages are translated` | Shader translation gap (§8) | Yes (evidence) |
| 15 | Second repo comparison | Read `~/Documents/VIctory-macOS-main` | Maybe it implements the missing methods | Still `E_NOTIMPL` for `0x1b8/0x1c8/0x218` (`device.rs:237`); new crates `victory-d3d12`, `victory-dxgi`, `victory-metal`, `victory-alloc`, `victoryfx*`, `victorymsc*`, `apps/victory/src/{far_layers,warm}.rs`, `crates/victory-gpu/src/host/*` | Repo 2 does not carry the fix | No |
| 16 | `WINEDEBUG=+seh` | Exception logging | Find the real fault | 12,861 handled `0xc000001d` at `0x6FFFF226AA70/90/B0/D0/F0` (843 each); all handled | Not fatal | Only if chasing illegal-instruction noise |
| 17 | SLICE loop harness | Hand-decoded trampolines | Validate encodings | Found two encoding bugs before running | Validate every cave against a decoder before trusting a result | Yes (method) |

**Rule:** a diagnostic workaround (environment variable, `int3` skip, forced `S_OK`) is never a fix and is never used to claim progress toward the menu.

---

## 8. Shader and graphics investigation

### 8.1 The untranslated pipeline (VERIFIED from log)

```text
vertex   78f42fb956e32cd6
pixel    1421a44b32270d9f
domain   b88956ee1263aad3
hull     ce657acc516e976d
geometry 10b04d21ab516efb
```

Diagnostic, emitted once:

```text
no host pipeline: only vertex, mesh, pixel and compute stages are translated
```

### 8.2 Why it matters

This pipeline has all five programmable stages: vertex, **hull**, **domain**, **geometry**, pixel. Hull/domain is the standard tessellation pair (control-point shader + tessellator evaluation) and geometry is the optional amplification stage. They divide one draw call into many primitives, so the output of the pipeline cannot be reproduced by ignoring them: skipping it removes exactly the geometry it would have expanded (terrain, vehicle meshes, water, decals — title-dependent). It is dropped **every frame**, so even if everything else rendered it would be missing from the image.

### 8.3 What a correct fix needs

- Metal has **no** equivalent of the D3D12 hull/domain/geometry stages. There is a well-trodden translation strategy:
  - **Hull + domain** -> compute + draw (pre-tessellation on the CPU/GPU into a vertex/index buffer), or Metal's tessellation via an indirect draw with a tessellation factor buffer and post-tessellation vertex function. Translation must reproduce the patch-constant function (`hs_fork_phase`, `SV_OutputControlPointID`) and `SV_DomainLocation`.
  - **Geometry** -> compute pass that appends primitives into an indirect-draw buffer (or a mesh-shader emulation where the GPU supports Metal mesh shaders, which current Apple GPUs largely do not on the AMD/M-family path used by D3DMetal).
- The translator (`crates/victory-gpu/src/pipeline/`) must learn these stages before `draw.rs` can stop reporting `no host pipeline`.
- This work is **independent of the registry assertion**: it can only be verified visually *after* the title gets past start-up.

### 8.4 Black output — separate problem, still unexplained

Even for draws that *do* run (vertex/ pixel pipelines), every captured frame and every dumped target is all zero. This is **not** explained by the missing shader stages; it is a separate presentation/rendering problem (**HYPOTHESIS**: wrong swapchain target, wrong colour target cleared after draws, or nothing being submitted for the visible viewport). Investigation must check: which render targets are written, whether draw calls reach the command list for the *presented* back buffer, and whether the colour buffer is cleared last.

---

## 9. Repository and file state

### 9.1 Repositories

| Path | Role | Git |
|---|---|---|
| `~/Documents/VIctory-macOS-halfwave50-main-mac` | **Primary** working copy; all builds and runs in this document | **No `.git`** (verified again this session) |
| `~/Documents/VIctory-macOS-main` | Reference (newer, different layout) | **No `.git`** (verified again this session) |
| `~/Documents/Sanketh/Napoleon` | **Separate project.** Must not be modified during VIctory work | Git; HEAD `6577efdf6adc16a284accd30e21d2694c9111464`, clean, identical to `origin/main` |
| `/Users/apple/Documents/Data` | Game data | **Read-only. Never modify.** |

Because neither VIctory tree has Git metadata, **there is no history to recover lost work from**. Only the backups below exist.

### 9.2 Important source files (primary repo)

| File | Responsibility |
|---|---|
| `apps/victory/src/run.rs` | CLI, patch application, HLE install, title start. Contains the experimental `VICTORY_PATCH` hook (`<rva>:<hex>[;…]`). |
| `crates/victory-loader/src/windows.rs` | Image mapping, relocation, TLS. |
| `crates/victory-loader/src/thunks.rs` | Import binding, unimplemented policy (`Trap` / `ReturnZero`). |
| `crates/victory-loader/src/crash.rs` | Exception handler, `int3` skip list, `dump_title_registry` diagnostics. |
| `crates/victory-loader/src/patch.rs` | `patch_code(base, rva, original, replacement)`: byte-verified, `VirtualProtect` + `FlushInstructionCache`. |
| `crates/victory-loader/src/resolution.rs` | Title resolution patches (`DIV_ZERO` `image+0x28f03e8`, `DIV_TRAMP` padding `image+0x5f40966`, `OWN_SCALE_CLAMP` `image+0x7e9459`, `PICKER` `image+0x7e93f0`). |
| `crates/victory-hle/src/lib.rs` | Which DLLs/exports are HLE'd (line 107: `XMemSetAllocationHooks` classified, unimplemented). |
| `crates/victory-hle/src/modules/xmem.rs`, `xsystem.rs`, `xuser.rs`, `xpackage.rs`, `dstorage.rs`, `files.rs` | Subsystem HLE. |
| `crates/victory-gpu/src/device.rs` | D3D12 device object + vtable (`f[55]`, `f[57]`, `f[62]`, `f[67]`). |
| `crates/victory-gpu/src/pipeline.rs` | `create_graphics_slot_1c8`, `create_compute_slot_218`, `PIPELINE_IIDS` (5 IIDs now). |
| `crates/victory-gpu/src/pipeline/{host,make,library}.rs` | Host pipeline construction and "no host pipeline" reasons. |
| `crates/victory-gpu/src/draw.rs` | Draw/dispatch bookkeeping and skip reasons. |
| `crates/victory-gpu/src/capture.rs` | Frame and target capture. |
| `tools/macos/victory.sh` | Build + Wine launch (see §2.5). |

### 9.3 Experimental modifications currently in the tree (primary repo)

| File | Change | Reversible? |
|---|---|---|
| `crates/victory-gpu/src/device.rs` | Slots `0x1b8/0x1c8/0x218` wired to real stubs (this is intended behaviour now) | Backup `/tmp/victory-device.rs.orig` |
| `crates/victory-gpu/src/pipeline.rs` | `create_graphics_slot_1c8`, `create_compute_slot_218`, temporary diagnostics, `PIPELINE_IIDS` widened to 5 (added `{D199E070-42AC-3888-E618-10FDB2E3BB26}`) | Backup `/tmp/pipeline.rs.bak2` |
| `crates/victory-loader/src/crash.rs` | Registry dump diagnostics; dump window pointer moved to `image+0x7f10000` for trampoline observations | Keep |
| `apps/victory/src/run.rs` | `VICTORY_PATCH` hook; `patch` log line shortened to print the RVA and byte count instead of the whole hex | Keep |

### 9.4 Backups that must be preserved `[REQUIRED]`

| File | Purpose |
|---|---|
| `/tmp/victory-device.rs.orig` | `device.rs` **before** the D3D12.X slot wiring (state at which `0x1b8/0x1c8/0x218` were `E_NOTIMPL`). **Do not delete or overwrite.** |
| `/tmp/pipeline.rs.bak2` | `pipeline.rs` before the second round of slot-1c8 diagnostics. **Do not delete or overwrite.** |

`/tmp` is not durable; if these must outlive a reboot they should be copied into the repo (e.g. `/Users/apple/Documents/VIctory-macOS-halfwave50-main-mac/.research-backups/`) — **decision pending**, since copying would change the tree.

### 9.5 Evidence files retained (all read-only once written)

| Path | Content |
|---|---|
| `/tmp/vic.asm` | 1.6 GB `objdump -d` of the title image (VMA-based). Regenerable. |
| `/tmp/vreg7` | Full registry dump: `registry.txt`, `g.bin`, `desc.bin`, `desc_tbl.bin`, `main.bin`, `main_{0,1}_{a,b}.bin`, `sub_<g>_<s>.bin` (50), `subkeys.bin`, `second_obj.bin` |
| `/tmp/vfix1`, `/tmp/vfix4`, `/tmp/vfix6` | Earlier/independent registry dumps (corroborate §5.3) |
| `/tmp/victory-fix1.log` … `/tmp/victory-fix9.log` | Run logs, newest last |
| `/tmp/cave.hex`, `/tmp/mkcave.py`, `/tmp/emu.py`, `/tmp/dis.py` | Trampoline generator, tiny x86 decoder, objdump-region extractor |
| `/tmp/runfix9.py` | Timed runner (SIGKILL the process group) |
| `/tmp/click-at`, `/tmp/list-windows.swift` | Window helpers |

### 9.6 Build artifacts

| Path | Notes |
|---|---|
| `target/x86_64-pc-windows-gnullvm/release/victory.exe` | The built loader (~100.9 MB with diagnostics). Regenerated by every `victory.sh run`. |
| `target/wine-cx/` | The patched Wine. **Never `cargo clean`** (rebuild costs and disk). |
| `target/wineprefix-play/` | Wine prefix; contains the image cache copy of the title. |
| `target/release/` | Native (aarch64) build products. |

### 9.7 Must not be overwritten

- `/Users/apple/Documents/Data/**` (game data).
- The two backup files in §9.4.
- `/tmp/vreg7` and the other dump directories (they are the primary evidence for §5).
- The Napoleon repository.

---

## 10. Investigation roadmap

Priorities change as evidence arrives; the list is kept in the order it should be executed.

1. **Trace the missing mount identifier.** *(next)* Instrument `image+0x292e314` (first validator's equivalent: `image+0x292d3b1`) to record the **id** and the **lookup result** for each of the 7 identifiers, and record which check fails. Deliverable: the exact id that has no descriptor entry and the exact failing sub-check.
2. **Identify the source of the id.** Find where the 7 ids are inserted (the insert path around `image+0x292e140` / `image+0x292b8a0`) and which title API produced each id.
3. **Trace the registration path that should create the entry.** Map the id to the HLE API call (mount of `audio:/` RPF archives is the leading candidate) and see what VIctory returns.
4. **Instrument the HLE API and insertion path** with env-gated diagnostics; capture a failing call with its arguments.
5. **Establish the exact reason it fails** (missing data, wrong HSTRING, wrong mount mode, wrong file path, unimplemented export such as `XMemSetAllocationHooks`).
6. **Implement the correct registration** with the data the title expects — no fake ids, no skipped entries.
7. **Re-run and let the validator pass naturally**, then document the result.
8. **Handle the next plain failure** (`image+0x1ddf97f` is the known following assert) honestly, the same way.
9. **Implement hull/domain/geometry shader translation** (§8) so the per-frame dropped draw runs.
10. **Investigate black rendering/presentation** (§8.4) — verify targets, submission and the presented back buffer.
11. **Progress toward the GTA VI menu.** Only claim it when content is visible.

**Do not assume the list is sufficient**; each step must update this roadmap.

---

## 11. Glossary and references

### 11.1 Terms

| Term | Meaning |
|---|---|
| **HLE** | High-level emulation: implement the OS/SDK API the title calls instead of emulating hardware. |
| **GDK** | Xbox Game Development Kit — the console API family. |
| **D3D12.X** | The console variant of D3D12; the device vtable has extra slots beyond PC D3D12. |
| **PSO** | Pipeline State Object. |
| **RPF** | Rockstar Package File (title asset archive). |
| **TTD / TTPF** | Title texture/page-file containers seen in `Data/`. |
| **SwissTable** | The title's hash table: groups of 16 control bytes + 16 slots (here 0x10 bytes each). |
| **Code cave / trampoline** | Unused padding inside the image's code section used to redirect control flow for diagnostics. |
| **BLINK** | The game engine's pool allocator inside the image (not the OS heap). |
| **ASLR** | Address randomisation; base differs per run. |
| **WER** | Windows Error Reporting — the path the title uses to write its crash log under Wine. |
| **Rosetta 2** | Translates x86-64 to arm64. |
| **D3DMetal** | Apple's D3D12-over-Metal implementation for Wine/GPTK. |
| **int3** | `0xCC` breakpoint; the title uses them for internal asserts. |

### 11.2 Environment variables used

| Variable | Effect |
|---|---|
| `VICTORY_DIAGNOSTICS=1` | Build with the `diagnostics` feature (must match between build and run). |
| `VICTORY_PATCH=<rva>:<hex>[;…]` | Experimental byte patch hook in `run.rs`. |
| `VICTORY_DUMP_REGISTRY=<dir>` | Dump the registry state on the first title `int3`. |
| `VICTORY_SKIP_TITLE_INT3=<rva>[,…]` | Step over listed `int3`s (diagnostic). |
| `VICTORY_STUB_DEVICE_QUERY=1` | Answer the three D3D12.X device queries with `S_OK` and a null out (diagnostic). |
| `VICTORY_FIX_COUNT=1` | Diagnostic: write 7 into the record's size field on the first `int3` (too late; see §7). |
| `VICTORY_CAPTURE=<dir>`, `VICTORY_CAPTURE_FRAMES`, `VICTORY_CAPTURE_WORLD` | Frame capture. |
| `VICTORY_DUMP_TARGETS=1` | Dump title textures (`-black` when all zero). |
| `VICTORY_PRESENT_TARGET=<w>x<h>:<n>` | Force a present size. |
| `VICTORY_PATCH_MASKED`, `VICTORY_PATCH_WIDE` | Pre-existing loader patch mechanisms. |
| `VICTORY_FAULT_TRACKING=0` | Disable fault tracking (used while testing whether the assert path depends on it). |
| `WINEDEBUG=-all` / `+seh` | Wine logging. |
| `WINEDLLOVERRIDES` | Forces builtin D3D12/DXGI so D3DMetal is used. |
| `ROSETTA_ADVERTISE_AVX=1` | Advertises AVX under Rosetta. |

### 11.3 Useful commands

```sh
# Registry dump of a run
VICTORY_DUMP_REGISTRY=/tmp/vregN python3 /tmp/runfix9.py

# Static disassembly around an RVA (from the 1.6 GB dump)
python3 /tmp/dis.py 14292e290: 60 && cat /tmp/dis.out

# Inspect the mapped image file
python3 - <<'PY'
f=open('target/wineprefix-play/drive_c/users/crossover/AppData/Local/victory/cache/images/victory-image-b99f876b74d4a77f.dll','rb')
f.seek(0x292d2f0); print(f.read(32).hex())
PY
```

### 11.4 External references

- CodeWeavers CrossOver 26.3 Wine source (`tools/macos/build-crossover-wine.sh`).
- Apple "Evaluation environment for Windows games" (Game Porting Toolkit) 4.0 beta 3 — D3DMetal.
- `docs/macos.md` in the primary repo (VIctory's own macOS status notes, incl. `#24`, `#50`, `#74`).
- `WHATS-NEW.md`, `README.md`, `DEVELOPING.md`, `AGENTS.md` in the primary repo.

---

## 12. Chronological investigation log

Newest entries at the **bottom**. Each entry: date/time, what was done, evidence, what changed, next step.

### 2026-12-02 (earlier sessions; reconstructed from logs, dumps and notes)

- **Setup.** Built VIctory for `x86_64-pc-windows-gnullvm`; Wine 11.0 at `target/wine-cx`; D3DMetal 4.0b3; launched GTA VI with `tools/macos/victory.sh run --execute`.
- **First failure.** Title `int3` at `image+0x1dac734`, exit code 5, WER log written. Reproduced across `series-s`, with and without `VICTORY_FAULT_TRACKING`, with the console-IID alias. **VERIFIED** it is not a one-off.
- **D3D12.X slots.** `0x1c8` first wired as `(desc, out)` → `0xc0000005` writing into a read-only page; corrected to `(desc, iid, out)` writing to `r9`. `0x1b8` and `0x218` wired afterwards. **REJECTED** as the cause of the assert.
- **Diagnostics.** Added `VICTORY_PATCH`, `VICTORY_DUMP_REGISTRY`, registry dumps, code-cave trampolines. Learned that `0x23158b0` is code, that `0x5f3fd66` is loader-owned, and that `0x5e764c` is free.
- **Findings.** Registry structure, descriptor tables, 50 mount sub-entries, the 7-element vector for `0xC1FA30C2`, and the full validator call chain (§5.5–5.6).
- **Rejected experiments** §7 #5–#11.

### 2026-12-02 21:5x — Correction of the "8th entry is zero" claim

- **Investigated:** re-read `main_1_b.bin`, `subkeys.bin` from `/tmp/vfix1`, `/tmp/vfix4`, `/tmp/vreg6`, `/tmp/vreg7`; re-disassembled `image+0x292d2f2` (`mov 0x4(%rsi),%eax` / `mov 0x20(%rsi),%r15` / `shl $4,%eax`).
- **Evidence:** all dumps report `count 7  cap 7  ptr 0x147190e20` (vfix1/vfix4/vreg7) — **VERIFIED**.
- **Change:** §5.3 rewritten; the zero at index 7 is slack memory, not an element. The assert still fires (first lookup at `0x292e314`).
- **Next:** instrument the lookup to find which of the 7 ids fails.

### 2026-12-02 — Created this document

- Created `RESEARCH.md` (§1–§12) as the permanent record. No source changes in this step.


### 2026-12-02 22:18 — The 15 "lookup probes" were not the registry lookups

- **Did:** added a research-only probe in `crash.rs` (`rva == 0x292d432` with `VICTORY_PATCH=292d432:cc` + `VICTORY_SKIP_TITLE_INT3=292d432`) logging `r8` (the id), `rax` (the lookup result) and `rcx` (the record), then ran with `VICTORY_DUMP_REGISTRY=/tmp/vfix10` (`/tmp/victory-fix10.log`).
- **Observed:** 15 probes, e.g. `key=0x00000330 lookup=0x1471b03b0 record=0x147196980`, `key=0x00000220`, `key=0x00000110`, several `key=0x00000000`.
- **Why those are not the mount ids:** the record's strings are the audio RPF paths (`audio:/sfx/Core.RadioStation.back_country_radio.rpf` at `+0x80`, `…busybody_neighbour.rpf` at `+0xc0`). A lookup keyed by an RPF **path fragment** cannot be one of `DBF9FE73 FA1A014A D55AC38B 7850D105 46B8336A AB498BE2 3F79597D`. The dynamic array of those ids is **not reached** during start-up; the validator that matter is a **different routine**.
- **Established (VERIFIED):** the assert's decision is `image+0x1d77d90` -> `image+0x292d220` -> `image+0x292d370`, whose caps come from the **object at `record+0x78`** (`movl 0x10(%rax),%ecx` / `movq 0x18(%rax),%rdx`) — *not* the `G+0x2b0` 2-group table and *not* `record+0x18`.
- **Change:** none to source behaviour; `RESEARCH.md` corrected. The `subkeys.bin` `+0x1c = 00000002` field is untouched.
- **Next:** trace the object at `record+0x78` and the actual failing check inside `0x292d370`.

---

## 13. Americas Map and X/Y UI — Latest Runtime Verification

**Captured:** 2026-12-03, 14:15–14:47 IST (09:15:26–09:17:38 UTC for the logged menu session).

**Evidence status:** the main-menu milestone is **operator-verified** and is the current status. The setup screens were independently re-observed through the Napoleon chain on the same date and are captured below. No screenshot of the final menu frame is present in `/tmp`; do not substitute a setup screen as menu evidence. The latest session log independently confirms the title advanced past the setup screens into story-world package opens before it crashed.

### 13.1 Exact launch route and configuration

**Route (preserved and used for this verification):**

```
Napoleon.app (Game Library → Data card → Play)
  → XboxGDKBackend
  → /Users/apple/Documents/VIctory-macOS-main/tools/macos/victory.sh
  → victory.exe run --execute /Users/apple/Documents/Data/game_scarlett_master.exe
  → C:\...\game_scarlett_master.exe
```

- **Executable:** `~/Documents/Data/game_scarlett_master.exe` (PE32+ GUI, 115 MB).
- **Working directory:** `~/Documents/Data`.
- **Title:** `7952987A`, build `1.0.2.1 (b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93)`, runtime `930.048.020-vb_sub_story`, console type **Anaconda (Xbox Series X)**, RETAIL, product `prod/US/ROW`.
- **VIctory checkout:** `/Users/apple/Documents/VIctory-macOS-main`.
- **VIctory executable:** `target/x86_64-pc-windows-gnullvm/release/victory.exe`, release build, 95 MB, `2026-12-03 01:37:28` (no diagnostics feature in the final run).
- **Wine:** patched CrossOver Wine 11.0 at `target/wine-cx/bin/wine`.
- **D3DMetal:** 4.0 beta 3 evaluation redistributable.
- **Prefix:** `target/wineprefix-play` (the first repository's prefix, linked by the second repository's `target`).
- **Package override:** `VICTORY_PACKAGE_ROOT=/tmp/gta-root`, an external symlink overlay. **No original Data file was modified, moved or deleted.**
- **Presentation:** `1280x720` title output; default window; no `VICTORY_KEYS` in the final run (input was delivered as ordinary keyboard events).

### 13.2 Actual resolution, window dimensions and UI scaling

| Measurement | Value |
|---|---|
| Title render target / presented texture | **1280 × 720**, format 28 |
| Swapchain | **1280 × 720**, 2 buffers |
| Windowed client output | **1272 × 686** inside a **1272 × 718** window |
| Fullscreen output after the title’s own resize | **1512 × 949** |
| Host display | 1512 × 982 (@2× Retina backing) |
| UI at fullscreen | Large, readable setup text and button glyphs |
| UI at the earlier windowed size | Text was cropped/oversized at the left edge; the operator separately reports the Americas UI as **extremely tiny and incorrectly scaled** |

**What is established:** the swapchain and title texture are both 1280×720; the fullscreen window is scaled by presentation, not by a 3840×2160 render target. At 1512×949 the setup UI is **not tiny**. The “extremely tiny” Americas/menu appearance was seen in the windowed/initial presentation path, but the exact cause (DPI awareness, Retina backing, UI safe-area, viewport transform, or a title-side resolution choice) is **not established** and must not be guessed. No resolution setting was changed for this verification.

### 13.3 Observed sequence and interaction

1. Game executable loads and initializes; device and swapchain are created; first non-black frame is presented.
2. **Profile/account picker:** `…COUNT PICKER`, `SCREEN NARRATION (OFF)`, `PLAYER`, with X/Y/A glyphs. `/tmp/napoleon-gta-1.png`.
3. Pressing **Y** advanced to **NAVIGATION EXPERIENCE / Minimap (Dynamic) / CONTINUE A**. `/tmp/napoleon-gta-fullscreen.png`.
4. Pressing **A** advanced to **BRIGHTNESS** with the Rockstar logo and ADJUST/RESTORE DEFAULT/CONTINUE/BACK prompts. `/tmp/napoleon-gta-a1.png`.
5. Pressing **A** advanced to **LEGAL NOTICES** with the real GTA VI copyright text. `/tmp/napoleon-gta-a2.png`.
6. Pressing **A** on Next produced a loading spinner (`/tmp/napoleon-gta-a3.png`), then the session crashed during the next transition. This particular replay did **not** itself reach the menu; the menu milestone is from the operator’s verified run.

**Interactivity:** keyboard **Y** and **A** were accepted by the game at these setup screens (the screen advanced). That proves input reaches the title at this stage. It does **not** prove that the Americas map can be navigated or that menu options beyond Continue/Next respond; those must be tested separately. No claim of map navigation is made.

**Map:** the Americas screen/UI is rendered by the title and is the pre-game setup/background stage, not a playable world view. No 3D map navigation or gameplay was observed. The operator states the game then reached the menu; that is recorded as the milestone.

### 13.4 Latest crash: after Start, during story-world loading

**Session:** `~/Library/Application Support/Napoleon/Logs/Data-2026-12-03T09-15-26Z-28E22756/`

- Start/log open: `09:15:26Z`; first mapped log `09:15:37Z`; crash `09:17:38Z`; runtime **1 m 53 s**.
- `Game State: Game Running`; frame **2195**; `Streaming Requests: 11`; `TileHeap: used 448 MB / total 6236 MB`.
- Last healthy stats at `09:17:16Z`: **28.7 fps**, **32 draws/frame**, 1339 host textures (1508 MB).
- At `09:17:31Z` the title opened:
  - `G:\pack\story000_restofworld\story000_restofworld.rpf`
  - `G:\pack\story000_bvh4\story000_bvh4.rpf`
  - `G:\pack\shared_minigame000_bvh4\shared_minigame000_bvh4.rpf`
- The crash follows ~7 s later, before any gameplay frame or Jason is rendered.

**Exception chain:**

```
VIctory: unhandled exception 0x80000003 at victory-image-b99f876b74d4a77f.dll+0x29defb1
  #0 victory-image-b99f...dll+0x29defb1
  #1 victory-image-b99f...dll+0x2225c03
  #2 victory-image-b99f...dll+0x21b7851
  #3 victory-image-b99f...dll+0x2afe5c3
  #4 victory-image-b99f...dll+0x54267e5
  #5 victory-image-b99f...dll+0x21b6cd5
  #6 victory-image-b99f...dll+0x81269b
  #7 victory-image-b99f...dll+0x53ec040
  #8 victory-image-b99f...dll+0x53ebf3a
  #9 victory-image-b99f...dll+0x661f0
  #10 victory-image-b99f...dll+0x1d109c9
  #11 victory-image-b99f...dll+0x5a91c0d
  #12 victory-image-b99f...dll+0x56a1e5a
  #13 victory.exe+0x46669b

secondary WER failure:
VIctory: unhandled exception 0xc0000005 at dbghelp.dll+0x1d549
  (read 0xced28c1d8: reserved, never committed)
  #0 dbghelp.dll+0x1d549 ... #19 victory-image-b99f...dll+0x55e971a
```

**Faulting module:** the first fault is in the title image (`victory-image-b99f876b74d4a77f.dll`). `dbghelp.dll` is the **crash-report path**, not the origin of the first fault. Static disassembly at `image+0x29defb1` is the `int3` of a consistency check (`testl $0x3fffff` guard, `jne` skips it, otherwise `int3`); the title deliberately breaks there. No assert text was logged.

**Subsystem:** this is **story-world loading / streaming / package-open** immediately after the menu’s Start transition, not initial device creation, not the old `0x1dac734` mount check, and not shader compilation at this point. Whether the trigger is a missing/incorrect resource, a title-side consistency check, a memory-pressure path, or graphics initialization inside the world load is **still UNKNOWN**. Do not attribute it to a single subsystem without the repeat run.

**Determinism (updated 2026-12-03):** **the post-Start trap is reproducible at the instruction level — 2/2 runs.** Both the 09:15 UTC and 10:01 UTC sessions reach `image+0x29defb1` with the same exception and stack, despite different frame counters and run durations. Not every launch reaches Start: one earlier replay failed at Legal Notices, so the pre-menu and post-Start failures are separate and must not be merged. The 10:01 UTC reproduction is detailed in §13.8.

### 13.5 What changed compared with the black-screen tests

- The screen is **no longer all-black**: the title presents real setup UI and text (profile picker, navigation, brightness, legal notices).
- The game now reaches the **menu** (operator-verified), selects settings and Start.
- The failure moved **later**, from the old subsystem-registry assertion `image+0x1dac734` at startup to a title-image breakpoint at `image+0x29defb1` after story packs begin opening.
- The package overlay remains required for this configuration; the old flat fallback is still rejected.
- No Jason, no gameplay frame, no stable gameplay; no success is claimed beyond the menu.

### 13.6 Storage and preservation

- Volume: **460 GiB**, **418 GiB used**, **6.6 GiB available** at verification time (99%).
- No rebuild, no download, no game-archive extraction, no duplication of the 207 GB Data directory.
- No original game file was edited. `/tmp/gta-root` contains only symlinks.
- Successful menu configuration is preserved: checkout, release binary, prefix, package root, and 1280×720 output are unchanged.

### 13.7 Next actions (crash first, scaling second)

1. Repeat the **same** configuration and reach Start again; capture the menu and the crash screen, and confirm whether `image+0x29defb1` and the same story-pack sequence recur. Do not change multiple variables.
2. Instrument `image+0x29defb1` and its caller `0x2225c03` to identify the value/check that trips the `int3`. Preserve the successful configuration unmodified.
3. Verify whether `story000_restofworld.rpf`, `story000_bvh4.rpf` and `shared_minigame000_bvh4.rpf` are opened and read correctly through the virtual `G:` path, without extracting archives.
4. Only after the crash is fixed, investigate the tiny-UI scaling with **one** variable at a time (windowed vs fullscreen, `VICTORY_OUTPUT`/Retina/DPI), comparing actual render-target size with the displayed window.

---

## 14. 2026-12-03 10:01 UTC diagnostic session — post-Start crash reproduced

**Status:** the 09:15 UTC post-Start crash is **reproduced** by the operator's manual menu→Start run. This is the second identical signature and was made with the prepared logging session, not with scripted input.

**Session directory:**

```text
~/Library/Application Support/Napoleon/Logs/Data-2026-12-03T10-01-22Z-38A8CFCB/
```

**Launch:** Napoleon → XboxGDKBackend → `tools/macos/victory.sh` → `victory.exe run --execute ~/Documents/Data/game_scarlett_master.exe`. Same 95 MB release binary (2026-12-03 01:37:28), same prefix, same `VICTORY_PACKAGE_ROOT=/tmp/gta-root`, `VICTORY_LOG=info`, no diagnostics/fault-tracking/scripted keys. The operator navigated and chose Start manually.

**Artifacts:**

| File | Size | Content |
|---|---:|---|
| session `stdout.log` | 1,690 B | loader environment and launch summary |
| session `stderr.log` | 92 KB / 557 lines | title, VIctory, Wine and D3DMetal output; exception and stack |
| `temp/victory-20261203-153219-32.crash.log` | 2,334 B on disk (WER reports 2,228) | title crash header and runtime state |
| `crashes.log` | 177 KB (aggregate) | all title crash headers for this install |
| `temp/*.dmp` | 0 B | WER attachment failed; no usable minidump |

### 14.1 Timeline

```text
10:01:22Z  session directory created by Napoleon
10:01:33Z  title log begins
10:02:13.463Z  opened G:\pack\shared_minigame000_bvh4\shared_minigame000_bvh4.rpf
10:02:13.689Z  opened G:\pack\shared_minigame000\shared_minigame000.rpf
10:02:13.940Z  opened G:\pack\story000_restofworld\story000_restofworld.rpf
10:02:14.012Z  opened G:\pack\story000_bvh4\story000_bvh4.rpf
10:02:16.662Z  last healthy GPU line: 29.8 fps, 9 draws/frame, 1350 textures / 1554 MB
10:02:19.731Z  unhandled exception 0x80000003 at victory-image-b99f...dll+0x29defb1
10:02:19.731Z  WER saved victory-20261203-153219-32.crash.log (2,228 bytes)
10:02:19.731Z  WER attachment failed: 0x80004001
10:02:19.731Z  secondary 0xc0000005 at dbghelp.dll+0x1d549 (same second; it has no own timestamp)
```

**Title state at the trap:** `Game Running Time: 0h:0m:39s`; `Game State: Game Running`; `Frame: 616`; `Streaming Requests: 4`; `TileHeap: used 437 MB / total 6236 MB`; camera `<262144, 262144, 21600>`. Mission, script, player, ped and vehicle sections are all zero. The last GPU log independently records frame 1024, 9 draws/frame, before the trap.

### 14.2 The failed check — VERIFIED

The first exception is a deliberate title breakpoint, not an access violation:

```asm
29defa6  8b 07              mov  eax, dword ptr [rdi]
29defa8  f7 d0              not  eax
29defaa  a9 ff ff 3f 00     test eax, 0x3fffff
29defaf  75 01              jne  29defb2
29defb1  cc                 int3
```

At the trap:

- `rdi = 0x4177f868`
- `rax = 0xffc00000` (the result of `not [rdi]`)
- therefore `[rdi] = 0x003fffff`
- `test 0xffc00000, 0x003fffff` sets **ZF=1**, so `jne` is not taken and execution falls into `int3`.
- Windows reports the breakpoint as `0x80000003`.

This is a title-side consistency check that traps when the low 22 bits of the 32-bit field at `[rdi]` are all ones. It is not a host access fault and it emits no assert message. The meaning of that 22-bit field is **UNKNOWN**; no evidence yet identifies which object, allocation or streaming structure it belongs to.

### 14.3 Exception stack and WER secondary fault

The first fault is in the title image:

```text
#0 victory-image-b99f876b74d4a77f.dll+0x29defb1
#1 victory-image-b99f876b74d4a77f.dll+0x2225c03
#2 victory-image-b99f876b74d4a77f.dll+0x21b7851
#3 victory-image-b99f876b74d4a77f.dll+0x2afe5c3
#4 victory-image-b99f876b74d4a77f.dll+0x54267e5
#5 victory-image-b99f876b74d4a77f.dll+0x21b6cd5
#6 victory-image-b99f876b74d4a77f.dll+0x81269b
#7 victory-image-b99f876b74d4a77f.dll+0x53ec040
#8 victory-image-b99f876b74d4a77f.dll+0x53ebf3a
#9 victory-image-b99f876b74d4a77f.dll+0x661f0
#10 victory-image-b99f876b74d4a77f.dll+0x1d109c9
#11 victory-image-b99f876b74d4a77f.dll+0x5a91c0d
#12 victory-image-b99f876b74d4a77f.dll+0x56a1e5a
#13 victory.exe+0x46669b
#14 victory.exe+0x8933cd
#15 victory.exe+0x4beaf2
#16 kernel32.dll+0x114a9
#17 ntdll.dll+0x10da3
```

The 09:15 and 10:01 sessions' 36 captured stack lines diff **byte-for-byte identical**. Their frame counters and wall times differ (2195 / 1 m 53 s versus 616 / 39 s), so the trap is not tied to a particular frame number or duration.

The secondary failure is in the **WER reporting path**:

```text
0xc0000005 at dbghelp.dll+0x1d549
read 0xc8188c1d8: reserved, never committed (thread 0120)
```

`dbghelp` attempts to attach the already-saved crash log to a dump; the attach returns `0x80004001`. The dump is 0 bytes. This secondary fault is **not** the cause of the title breakpoint; it only explains why there is no minidump.

### 14.4 Classification

- **VERIFIED:** the direct failure is inside title code (the image module), at a deliberate `int3` consistency check, during the post-Start world/streaming transition.
- **VERIFIED:** the same story-pack sequence and the identical exception stack recur; this is a deterministic post-Start failure, not a one-off.
- **VERIFIED:** the game has not produced player state, a mission, a script, peds, vehicles or a gameplay frame; the state is still pre-world.
- **UNKNOWN:** the subsystem behind the 22-bit field and why it is `0x003fffff`; this must not be guessed from proximity alone.
- **REJECTED as the direct cause:** the `dbghelp` access violation; it is the crash-report path and happens after the title breakpoint.
- **No new evidence** that D3DMetal or Wine is the origin of the first fault. No separate VIctory-owned D3DMetal log is configured; the runtime output is in the session `stderr.log`.

### 14.5 What changed, and what did not

- Nothing in the game, the Data directory, the 95 MB release binary, the prefix or the successful 1280×720 configuration was changed.
- The session captured the full pre-crash statistics, the three story-pack opens, the breakpoint registers, the complete title stack and the aggregate crash header.
- No gameplay frame was rendered. The tiny-UI P1 remains untouched and still needs one-variable-at-a-time testing after the crash is fixed.
- Storage at collection: **5.9 GiB available**; the session is 92 KB and the new artifacts are small. No usable dump was written (the `.dmp` attachment is 0 bytes).

### 14.6 Next actions after this reproduction

> **Static follow-up (2026-12-03):** items 1–2 are advanced by §15. The field is now identified as a registry token, and the direct failure is an invalid-token check. The exact registry owner and the missing/removed registration are still open, so these actions are **not closed** and no run should be launched just to re-confirm the same value.

1. Instrument only the failed check: log the value at `[rdi]`, the immediate caller `image+0x2225c03` and the return path that supplies it. Do not enable broad tracing.
2. Identify what the 22-bit `0x3fffff` field represents in the object reachable from `#1`/`#2` (allocation sentinel, streaming handle or other title structure) before changing anything.
3. Preserve the reproducible post-Start configuration and compare the next run's `rdi`/field value with `0x003fffff`.
4. Keep the tiny-UI work separate: fix the crash first, then test windowed vs fullscreen/DPI with one variable at a time.

---

## 15. 2026-12-03 static follow-up — `[rdi]` is a registry token, not a world object

**Status:** static-only. No game launch, no binary change, no prefix/config change, no assertion bypass. This section closes the dataflow question from §14.2/§14.6 and separates what is proven from what is still unknown. The exact semantic owner of the registry remains **UNKNOWN**.

### 15.1 Answer in one paragraph

At the trap, `rdi = 0x4177f868` is the address of a **32-bit stack local** in the failing function (`lea rdi, [rsp+0x28]` at `0x1429def8e`), not a pointer to a world, streaming or gameplay object. The function calls the provider `0x1429de7a0` with `rdi` as the token-output pointer and `rdx = rsp+0x2c` as the current-ID-output pointer. The provider looks up the current ID in a **global open-chained hash table** and writes either a packed 28-bit handle or the invalid sentinel **`0x003fffff`** into `[rdi]`. The title then checks `(~token) & 0x3fffff`; the all-ones low 22 bits mean “no valid handle”, so the check falls into `int3`. In other words, the field is a **handle/registry token**, and `0x3fffff` is its **all-ones invalid index**.

| Question | Established finding |
|---|---|
| Where `rdi` comes from | Locally, at `0x1429def8e`: `rdi = &[rsp+0x28]`. It is not propagated from the caller of `0x1429deb90`. |
| What contains `[rdi]` | A 32-bit token in the failing function's own stack frame; the adjacent dword at `rsp+0x2c` receives the current ID. |
| What produced the token | The global table lookup at `0x1429de7a0`, not field reads in `0x29deb90`. |
| What `0x003fffff` means | Low 22 bits all ones: the provider's **invalid-handle sentinel**. On a valid result the low 22 bits are an index and the high 6 bits are a generation. |
| Which operation should have populated it | A registration/insert path for the current ID. No insert occurs on this failing path; the current-ID refresh also refuses to clear its global when the source is zero. Exact insert call site still **UNKNOWN**. |
| Classification | **VERIFIED:** title-internal handle-table consistency failure. **Most consistent:** lifecycle/synchronization/teardown ordering. **Not supported:** missing HLE, D3DMetal API error, content/streaming resource mapping error. |

### 15.2 Corrected call chain and the two different registers called `rdi`

The stack is an **ordered callback path**, not a world-load initializer:

```text
#5  0x21b6ca0   calls #4 twice, with edx = 1 and edx = 2
#4  0x54267a0   walks an indexed callback list; invokes the matching entry
#3  0x2afe490   callback reached from #4; calls #2 with dl = [rdi+0x1ac]
#2  0x21b77c0   calls #1 with ecx = 0x10, then ecx = 0x20
#1  0x2225870   walks its component/subscriber table; calls each callback with ecx = 0x20
#0  0x29deb90   failing callback; performs the registry lookup and the int3 check
```

Important corrections to the earlier shorthand:

- `#1`'s `rdi` is its **subscriber/registry table** (count at `+0x20`, array at `+0x18`, record stride `0x38`, callback at `+0`, flags at `+0x1c`). That `rdi` is **not** the `rdi` seen at `#0`.
- `#0` overwrites `rdi` locally with `rsp+0x28` and passes only that pointer to the provider. `#1` supplies only the event id `0x20` in `ecx`; it does not pass a token pointer.
- The `0x20` event id is applied by `#1`; `#4`'s `edx = 1/2` arguments are a separate indexed dispatch and must not be conflated with the `0x20` component event.
- This is therefore a **teardown/phase callback** path, and the title's direct failure is a check made by a registered callback, not by the world/streaming loader itself. The exact meaning of the phase and the registry owner are still **HYPOTHESIS/UNKNOWN**.

### 15.3 The global table and the provider algorithm — VERIFIED

The provider at `0x1429de7a0` is a lookup with two outputs:

```text
rcx = &token_out        ; becomes rsi
rdx = &current_id_out   ; becomes rdi
```

It reads and refreshes the current ID, then probes a custom open-chained table:

```text
global current ID      0x14697ee34
context pointer        0x14aae3b70    (dereferenced first)
context field          [ctx + 0xc8]  (source of current ID; 0 means 'no update')
table keys/values      0x149dd7c48
table buckets          0x149dd7c58
table bucket count     0x149dd7c60
generation             0x149dd7bd4
```

Each table entry is 12 bytes: `key` at `+0`, `value` at `+4`, `next index` at `+8`. The chain uses 32-bit indices and terminates with `-1`.

```text
if (*(u32 *)(ctx + 0xc8) != 0)          // getter at 0x140938930
    g_current_id = *(u32 *)(ctx + 0xc8); // 0x142afeea0

id = g_current_id;
bucket = buckets[current_id % bucket_count];
if (bucket == -1) return 0x003fffff;

for (entry = &entries[bucket]; ; entry = &entries[entry->next]) {
    if (entry->key == current_id) {
        if (entry->value == -1) return 0x003fffff;
        return ((g_generation & 0x3f) << 22) | (entry->value & 0x3fffff);
    }
    if (entry->next == -1) return 0x003fffff;
}
```

The exact instruction that writes the default is `0x1429de7d1: mov eax, 0x3fffff`. The high six bits are then applied at `0x1429de80c`–`0x1429de81e` only on the success path. The compare at `0x29defa6`–`0x29defaf` masks the low 22 bits with `0x3fffff` and traps when they are all ones.

Therefore:

- `0x003fffff` is **not** a bitmask of 22 boolean flags and not a map key.
- It is the **maximum/invalid 22-bit index**, with generation zero in this instance.
- A valid token is a packed **28-bit value**: bits 0–21 index, bits 22–27 generation. Bits 28–31 are not used by the provider.
- The test is deliberately checking the **index**, independent of the generation.

### 15.4 Initialization and modification of the field

At the failing site:

```asm
1429def8e  lea    rdi, [rsp+0x28]   ; token output
1429def93  lea    rdx, [rsp+0x2c]   ; current-ID output
1429def98  mov    rcx, rdi
1429def9b  mov    dword ptr [rdx], 0
1429defa1  call   0x1429de7a0
1429defa6  mov    eax, [rdi]
1429defa8  not    eax
1429defaa  test   eax, 0x3fffff
1429defaf  jne    0x1429defb2
1429defb1  int3
```

Only `[rsp+0x2c]` is explicitly cleared before the call. The provider always writes `[rsp+0x28]` on every return path: a resolved token or the `0x3fffff` sentinel. The failing callback does **not** modify the token after the call; it only consumes it.

The current-ID global has two relevant states:

- Its static image value at rest is **`0x27eb33d7`** at `0x14697ee34`.
- At runtime `0x142afeea0` overwrites it from `[ctx+0xc8]` **only when that source is nonzero**. If the source becomes zero during teardown, the old global ID is deliberately left in place.

The actual current ID at the trap is **not recorded** in the crash log, and the 0-byte dump cannot supply it. Thus the exact branch cannot be distinguished from the artifacts alone: a bucket miss, a key-chain miss, an entry value of `-1`, or an entry whose low 22 bits are all ones with generation zero all produce the observed `0x003fffff`.

### 15.5 Expected versus actual

| Item | Expected | Actual at trap |
|---|---|---|
| Token low 22 bits | A valid index, i.e. not all ones | `0x3fffff` (all ones) |
| Token high 6 bits | Generation from `0x149dd7bd4` | zero in the value |
| Table entry for current ID | Present and valid | not proven; the provider returned the invalid sentinel |
| Current ID source | A live context value | **UNKNOWN**; no dump/local capture |
| Result of `(~token) & 0x3fffff` | nonzero → continue | zero → fall into `int3` |

The title's guard is internally consistent; the **producer** of the token is what failed to supply a usable handle. This is not a case of the guard reading the wrong width or applying the wrong mask.

### 15.6 Which operation should have populated or cleared it?

There are three distinct candidates, in order of the code evidence:

1. **Missing registration.** The current ID should have been inserted into `0x149dd7c48` by the corresponding registration path before this teardown callback ran. The table-operation family around `0x2994b10`, `0x29e79d0`, `0x2f59b10` and `0x362df20` contains the insert/resize paths, but the **exact insert call site for this ID has not been identified**; do not name one from proximity.
2. **Premature removal/clear.** A teardown operation may have removed the current ID (or the table/context) before this subscriber was invoked. No clear is performed by `0x29deb90` itself, and no direct evidence of an earlier clear exists in the crash log.
3. **Stale current-ID selection.** The getter at `0x140938930` / refresh at `0x142afeea0` ignores a zero source instead of clearing `g_current_id`. If `[ctx+0xc8]` is zero at teardown, the provider looks up a **stale** ID and legitimately fails. This is a concrete lifecycle defect candidate, not yet proven to be the active branch.

The operation that should have **cleared** the state is likewise missing: a robust teardown would either (a) keep the registration alive until after this callback, (b) remove the subscriber before clearing the registry, or (c) treat the zero current ID as “no lookup” and skip the validity assert. None of those is done in the observed path.

### 15.7 Classification — what it is and what it is not

**VERIFIED:**

- The first exception is a deliberate title `int3`, caused by an internal invalid-token guard.
- The token is produced by a title-owned global table; the sentinel is a title immediate.
- The stack contains no HLE/Loader API call between `#0` and `#3`; the failure is inside guest code.
- The secondary `dbghelp` access violation is crash-reporting fallout and not the cause.

**Most consistent explanation (HYPOTHESIS, strongly indicated):**

- A **lifecycle/synchronization/ordering** problem: a teardown subscriber runs when its live registration is no longer present, or a stale current ID is retained. This is “another compatibility problem”, not a missing HLE implementation.

**Not supported by the current evidence:**

- **Missing HLE implementation.** No unresolved import, HLE stub, API error, or host-side return precedes this trap. A missing HLE path would have to explain an earlier teardown, not this guest-side table miss; there is no such evidence.
- **Incorrect resource mapping / streaming issue.** The story packs are opened immediately before the trap, but the table is an internal handle registry, and nothing ties the 22-bit index to a `.rpf` resource or a streaming slot. Pack access is context, not proof of the token's meaning.
- **D3DMetal or Wine direct cause.** No D3DMetal API failure appears before the first exception, and the fault is not in a host graphics thunk.

The **root cause of the missing registration remains UNKNOWN** at subsystem level. The direct failure is now fully explained mechanically; the owner of the registry is not.

### 15.8 Next actions (static first, no launch)

1. Resolve the **exact writer** of `g_current_id` and the **exact insert/erase call site** that should own this registration. The current disassembly proves the lookup and the zero-skip behavior; it does not yet prove which subsystem registers the ID.
2. Only if static resolution fails, instrument this one path with **one** probe capturing: `g_current_id`, `[ctx+0xc8]`, bucket count, bucket index, entry key/value, and `g_generation` at callback entry. No broad tracing, no D3DMetal diagnostics, no assertion bypass.
3. Preserve the current menu configuration, prefix, binary and logs. Do not patch out the check or force the token under any circumstances.
4. Keep the tiny-UI P1 deferred until this crash is fixed; then test one variable at a time as previously planned.

**No game launch was made for this analysis.**


---

### 15.9 2026-12-03 static follow-up — `[rdi]` is a schema/type handle and the current-ID cache can go stale (owner resolved in §15.10)

All addresses below are RVAs; the image base is `0x140000000`. **No game launch was made for this follow-up.**

#### 15.9.1 Provider has three direct callers; the sibling handles an invalid token without `int3`

A relative-call scan for the provider `0x29de7a0` finds exactly three call sites:

| Call site | Containing routine | Meaning |
|---|---|---|
| `0x29defa1` | `0x29deb90` (#0) | the failing schema callback |
| `0x29df1a2` | `0x29df190` | sibling schema routine |
| `0x29df2bb` | `0x29df2a0` | sibling schema routine |

The sibling at `0x29df190` performs the same provider call and the same low-22-bit check, but its invalid-token branch does **not** execute `int3`. It calls:

```asm
; 0x29df1a2: provider(&token, &current_id_out)
mov r8d, [rsi]                 ; token
mov eax, r8d
not eax
test eax, 0x003fffff
je  0x29df1da                  ; token valid: return
mov ecx, [0x149dd7bd0]         ; id/context used by the helper
lea rsi, [rsp+0x2c]
mov rdx, rsi
call 0x144d9edb0               ; fill the helper's local context
mov ecx, [rsi]
mov dx, 0x28
mov r8d, 1
call 0x14044a6e0               ; notification/report helper (args id, 0x28, 1)
```

This is important: **`0x003fffff` is an invalid handle, but an invalid handle is not universally fatal in this code.** The `int3` in #0 is the specific invariant of the schema path, not a generic “token must never be invalid” rule.

The tiny routine at `0x29df230` also calls #0 directly with `ecx = 2`:

```asm
0x29df230: sub rsp, 0x28
0x29df234: mov ecx, 2
0x29df239: call 0x29deb90       ; #0, mode 2
0x29df23e: mov al, 1
0x29df240: add rsp, 0x28
0x29df244: ret
```

So #0 is a mode-dispatched schema routine; mode `2` and mode `0x20` take different paths, and only the `0x20` path ends in this `int3`.

#### 15.9.2 #0 first builds a field-offset/layout block, then validates the current token

Disassembly of `0x29deb90` (before the provider call) shows repeated lookups of the form:

```asm
mov rax, [rip + …]             ; 0x14abbeef0, schema/layout global
…
mov rbx, [rax + 8]             ; array base
mov ebp, [rax + 0x10]          ; entry count
mov rcx, rbx
mov edx, ebp
mov r8d, <32-bit key>
mov r9d, <default/size>
call 0x1450cef40
mov [rdi + <offset>], eax      ; record the returned value/offset
```

The first call uses `r9d = 0x200`; later calls use `0x20`, `0x100`, `0x80`, `0x1000`, `0x800`, and then zero. The local block starts at `rsp + 0x50`:

```asm
mov qword ptr [rdi + 0x8], 0
mov qword ptr [rdi], 0xd00000
```

and the returned values are stored at `[rdi+0x10] … [rdi+0x44]`.

`0x1450cef40` is **not** an allocator. It is a fixed open-addressed/indexed lookup:

```asm
test edx, edx
je   return_default
mov r10d, edx                  ; bucket count
mov eax, r8d                   ; key
xor edx, edx
div r10d                       ; index = key % count
mov rax, [rcx + 8*rdx]         ; bucket head
…
cmp [rax], r8d                 ; compare key
je  found
mov rax, [rax + 8]             ; next entry
jmp …
found:
mov eax, [rax + 4]             ; value
cmp eax, -1
cmove eax, r9d                 ; default
ret
```

Thus the block at `rsp+0x50` is a **field/offset layout record** populated from a global schema table, not an allocation request. The provider is called only after this layout is built. The subsequent `[rdi]` check is therefore a **schema/type handle invariant**, not a world-object check and not an XMem allocation check.

The exact class name and registry owner are still **UNKNOWN**; the evidence only establishes the kind of data being built (member/field layout) and the handle-check placement.

#### 15.9.2a “americas” ties the layout singleton to the world/map subsystem

The initializer at `0x2240e60`–`0x2240f10` builds the global object at `0x14abbeef0`:

```asm
; 0x2240e9a
lea rcx, [rip + 0x453baee]    ; 0x14677c98f = "americas"
call 0x142213940
...
; 0x2240eab
mov ecx, 0x28
call 0x144f97130              ; allocate 0x28 bytes
...
; 0x2240ec5
lea rax, [rip + 0x3f548b4]    ; 0x146195780 (manual vtable)
; 0x2240ecf
mov [0x14abbeef0], rdi        ; publish the singleton
mov [rdi], rax
call 0x142224350
```

`0x29debbe` (inside #0's prologue) reads exactly that singleton:

```asm
mov rax, [0x14abbeef0]
mov rbx, [rax + 8]            ; layout array
mov ebp, [rax + 0x10]         ; layout count
```

So #0's member/field-schema lookup runs in the **Americas world/map initialization context**, not in generic UI, audio or allocator code. The literal string is evidence of the subsystem context, not proof that the registry token is an asset/streaming handle. Do **not** reclassify the failure as “bad resource mapping” from this alone.

#### 15.9.3 The current-ID cache is the only static stale-value mechanism observed

The getter at `0x140938930` returns `context + 0xc8`. The refresh routine at `0x142afeea0` is:

```asm
sub rsp, 0x28
call 0x140938930               ; rax = &context->current_id
mov eax, [rax]                 ; load current id
test eax, eax
je  done                       ; ZERO: do not update the global
mov [0x14697ee34], eax         ; nonzero: publish to the cached global
done:
add rsp, 0x28
ret
```

The provider reads the global cached ID `0x14697ee34`, not `[ctx+0xc8]` directly. Its algorithm is unchanged from §15.3:

- lookup `cached_id % capacity` in the bucket table;
- traverse the `next` chain and compare the 32-bit key;
- if the bucket, key, or value is `-1`, return the invalid sentinel;
- otherwise pack `(generation & 0x3f) << 22 | (value & 0x3fffff)`.

Consequence: if the source field `[ctx+0xc8]` becomes **zero**, the cached global is **not cleared**. The provider can then look up a **stale** ID whose registration has already been removed. This is a concrete title-side lifecycle defect. It is **HYPOTHESIS** with respect to the actual trap, because the crash log does not contain `[ctx+0xc8]`; it is the only static stale-value mechanism observed in this path.

**Caveat on the source writer.** A scan of every function that references the context `0x14aae3b70` or calls the getter `0x140938930` found **no direct `dword ptr [reg+0xc8]` store that is provably the context's current ID**. The scan did find only generic object/array zeroing at that displacement. The source may therefore be written by a setter outside that function set, by a bulk copy, or it may remain zero. The **zero-skip behavior is verified**; whether the live source ever becomes nonzero, and whether it is zero at the trap, remains **UNKNOWN**.

The expected operation is therefore one of:

1. clear the cached global when the source becomes zero (refresh unconditionally / invalidate);
2. keep the type registration alive until after the schema callback; or
3. remove the subscriber/callback before tearing down the registration.

The current title does none of these.

#### 15.9.4 What the registry is *not* — the XMem hook table is separate

The title exports `__XMemAllocationHooks__` at RVA `0x6844380`. The export is a **two-pointer table**, not the registry:

```text
+0x00  0x144deb420   allocation routine
+0x08  0x144e38ec0   free routine
+0x10  0
```

Those routines are the title's own XMem allocator hooks. In the disassembled range they do **not** reference the token map globals `0x149dd7c48`, `0x149dd7c58`, `0x149dd7c60`, the current-ID global `0x14697ee34`, or the context `0x14aae3b70`. Therefore:

- the map is **not** the two-pointer `__XMemAllocationHooks__` export itself;
- no evidence ties this registry to the XMem allocator hooks; the earlier “memory-allocator / thread-heap registry” reading is **not supported** and should not be reused;
- the map remains best described as a **title ID → 28-bit handle token registry**, with a **class/schema** caller.

#### 15.9.5 #1 and #4 are methods of one dispatcher object

The constructor at `0x142225d50` installs a manual vtable at `0x14618c640`:

```asm
lea rax, [rip + 0x3f668e4]     ; 0x14618c640
mov [rcx], rax                 ; object->vtable
```

The table's first slots are:

| Slot | Address | Role |
|---|---|---|
| +0x00 | `0x142226440` | release/destructor-like routine |
| +0x08 | `0x142225870` | #1, dispatch over the subscriber table |
| +0x10 | `0x142225cc0` | another dispatcher method |
| +0x18 | `0x1454267a0` | #4, phase/index dispatcher |

This proves #1 and #4 are **methods of the same dispatcher object**, not an incidental call chain. The vtable has **no RTTI pointer at -8** (the qword there is zero), so the binary does not give the class name through this table. §15.10 resolves the **registry owner** to ScriptStore; the exact dispatcher class name is still **UNKNOWN**.

The callback path is therefore:

```text
#4 (vtable +0x18) dispatches phase/index 1 and 2
  -> #3 (0x2afe490) calls #2
       -> #2 (0x21b77c0) calls #1 with event 0x10, then 0x20
            -> #1 (vtable +0x08) walks subscriber records (stride 0x38)
                 -> #0 (0x29deb90) schema callback, mode 0x20
                      -> provider 0x29de7a0 -> invalid token -> int3
```

#### 15.9.6 Classification update

**VERIFIED:**

- `[rdi]` is a 32-bit handle token from a title-side registry (resolved to **ScriptStore** in §15.10), not a world object and not an XMem allocation handle.
- The caller builds a field-offset/layout block before checking the token; the check belongs to a schema/type registration path.
- The provider returns the invalid sentinel `0x003fffff` when its lookup misses.
- The cached current ID is refreshed only from a nonzero source; a zero source leaves the previous ID in place.
- The first exception is a deliberate title `int3`; the `dbghelp` fault is secondary and not the cause.
- No HLE/Loader API call occurs between #0 and #4; the failure is guest-title code.

**Most consistent explanation (HYPOTHESIS, strongly indicated):**

- A **ScriptStore registration/lifecycle/ordering** problem: a schema/teardown callback runs before the current script ID is registered, or after its **registration was already removed**, so the lookup correctly returns the invalid sentinel and the title's invariant fires. §15.10 identifies ScriptStore as the owner. The earlier **stale-cached-ID** branch is now **weaker**, because no nonzero writer to `[ctx+0xc8]` has been found; whether the current ID is a script ID, a world handle, or a generic type handle is still **UNKNOWN**.

**Not supported by the current evidence:**

- Missing HLE implementation; D3DMetal API failure; Wine direct cause; streaming/resource mapping failure; XMem allocator/hook failure.

#### 15.9.7 Remaining static work

1. Identify the writer of `[ctx + 0xc8]` (the live current ID) and the ScriptStore insert/erase path for the token. §15.10 names the owning subsystem (ScriptStore); the exact insert/erase call site is still **UNKNOWN**.
2. If static resolution fails, one targeted probe may capture at callback entry: cached `[0x14697ee34]`, source `[ctx+0xc8]`, broker capacity, bucket index, entry key/value, and generation. No broad tracing, no assertion bypass.
3. Preserve the menu configuration, prefix, binary, logs and crash files. Do not patch the `int3`.
4. Keep tiny-UI P1 deferred until this crash is fixed.


### 15.10 “ScriptStore” identifies the registry owner

A literal-string pass over the routines that initialize the map globals produced the decisive owner name.

#### 15.10.1 The ScriptStore teardown routine and the lazy map initialization

The routine at `0x5cd9ba0` is a **ScriptStore teardown/finalizer**, not the constructor. Its first actions pass the literal `"ScriptStore"` at RVA `0x67820c5` (VA `0x1467820c5`) to a teardown/unregister helper:

```asm
; 0x5cd9ba0
lea rcx, [rip + 0x40fe01c]   ; 0x149dd7bc8
lea rdx, [rip + 0xaa8512]    ; 0x1467820c5 = "ScriptStore"
mov r8d, 0x59
mov r9d, 1
mov dword ptr [rsp + 0x28], 0x31
mov dword ptr [rsp + 0x20], 0
call 0x1419ca0b0
...
mov qword ptr [0x149dd7bc8], 0x14630aae0   ; teardown vtable/state
mov qword ptr [0x149dd7c20], 0
call 0x141a625a0
...
lea rcx, [rip + 0x40fe021]   ; 0x149dd7c48
call 0x1417c8b30             ; HashMap::Clear (zeroes fields)
mov byte ptr [0x149dd7c70], 0 ; mark “not initialized/destroyed”
```

It then destroys the `0x38`-byte-record container at `0x149dd7c38`, calls **`HashMap::Clear`** at `0x149dd7c48` (zeroes the map fields; it does not free), and clears the initialized flag. Its direct caller `0x29918f0` is a static-destructor wrapper that also frees adjacent globals (`0x149dd7c80`, `0x149dd7c88`, `0x149dd7c90`, `0x149dd7c98`, `0x149dd7cc0`). That is a **global teardown path**; it is **not evidence** that it ran during the post-Start transition.

The **lazy initializer** at `0x5b79600` then builds/reserves the map from the layout singleton through **`HashMap::Initialize`**:

```asm
; 0x5b79600
cmp byte ptr [0x149dd7c70], 0
jne done
mov rax, [0x149dd7be0]
...
mov rdi, [0x14abbeef0]       ; layout/schema singleton
mov esi, [0x149dd7bd8]       ; requested capacity/key
...
call 0x144fc21d0
mov rcx, [rdi + 8]
mov edx, [rdi + 0x10]
mov r8d, eax
mov r9d, esi
call 0x1450cef40             ; schema lookup
...
lea rcx, [0x149dd7c00]
mov edx, eax
mov r8d, 0x38
call 0x145540ef0             ; allocate 0x38-byte records
lea rcx, [0x149dd7c48]
mov edx, esi
call 0x141bc8c60             ; HashMap::Initialize (empty table)
mov dword ptr [0x149dd7bd8], esi
mov byte ptr [0x149dd7c70], 1
done:
ret
```

The map is a member of the ScriptStore singleton at `0x149dd7bc8`:

| Address | Offset | Meaning |
|---|---|---|
| `0x149dd7c48` | `+0x80` | map entry array |
| `0x149dd7c50` | `+0x88` | entry count |
| `0x149dd7c58` | `+0x90` | map bucket array |
| `0x149dd7c60` | `+0x98` | bucket capacity |
| `0x149dd7c64` | `+0x9c` | used count |
| `0x149dd7c68` | `+0xa0` | cleared extra |
| `0x149dd7c70` | `+0xa8` | initialized flag |

`HashMap::Initialize` only allocates and empties the table; it does **not** insert the current ID. `HashMap::Clear` zeroes the entries, count, buckets, capacity and used count. If `Clear` had run before the callback, the provider's `div dword ptr [0x149dd7c60]` would raise **divide error `0xc0000094`** before any token lookup, not return the invalid sentinel. The observed `int3` therefore rules out `Clear`/teardown before the callback and implies the map was initialized (nonzero capacity, non-null arrays) and simply empty.

The actual registration must be a later ScriptStore **insert**. None of the absolute map references is an insert, and no `[this+0x80]`/`[this+0x90]`/`[this+0x98]` write was found in the first ScriptStore-user set; a hidden insert would need a runtime-computed second pointer.

Those are exactly the globals used by the provider:

```text
0x149dd7c48   map entry array
0x149dd7c58   map bucket array
0x149dd7c60   bucket count
0x149dd7bd4   generation
0x14697ee34   cached current ID
```

**VERIFIED:** the map is the global **ScriptStore ID→handle registry**, not a generic allocator, type-info table, or streamer page table.

#### 15.10.2 The provider is therefore a ScriptStore handle lookup

The provider at `0x29de7a0`:

1. calls `0x142afeea0` to refresh the cached current ID;
2. loads the global current ID at `0x14697ee34`;
3. divides by the ScriptStore bucket count `0x149dd7c60`;
4. traverses the bucket chain and compares the 32-bit key;
5. returns `0x003fffff` if the key/value is missing or `-1`;
6. otherwise packs `(generation & 0x3f) << 22 | (value & 0x3fffff)`.

That value is a **ScriptStore handle**. The `int3` at `0x29defb1` is therefore a ScriptStore invariant: the current script ID must have a registered ScriptStore handle before the schema callback consumes it.

#### 15.10.3 The current-ID source has no observed nonzero writer

The context constructor and its initialization tail do **not** write `[ctx + 0xc8]`:

- `0x145bf6a30` initializes `+0x50`, `+0xb8`, `+0x128`, `+0x198`, `+0x1a8`, `+0x1d0`, `+0x1c8`, `+0x1d8`, `+0x1e4`;
- the tail `0x145bf6af0` initializes `+0x40`, `+0x44`, `+0x48`, `+0x60`, `+0x64`, `+0x70`, `+0x90`, `+0x199`, `+0x19c`, `+0x1a4`, `+0x1a8`, `+0x1ac = 0x1000000`, `+0x1c0`;
- the stage-2 initializer `0x1459857a0` only calls `0x1459857c0` and writes `+0x1b4 = 0`.

`0x142afeea0` reads `[ctx + 0xc8]` through `0x140938930` but never writes it. A scan of all 36 getter call sites found **no store of a nonzero value to `[rax]` immediately after the getter**. Within the scanned function set, the only writes to `+0xc8` are generic object/array zero-initialization. No direct setter has been identified.

Consequences:

- If `[ctx + 0xc8]` remains zero, the refresh is a **no-op** and the cached current ID remains the **initialized static value** `0x27eb33d7` at RVA `0x697ee34` (file-backed `.data`, so this is a deliberate initializer, not random memory).
- In that case the provider always keys the ScriptStore map with `0x27eb33d7`; the crash means **that key is absent from ScriptStore**, not that a runtime setter produced a stale value.
- The stale-ID branch remains possible only if an unobserved indirect/bulk writer sets `+0xc8`; it is no longer the leading explanation.

The **verified** behavior is still the zero-skip at `0x142afeea0`. The **actual** current ID and the ScriptStore registration state at the trap remain **UNKNOWN**.

#### 15.10.4 Expected versus actual, with ScriptStore semantics

| Item | Expected | Actual |
|---|---|---|
| ScriptStore registration | current script ID inserted before the `0x20` schema callback; teardown `0x5cd9ba0` must not have cleared it | not proven; provider returned the invalid sentinel |
| Current-ID source | a live ScriptStore/current-script ID | static `0x27eb33d7` unless an unknown writer sets `[ctx+0xc8]` |
| Provider result | low 22 bits not all ones | `0x003fffff` |
| Title guard | continue on a valid handle | `int3` |
| Sibling invalid-token path | report/continue | does not assert |

The operation that should have populated the state is a **ScriptStore `HashMap` insert** of the current script ID; no such insert was found. The identified clear at `0x5cd9ba0` calls **`HashMap::Clear`** at `+0x80`. It cannot have run before the callback: `Clear` zeroes the capacity at `0x149dd7c60`, and the provider would raise **divide error `0xc0000094`** before any lookup. The observed `int3` therefore rules out clear/teardown before the callback.

#### 15.10.5 Classification update

**VERIFIED:**

- The registry is **ScriptStore** (literal string in the **teardown** routine at `0x5cd9ba0`; map initialization at `0x5b79600`).
- The routine at `0x5cd9ba0` is a **teardown/finalizer**, not a constructor: it destroys the record container, calls **`HashMap::Clear`** at `0x149dd7c48`, and clears the initialized flag. Its only direct caller is the static-destructor wrapper `0x29918f0`.
- `0x141bc8c60` is **`HashMap::Initialize`**: it allocates buckets/entries, fills buckets with `-1`, zeroes entries, and sets the used count to `0`. `0x1417c8b30` is **`HashMap::Clear`**: it zeroes entries, count, buckets and capacity.
- The provider and the failing callback use that registry.
- The initializer at `0x5b79600` only calls `HashMap::Initialize`; it does **not** insert an entry.
- The 13 absolute references to the map base and the 31 references to the ScriptStore singleton are construction, teardown, lookup/update and validity checks. No entry/bucket/array **insert** was found through either the map base or `this+0x80`/`this+0x90`/`this+0x98`.
- The image contains **no static 8-byte pointer** to `0x149dd7c48` or `0x149dd7bc8`, so there is no fixed second pointer that could take an unseen insert path.
- `0x003fffff` is ScriptStore's invalid-handle sentinel.
- The first exception is a deliberate title `int3`; the `dbghelp` fault is secondary.
- No HLE/Loader API call occurs between the failing callback and its callers.
- The current-ID getter is only a getter; its source context is left zero by all identified constructors/initializers, and no nonzero setter via the getter was found.

**Most consistent explanation (HYPOTHESIS, now ScriptStore-specific):**

- **The ScriptStore map is never populated.** The initializer only reserves it, and no insert call site was found; the provider therefore returns the invalid sentinel for **any** key. This is a title-side **missing registration/insertion** bug, not a lookup of a wrong-but-valid key.
- **REJECTED:** teardown/`HashMap::Clear` before the callback. `Clear` zeroes the capacity, so the provider would fault with `#DE` (`0xc0000094`) before returning the invalid sentinel; the observed first exception is the `int3`.
- **Secondary:** the current ID may still be only the static default `0x27eb33d7`, but this is moot if the map is already empty.

**Not supported by the current evidence:**

- Missing HLE implementation; D3DMetal API error; Wine direct cause; streaming/resource mapping failure; XMem allocator/hook failure; generic type-info registry failure.

#### 15.10.6 Why no insert was found

The ScriptStore singleton is at `0x149dd7bc8`, so the registry is a **member at +0x80**:

```text
0x149dd7c48 = 0x149dd7bc8 + 0x80   entries
0x149dd7c58 = 0x149dd7bc8 + 0x90   buckets
0x149dd7c60 = 0x149dd7bc8 + 0x98   capacity
0x149dd7c70 = 0x149dd7bc8 + 0xa8   initialized flag
```

A second teardown routine, `0x29941b0`, confirms that layout:

```asm
; 0x29941b0
lea rax, [rip + 0x3976924] ; 0x14630aae0
mov qword ptr [rcx], rax
add rcx, 0x80
call 0x142221110          ; destroy map at this+0x80
lea rcx, [rsi + 0x70]
call 0x1403c9020
lea rcx, [rsi + 0x38]
call 0x1421b9400
...
cmp qword ptr [rsi + 0x90], 0
mov rax, [rsi + 0x80]
...
```

A method that takes the ScriptStore singleton as `this` accesses the map as `[this+0x80]`, `[this+0x90]`, and `[this+0x98]`. Scanning those this-relative accesses found only teardown/validity use, not an insert. A hidden insert would need a runtime-computed second pointer to the map; the image stores no static pointer to `0x149dd7c48`/`0x149dd7bc8`. That hidden path is still **UNKNOWN**.

**Consequence:** the map is initialized empty and every mapped access is a lookup, clear or validity check. There is no insert through the map base or through the ScriptStore `this`, and no static pointer that could supply an unseen one. The remaining possibility is a **runtime-computed pointer** passed in from a path not present in the image; no such path was found. On the current evidence the map is never populated, so the provider always returns `0x003fffff`.

#### 15.10.7 Next static actions

1. **Checked:** `HashMap::Initialize` (`0x141bc8c60`) and `HashMap::Clear` (`0x1417c8b30`) write only the map object fields; neither stores the map pointer to another global. There is no static second pointer. A hidden insert would need a runtime-computed pointer; no such caller was found.
2. **REJECTED:** `HashMap::Clear`/teardown before the callback. It zeroes the capacity, so the provider would raise `#DE` (`0xc0000094`) before returning the invalid sentinel. Do not pursue the teardown-race branch.
3. The leading title-side explanation is a **missing ScriptStore insert/registration** of the current script ID. If one probe is taken, capture only: cached `[0x14697ee34]`, source `[ctx+0xc8]`, entry/bucket pointers, capacity, used count, bucket index, entry key/value and generation. Expect non-null arrays, capacity nonzero, used count `0`. No broad tracing, no D3DMetal diagnostics, no assertion bypass.
4. Preserve the menu configuration, prefix, binary, logs and crash artifacts. Do not patch the `int3`. Keep tiny-UI P1 deferred.

**No game launch was made for this follow-up.**

### 15.11 Runtime map evidence — key mismatch, not empty map (2026-12-03)

#### 15.11.1 What was actually captured

The `diagnostics` crash handler's ScriptStore dump was extended, then run against the old mount assertion (`image+0x1dac734`). The dump fires at any title `int3` when `VICTORY_DUMP_REGISTRY` is set, so this is **not** a post-Start sample. The map fields are still valid because the old mount assert occurs after ScriptStore initialization.

| Item | Runtime value |
|---|---|
| ScriptStore base | `0x6ffff71b7bc8` |
| Cached global low dword (image+`0x697ee34`) | `0x27eb33d7` |
| Entry array | `0x148a036a0` |
| Entry count | `1100` |
| Bucket array | `0x148a03020` |
| Bucket capacity | `409` |
| Used count | `1` |
| Generation | `0x1e` |
| Initialized | `1` |
| Entry 0 | key `0xb407af85`, value `0`, next `0xffffffff` |
| Bucket for `0x27eb33d7` | `16` (`0x27eb33d7 % 409`), first `0xffffffff` |

`scriptstore_entries.bin`, `scriptstore_buckets.bin` and `scriptstore_keys.txt` are in `/tmp/vreg3`–`/tmp/vreg5`; the console/log excerpt is in `/tmp/vreg3/registry.txt`.

#### 15.11.2 Correction to the previous reading

At the **old mount assert**, the handler's `context.Rdi` is a heap object (`0x6ffff459fd00` at `0x1dac734`), **not** the failing provider's `&local_token`. Consequently the dump's `token Some(0x46a90d00)` and `current Some(0x00000001)` fields are **invalid** and must not be quoted as provider inputs. Only the map fields and the cached global are valid at this stop.

#### 15.11.3 Consequences

1. The earlier conclusion that the map is **never populated** is **REJECTED**. The map contains one deliberate key, `0xb407af85`, and `used=1`.
2. The current ID `0x27eb33d7` is **not in the map** at the old mount check. Either the current global has not yet been synchronized with a registered script, or the registration of `0x27eb33d7` is missing.
3. The failure mechanism remains a **lookup miss that returns `0x003fffff`**, but the fix must reconcile the **active script ID** with the registered key; it must not fabricate a token or write the map directly.
4. The prior teardown/`Clear` rejection still stands: capacity was nonzero (`409`) at the provider and the first exception is `int3`, not `#DE`.

#### 15.11.4 Static follow-up started

- `0x2bb6d10` loads `0xb407af85` into `ecx` at RVA `0x2bb6d92` and calls `0x1452ffc50` (a find). This is a **lookup of the same key**, not an insert.
- `0x5ae8980` stores `0xb407af85` into a stack functor at `0x5ae89a5` and calls `ScriptStore` vtable slot `+0x10` (`0x141d3d110`), also a **find**.
- `0x2227530` is a **per-object ScriptStore constructor**: it sets capacity from `[this+0x10]`, calls `0x1450cef40` for a size, initializes the vector at `+0x38`, then calls `0x141bc8c60` with `this+0x80` and the capacity. It does **not** insert a key.
- `0x5b795e0` calls the lazy initializer `0x5b79600` and returns the singleton through `0x1419c2430`. It also does not insert.
- The map therefore has an **unidentified insert path** somewhere after initialization. The only key visible at old mount is the bootstrap/other script hash `0xb407af85`; the desired current ID is absent.


#### 15.11.5 Post-Start reproduction and the missing environment variable

**Reproduced the post-Start trap with the correct overlay:** the launch command must set **`VICTORY_PACKAGE_ROOT=/tmp/gta-root`**. The earlier probes 4–6 omitted it, so `G:` pointed at `/Users/apple/Documents/Data` and the run died at the **old mount assertion** `image+0x1dac734`, not at the post-Start check. The comparison is visible in the log:

```text
probe1   virtual drive drive=G root=/tmp/gta-root          -> no old mount crash
probe4-6 virtual drive drive=G root=/Users/apple/Documents/Data -> old mount crash
probe7   virtual drive drive=G root=/tmp/gta-root          -> post-Start trap
```

Probe7 used the **same binary and menu configuration** but explicitly `VICTORY_PACKAGE_ROOT=/tmp/gta-root`. It reached the post-Start `int3` `image+0x29defb1` at runtime base `0x6fffed3e0000` (sample `0x6ffff71b7bc8`). This is the configuration to preserve for all subsequent post-Start work.

| Post-Start Item | Runtime value |
|---|---|
| ScriptStore base | `0x6ffff71b7bc8` |
| Cached current ID (image+`0x697ee34`) | **`0x5b5eeffe`** |
| Entry 0 key | **`0xb407af85`** |
| Entry 0 value | `0` |
| Entry count | `1100` |
| Bucket capacity | `409` |
| Free-list head (`map+0x1c`) | `1` |
| `[rdi]` at the trap | (stack local; not read by this dump) |
| `r8` / `rdx` | `0xffffffff` / `0x76` |

The cached current ID **changes between runs**: old mount `0x27eb33d7`, post-Start `0x5b5eeffe`. The map still holds **only** `0xb407af85`. This strengthens the **current-ID/key mismatch** finding: the active ID is a live value not present in the registry, and the one registered-key consumer still looks up `0xb407af85`.

**Correction to §15.10.5:** at the post-Start trap, `context.Rdi` is the **stack local** `&local_token` (`rsp+0x28`), not the heap object seen at the old mount assertion. The post-Start sample is the authoritative one for the provider inputs; the old-mount `context.Rdi` value must not be reused.

**Next:** identify the insert/registration path for the **active ID**. The existing map insert is not a static literal-key caller; it is reached through the normal script registration lifecycle. Do not write `0x5b5eeffe` or `0x3fffff` directly.


**No code change and no final fix yet.** The current blocker is still a lookup miss; the lifecycle point that should register the active script ID remains the open question.

## 15.12 2026-12-03 15:46 UTC run 48 — handler repair and probe evidence

**Status:** the `crash.rs` handler is repaired and the diagnostics release builds and runs; run 48 produced a new, reproducible probe trace and a **different** crash. The old post-Start `0x29defb1` breakpoint did not fire in this run.

### 15.12.1 Handler repair

The truncated skip branch was restored to three coherent branches:

1. **One-shot skip list** (`VICTORY_SKIP_TITLE_INT3`): if the trapped RVA is a known probe, restore the original byte, log the step-over, clear TF and resume. The probe is not reinserted, so hot sites can be traced once cheaply.
2. **Ordinary first-hit probes** (`VICTORY_PROBE`): log registers once per probe, restore the original byte, set TF and resume.
3. **Single-step**: reinsert `0xcc` at the recorded site, or restore the page guard.

For a title int3 that is *listed but not probed*, the handler now advances `c.Rip += 1` (an `int3` is one byte) instead of resuming on the same byte forever. Logically mid-instruction sites were removed; `0x1dac6d9` is inside the five-byte `callq 0x141d77d90` at `0x1dac6d7` and must never be a trap site.

**Build:** `cargo build --release -p victory --features diagnostics --target x86_64-pc-windows-gnullvm`, release binary 95 MB. The skip branch now also logs `rcx/rdx/r8/r9` when it steps over a known probe.

**Run 48 configuration:** `VICTORY_PROBE='1bc8c60:41,5b79600:56,5b97b20:48,1dac680:48,29de7a0:56,2994200:41'`, `VICTORY_SKIP_TITLE_INT3='1bc8c60,1dac734'`, `VICTORY_DUMP_REGISTRY=/tmp/vreg1`, `VICTORY_SPILL_SHADERS=1`, `VICTORY_KEYS='20:Enter,30:Enter,40:Enter'`, 1280×720, `VICTORY_PACKAGE_ROOT=/tmp/gta-root`, same prefix and package overlay.

### 15.12.2 Probe results

| RVA | Meaning probed | Observed arguments / result |
|---|---|---|
| `0x1bc8c60` | `HashMap::Initialize` (hotpatch guard) | first trap; stepped over; game continued |
| `0x5b79600` | pre-mount helper | `rcx=0x6ffff7eb3da0 rdx=0x6ffff4a2aa10 r8=0x1e r9=0x10` |
| `0x5b97b20` | mount/object producer | `rcx=rdx=0x14e9705a0` |
| `0x1dac680` | old-mount check | `rcx=rdx=0x14e9705a0`; **returned without trapping `0x1dac734`** |
| `0x2994200` | ScriptStore vtable `+0xe0` (token + Insert) | `rcx=0x6ffff71b7bc8 rdx=0x1e3e810 r8=0xb407af85` |
| `0x29de7a0` | current-ID → handle lookup helper | **zero hits in the first 60 s** |

The registry dump taken at the first trap (startup) shows `enforced id key Some(0xc1fa30c2)`, singleton `0x1471ac180`, `cached Some(0xf3700a5027eb33d7)`, `entries 0x0 count 0 used 0 generation 0`, and a value `0x6fff` where `store+0xc8` was expected to hold a current ID. That startup sample is therefore **not** evidence about the current script ID; the post-Start sample in §15.11.4 remains the authoritative one.

### 15.12.3 New crash after the repair

At `15:47:29Z`, about 61 s after start and after `story000_restofworld.rpf`, `story000_bvh4.rpf` and `shared_minigame000_bvh4.rpf` were opened:

```text
first-chance 0x80000003 at victory-image-...dll+0x1ddf97f   (worker thread)
first-chance 0xc0000005 read 0x20 at victory-image-...dll+0x58a8b2a
unhandled    0xc0000005 at victory-image-...dll+0x58a8b2a
WER - Saving t:/victory-...-32.crash.log - 2220 bytes
```

The printed order is ambiguous because the WER and diagnostics paths interleave, but the faulting instruction and registers are stable in the log.

**Call chain of the `0xc0000005`:**

```text
0x1458a8ac0  lookup(this, u32 hash, u8 mode)
  <- 0x142bc2dd6  thin wrapper 0x142bc2dc0
  <- 0x142bc3008  dispatcher 0x142bc2ff0 with ecx=2
  <- 0x141d7b315  caller passes ecx=2, esi=2
  <- 0x1431b7fce  function 0x1431b7f00 sets 0x149251ccc to 0 / 1
  <- thread entry
```

`0x1458a8ac0` is a hash-table lookup: hash → `(hash>>4)*0x190` + `(hash&0xf)*24`, then compares a byte and loads `movq 0x20(%rcx,%rax,8),%rdi`. At the fault `rcx=0`, i.e. the **global table `[0x14983c0d0]` was null while `[0x14983c0c8]` was nonzero**. The wrapper is the only caller found by the corrected raw scan (`callscan2` must be given `target_rva - 0xc00`; the printed `call_va` is then the real RVA).

The companion `0x80000003` is a title invariant, not the ScriptStore assert:

```asm
141ddf97a  cmpb $0x0, (%rsi)
141ddf97e  jne  0x141ddf98b
141ddf97f  int3
```

with stack `#0 0x1ddf97f, #1 0x3622ef9, #2 0x63e78` on a worker thread. Which invariant `*[rsi] != 0` represents is not yet proven.

### 15.12.4 Native pipeline state blobs

Four shader translations failed with `not a DXBC container` for vertex hashes `78f42fb956e32cd6`, `f7dc31f7bb499370`, `7f99764cd5ce1592`, `65868334becf7624`. The spill files are 388/396 bytes and begin with `08 d8 05 40` / `00 d8 05 40`: they are **native PSO state records** (magic `0x4005d800` family), not DXBC. `create_graphics_slot_1c8` dumps them, fails to recover sources, then passes the state blob to the PC reader, which registers it as vertex bytecode. Consequence in the frame: `pipelines={}`, `dropped 1.0/frame without a host pipeline: vertex 78f42fb956e32cd6`, 2 draws/frame at 1280×720. The visible frame is likely the fullscreen/fade pass; the dropped draw is a separate native-PSO issue, not evidence that the renderer is dead.

### 15.12.5 Corrections to earlier hypotheses

- The `store+0xc8` sample from the startup probe (`0x6fff`) must not be read as a current ID; only the post-Start sample from §15.11.4 is meaningful.
- Because `0x29de7a0` (current-ID → handle lookup) never ran before the crash, **“the ScriptStore map lacks the active script ID” is not established as the cause of the `0x58a8b2a` fault.** It remains a hypothesis for the later assertion path only.
- The old mount check `0x1dac680` now passes; the `0x1dac734` assert is gone from this path.
- The `0x1ddf97f` breakpoint is a different invariant from both the old `0x1dac734` mount assert and the `0x29defb1` ScriptStore assert.

### 15.12.6 Next

1. Run 49: add `0x1d3d110` (HashMap find) as a one-shot probe and `0x2bc2dc0` as an ordinary probe; confirm whether the map find is used at all before the crash and capture the wrapper arguments.
2. Find the writer of `[0x14983c0d0]` and the initialization path that should allocate it; decide whether the title skips that path because of an HLE result.
3. Do not patch the `0x1ddf97f` assert or fabricate any table contents.

## 15.13 2026-12-03 15:57 UTC run 49 — map find is generic; the crash container is null

Run 49 kept the same configuration, added `0x1d3d110` (HashMap find) and `0x2bc2dc0` (the crash wrapper) as probes, and made `0x1d3d110` a one-shot skip so it would not trap per call.

**Timeline:** start `15:57:38Z`; probes at `15:57:48Z`; first-chance `0x80000003` at `0x1ddf97f` at `15:58:32.183Z`; first-chance `0xc0000005` at `0x58a8b2a` immediately after; same unhandled pair and WER path as run 48; stable 2 draws/frame, 30 fps, `pipelines={}`, one dropped native vertex pipeline per frame.

### 15.13.1 The map find is used, but not on the ScriptStore

`0x141d3d110` trapped once with `rcx=0x6ffff7f22f70 rdx=0x243eb3c r8=0x243eb48 r9=0x5`. The receiver is **not** the ScriptStore singleton (`0x6ffff71b7bc8`), so this vtable-shaped find is shared by several maps and the hit does not prove that the ScriptStore find ran. The current-ID lookup `0x1429de7a0` still has zero hits.

### 15.13.2 The crash container is null before the fault

The `0x2bc2dc0` probe hit at `15:58:32.18Z` with `rcx=0`. At the fault the CPU reports `rcx=0` at the `movq 0x20(%rcx,%rax,8),%rdi` load, but **`rcx` at that point is not the caller's argument**: `0x1458a8ac0` overwrites `rcx` with `[0x14983c0d0]` at `+0x17`. The function's real inputs are `cl` (from `[0x149251ccc]`) and `edx` (from `[0x149251cd0]`), both loaded by the wrapper `0x142bc2dc0`. The dispatcher `0x142bc2ff0` calls the insert path `0x142bc2f80` **before** the lookup, and the insert is the only path that initializes the table globals. So the actionable fact is: at the lookup, **`[0x14983c0d0]` is null while the count logic proceeded past its empty check**. Whether the insert ran in that dispatch and failed to populate the globals is the next measurement (run 51).

The disassembly of the lookup and of the global table was confirmed: `[0x14983c0c8]` is the bucket capacity/count, `[0x14983c0d0]` the table pointer; the only initializer is `0x145b91a30` (reserve: free old, zero both globals, allocate `n*0x190`, store pointer then capacity, fatal `int3` if allocation fails), and `0x142bb0f10` is a static destructor that frees the table and zeroes both globals.

### 15.13.3 Order of failure

The `0x1ddf97f` invariant (`cmpb $0,(%rsi); jne ...; int3`) fires first, on a worker thread (`#1 0x3622ef9`, `#2 0x63e78`). The worker passes the lookup an entry whose first byte is zero. The `0x58a8b2a` access violation follows on the same teardown path. This makes the shutdown/fatal-assert sequence at least as important as the lookup itself: if the assert begins process teardown, the static destructor at `0x142bb0f10` can zero `[0x14983c0c8]`/`[0x14983c0d0]` while other threads keep running, producing exactly the observed null-table read.

### 15.13.4 Experiment

Run 50 adds `0x1ddf97f` to `VICTORY_SKIP_TITLE_INT3` (one-shot step-over, no code patch), removes the noisy probes, and keeps `0x2994200` as the ScriptStore-insert trace. The result decides whether the null-container crash is secondary to the assert or independent of it. **This is a diagnostic bypass, not a fix**; no assert site, table content or global is patched.

---

## 15.14 2026-12-03 17:20-18:42 UTC runs 50-75 - the tag `0x294` lifetime, and a second empty map behind the crash

This section records the runs that followed 15.13. The question was: who should have registered type tag `0x294` (`platform:/anim/evaluationcoordinatorconfig`), and why is it absent at the anim init? The short answer, now confirmed by the mount-registry page guard and by the new thread IDs: **the title itself registers it during the content mount, and the title itself removes it during the content teardown. No module failed to load and no static registration is missing.** The `0xc0000005` is not raised by the missing descriptor; it is raised by a second, empty map (the activation catalog) whose bucket array is `NULL`, and the lookup that runs on it is the one the pending anim-init job still needs.

### 15.14.1 Confirmed - the title registers `0x294` transiently

The mount registry singleton is `[base+0xabcd238]` (`{u32 cap @+0, u32 count @+4, u64 table @+8}`, stride `0xc0`; entry `+0x00` ASCII path, `+0x90` tag, `+0x94` index, `+0xb8` hash). The base table that is still live after the teardown was dumped to `/tmp/vreg1/table.bin` (299 entries: 236 `platform:/...` and 63 `common:/...`); **it contains no `0x294`**. The tag is appended dynamically:

```text
run 66 (/tmp/nokey2.log): 17:44:21.478702Z insert   count=305 tag=0x294 name=platform:/anim/evaluationcoordinatorconfig
run 68 (/tmp/nokey2.log): same run, guard armed at 17:44:11.536940Z (count 0)
run 72 (/tmp/tid2.log):  18:11:18.086771Z insert   count=305 tag=0x294 name=platform:/anim/evaluationcoordinatorconfig tid=284
```

The insert is executed by the content-mount path on the mount thread; the guard sees it at the count store `0x142747070` (runtime `rip=0x6fffefb27070` with base `0x6fffed3e0000`). Immediately after it the inline fallback record at `singleton+0x60` names the same tag/name, and the per-entry index is `0xffffffff`. The record is therefore a normal transient mount, not a static catalog entry and not something a missing module left behind.

The tag lives only for the loading screen: the content teardown removes it. The drain calls the per-entry erase `0x14274b0e0` from the range erase `0x14274a550`; its count store is `0x14274b403` (`rip=0x6fffefb2b403`). In run 72 the first erase is at `18:11:44.204171Z` with `count 2522 -> 2521` on `tid=284`, the same thread that mounted the content; the getter runs later (15.14.4). The `0x294` record sits at index 304 (it was inserted when `count` was 305), inside the 2223 transient records that the drain removes, so it is erased in the same teardown that removes the loading screen's content.

**Rejected:** `0x294` belongs to the persistent 299-entry pack list. It does not; the base list ends at `bvhpack:/packs/base/models/metaped_bounds_bvh.rpf` and has no anim evaluation config. **Rejected:** a module load failed and its initializer was skipped. There is no static initializer to skip; the record is created by the content mount.

### 15.14.2 Confirmed - the mounting thread and the getter are different threads

Run 72 added `GetCurrentThreadId` to the probes and to the registry guard:

| event | time (UTC) | tid | evidence |
| --- | --- | --- | --- |
| first guard trap (count 0) | 18:11:09.517743 | 296 | `probe first hit rva=0x21b8fa0`, `registry object write ... count=0 table=0x0` |
| first mount burst / count 299 | 18:11:17.803 | 284 | guard line, `name=platform:/levels/americas/map/minimap_maps.rpf` |
| `0x294` insert (count 305) | 18:11:18.086 | 284 | guard line at `rip=0x6fffefb27070` |
| last mount (count 2522) | 18:11:44.203 | 284 | guard line, `bvhpack:/packs/base/models/metaped_fragments_bvh.rpf` |
| first erase (2522 -> 2521) | 18:11:44.204 | 284 | guard line at `rip=0x6fffefb2b403` |
| anim getter `0x1d7b2e5` (ecx=2) | 18:11:46.410 | 288 | probe first hit, `rcx=0xdf80` |
| last trap (count 299) | 18:11:46.563 | 296 | guard line |

The getter (tid 288) runs **while** the drain (tid 284) is still erasing: the drain runs 18:11:44.204-18:11:46.563, the getter fires at 18:11:46.410. The `0x1d7b2e5` stack ends in the title's thread trampoline `+25=0x6fffed443e78` (RVA `0x63e78`), so the getter is executed by a title worker. The first and last guard traps on tid 296 (the very first insert and the final erase) show the content-system bookkeeping also touches the array from a third thread, but the sequences that append and truncate the array are the mount/teardown sequence on tid 284.

Run 66 differs only in pacing: after the count reached 2500 at 17:44:29.788 it stayed unchanged for 28 s (only reads), then appended the last 22 records as one burst at 17:44:57.673537 and immediately started the drain at 17:44:57.674940 (count 2521). In run 72 the mounts flowed continuously from 18:11:09.5 to 18:11:44.2 with no 28 s gap. The drain thus starts when the mount request list is exhausted, not after a fixed delay; the long quiet window in run 66 is a host/IO stall, and the `0x294` record is still present at the start of the drain in both runs.

### 15.14.3 Confirmed - the crash is a null bucket array in the activation catalog

The fallback chain at the crash is:

```text
0x141d7b220(ecx=2)
  -> 0x142bc2ff0 (cmp ecx,2)
     -> 0x142bc2f80            (probe fires; the enclosing pdata function is 0x142bc2ea0..0x142bc340a)
     -> 0x142bc2dc0
        -> 0x1458a8ac0(ecx=2, edx=[0x149251cd0]=2)
           -> fault at 0x1458a8b2a   mov rdi,[rcx+rax*8+0x20]
```

`0x14983c0c8` is the catalog count and `0x14983c0d0` the catalog table pointer. The guard/probe log records both at the getter:

```text
run 66: 17:45:01.896  rva=0x2bc2f80  rcx=0x2  rdx=0xdf80  count=0 table=0x0
        17:45:01.902  rva=0x2bc2dc0  count=0 table=0x0
        17:45:01.907  rva=0x58a8ac0  count=0 table=0x0
```

The disassembly of `0x1458a8ac0` shows the failure mode exactly. It first calls the index helper `0x1458a8c70`, which returns `-1` when `count == 0`; the caller's check at `0x1458a8ae1` (`cmp eax,-1; jz 0x1458a8b11`) does **not** return, because the shared target still computes the bucket from `edx = count << 4` (zero) and loads `[table+0x20]`. An **allocated** empty bucket array would make that read valid and the probe would walk empty slots and return `-1`; a **null** table makes it fault. The title's own empty-map contract therefore requires a non-null bucket array even when the count is zero.

Returning `-1` from the fault is not a fix: the caller `0x142bc2dc0` immediately does `mov rcx,rax; mov rsi,rax; call 0x145ec3ed0` and then reads `[rsi+0x20]`, so a null descriptor moves the fault to `0x142bc2ddc`. **The absent descriptor is not a tolerated state**: the lookup must return a descriptor for the requested type (the anim init dereferences it). This is why 15.14.4's remaining work is to find where the catalog is supposed to be populated, not to synthesize a miss.

The merge path that would populate it is `0x145ab1ce0` (clear) and `0x141da57e0` (merge) inside the fallback block; the merge is fed from a staging object (`0x145b24d90`, output buffer at `rsp+0x20`, selector `0x140075140() << 4` for the slot at `rsp+0x40`). The only caller of the bucket-array reserve `0x145b91a30` is `0x141da581c`, inside the merge; i.e., the catalog is only allocated when the merge has something to import. When the merge source is empty, the map stays `{count 0, table NULL}`, and the later lookup faults. Whether the staging source was emptied by the teardown, or was never filled because the mount path does not feed this map on this host, is the open question. Section 15.14.5's `type_count`/`type_table` guard fields (runs 73+) sample the map on every registry write, including the mount phase, so the next run distinguishes the two cases.

### 15.14.4 Observed - instrumentation sensitivity

The 6-probe run with `1d4c7e0:41`, `1d4d030:48`, `274a550:41`, `275aef0:41`, `2756e42:e8`, `1d7b2e5:48` broke startup: only `0x1d4c7e0` was hit (`rcx=0x147396980 rdx=0x1473b07b0 r8=0x173f880 r9=0x410`) and the process then took `0xc0000005 at victory.exe+0x1412e5 (read 0x1740000)`, before the loading screen. A later run with four probes also perturbed timing but reached the crash. Probes at mid-function addresses (`1d4d030`, `2756e42`, `21b8fa0`) are the risky ones; `1d7b2e5`, `58a8ac0`, `2bc2dc0`, `2bc2f80`, `2756e42` and `21b8fa0` were all used successfully in runs 66-72. Keep probes to one-shot sites with a verified instruction byte and prefer the page guard for the mount array over per-instruction probes.

### 15.14.5 Diagnostics and next

- The guard now logs `type_count`/`type_table` (the activation catalog) with every registry write, and honours `VICTORY_HOLD_DRAIN_MS=<ms>`: the first erase (RVA `0x274b403`) is held for that long before the guard returns. The hold is a timing experiment only; with the mount records still present the next run shows whether the getter's fallback rebuild can allocate/populate the catalog when the teardown is delayed.
- Removed after these runs: the long-lived data watchpoint (`VICTORY_TRACE_REGISTRY` / `arm_data_watch` arming path) that crashed under Rosetta with `unexpectedly need to EmulateForward on a synchronous exception`, and the `REG_TRACE`/`REG_PHASE` leftovers. The page guard, the one-shot probes, `VICTORY_SKIP_TITLE_INT3`, the structured crash dump and `dump_registry_miss` stay.
- Open: which thread signals tid 288 to run the getter (it was not waiting on the drain's completion - it fired inside the drain); whether the catalog was ever populated during the mount phase; and the 43 native PSO stage digests that still have no DXBC in the 63,625 spilled shader containers (the rendering blocker, separate from this fault).


### 15.14.6 Confirmed - holding the drain does not populate the catalog (run 73)

Run 73 (`/tmp/hold1.log`) added `VICTORY_HOLD_DRAIN_MS=6000`: the first erase trap holds its thread for six seconds before the guard returns. The drain held at `18:21:27.367514Z` and released at `18:21:33.369667Z`; the anim getter still fired at `18:21:35.654980Z` (tid 288, `rcx=0xdf80`) and the process still faulted at `0x58a8b2a` reading `0x20`. Every one of the 4807 guard lines sampled the catalog as `type_count=0 type_table=0x0`: the map was never populated during the whole mount phase, before, during or after the hold. **Rejected:** the empty map is produced by the teardown racing the getter. It is empty from the first trap to the last.

The getter follows the drain, not the mounts: in run 72 it fired 0.15 s before the last erase, in run 73 2.3 s after the release and just before the last trap. The title appears to signal the getter near the end of the unload. What matters for the fix is that the catalog is never filled while the mount records are still complete, so delaying their removal cannot help.

### 15.14.7 Observed - the rebuild entry cannot be probed (run 74) and a correction to 15.13

Run 74 (`/tmp/merge2.log`) added `41da57e0:41,45b24d90:56` to the probe list (RVAs, not VAs: `u32::from_str_radix` silently drops anything above 4 GiB, which is why the first attempt installed only three of five probes). With them installed the process died at `0x140139e6e` (RVA `0x139e6e`) within milliseconds of `install probes count=5`, before the loading screen - the same instrumentation perturbation as run 61. Both addresses are executed during early init, so the rebuild path runs at startup, not per lookup; but it cannot be instrumented without breaking startup.

Corrected disassembly, replacing the 0x142bc2ea0/0x142bc2f40 figures of 15.13: that region is int3-padded thunks, not a contiguous function. The real rebuild function is `0x142bc2f80`:

```text
142bc2f80 push rsi / push rdi / sub rsp,0x78
  zero the local staging buffer at rsp+0x20 .. rsp+0x70
142bc2fa0 call 0x142bc2f40              ; source object
142bc2fa5 mov rcx,rax
142bc2fa8 mov rdx,rsi                  ; rsi = local output
142bc2fab call 0x145b24d90              ; serialize source into output
142bc2fb0 call 0x140075140              ; selector, returns a byte
142bc2fb8 lea rcx,[rel 0x14983c0c8]     ; &catalog count
142bc2fc2 lea rdi,[rsp+rax*16+0x40]     ; staging slot
142bc2fc7 call 0x145ab1ce0              ; initialize/clear the slot
142bc2fcf call 0x141da57e0              ; merge slot into the catalog
```

So the only feed into the catalog is a *local* staging slot, and that slot is filled by `0x145b24d90` from whatever object `0x142bc2f40` returns. `0x145b24d90` never touches the mount registry. If `0x142bc2f40` returns an empty object, `0x145b24d90` produces an empty stream, the merge has nothing to import, and the catalog stays `{0, NULL}` - exactly the sampled state. The earlier reading that the merge source is `[0x147be5548]` came from those misaligned bytes and is **rejected**; the load seen just before the two calls is the global passed to `0x141da57e0` for its own bookkeeping, not the imported data.

`0x142bc2f40` is now the single decisive unknown. It sits between `0x2bc2f70` (a thunk that replaces its argument with global `0x147bde548` and jumps to `0x14079e350`) and `0x2bc2f80`; a page guard on the object it returns, armed from the rebuild entry, would name its fields without executing a code probe. **Unresolved:** what that object is supposed to contain and why it is empty here.

### 15.14.8 Diagnostics state after these runs

- Kept: the mount-registry page guard with `type_count`/`type_table` sampling, `VICTORY_HOLD_DRAIN_MS` (one-shot, first erase, default 0), the one-shot probes with instruction-byte verification and restore, `PROBE_STACK`, `VICTORY_DUMP_REGISTRY`/`_MISS`, `VICTORY_SKIP_TITLE_INT3`, and the structured crash dump naming module, RVA, access kind and the offending read.
- Removed: `VICTORY_TRACE_REGISTRY` and the long-lived data watchpoint that crashed under Rosetta (`unexpectedly need to EmulateForward on a synchronous exception`), and the `REG_TRACE`/`REG_PHASE` leftovers.
- Probe lists must use RVAs. Full VAs silently disappear (u32 overflow) and a run then looks as if a site was never reached.

### 15.14.9 Confirmed - clean official reproduction (run 75) and suite state

Run 75 (`/tmp/final1.log`) removed every diagnostic gate: no `VICTORY_PROBE`, no registry guard, no hold. It kept the established skip list `VICTORY_SKIP_TITLE_INT3=1dac734,1ddf97f`, `VICTORY_SPILL_SHADERS=1`, `VICTORY_CAPTURE=/tmp/cap-final` and a 1280x720 window, and launched through the repository's official `tools/macos/victory.sh run --execute ...` (the exact command `XboxGDKBackend` spawns, see `Sources/NapoleonCore/Backends/XboxGDKBackend.swift`). The result is unchanged:

```text
VIctory: unhandled exception 0xc0000005 at ...+0x58a8b2a (read 0x20: nothing mapped there)
VIctory: unhandled exception 0xc0000005 at ...+0x2d5f3e2 (read 0x10: nothing mapped there)
```

So the fault is not an artefact of the probes, the guard or the hold. `swift test` in Napoleon is green: 65 tests, 0 failures, including 17 `XboxGDKBackendTests`.

### 15.14.10 Unresolved at the end of this span

1. **Activation catalog population.** The catalog `{count [0x14983c0c8], table [0x14983c0d0]}` is `{0, NULL}` at every observation, mount phase included. The only writer path found is the rebuild at `0x142bc2f80`, whose staging buffer is filled by `0x145b24d90` from the object returned by `0x142bc2f40`; if that object is empty, the merge imports nothing and the catalog stays NULL. Probes on the merge entry break startup (run 74), so the next measurement must be a page guard on the object rather than a code probe. Until that object's intended content is known, there is no evidence-backed descriptor to register; synthesizing one is forbidden and would only move the crash.
2. **Native PSO shader linkage.** 43 native PSO stage digests still have no matching DXBC among the 63,625 spilled shader containers, and the checkout has no RPF reader (`shaders.rpf` starts `39 46 50 52`, 411,695,600 bytes). This is the rendering blocker and is independent of the catalog fault: a valid pipeline state needs the DXBC the title's own archive supplies, and the game cannot pass the loading screen to a frame without it.
## 15.15 2026-12-04 02:00-02:20 UTC runs 76-87 - the `0x294` record is valid, and the rebuild is serviced after the drain

The open question of 15.14.7 was whether the anim eval config record ever carries a usable status, or whether it is a placeholder with `+0x94 == -1` that the lookup would skip even when present. Run 86 answers it: the record is inserted with **flag `0x130`**. The empty staging object is therefore purely an *ordering* failure - the record is mounted valid, the content drain erases it with the rest of the transient batch, and only then does the deferred mode-2 rebuild run. The fault arithmetic inside the catalog get-or-create is confirmed, and a clean control with no instrumentation reproduces it (run 82).

### 15.15.1 Confirmed - the `0x294` record carries a valid status word when mounted (run 86)

Run 86 armed the mount-registry page guard with `VICTORY_PROBE='21b8fa0:48'` and `VICTORY_DUMP_REGISTRY=/tmp/vreg7` (singleton `0x14ecacae0`, page `0x14ecac000`). The "registry object write" line now prints the captured record's `+0x94` word as `flag`:

```text
02:17:56.879625Z registry object write rip=...0x2747070 at=0x14ecacae4 ... count=305 ... tag=0x294 flag=0x130 name=platform:/anim/evaluationcoordinatorconfig tid=284
02:18:22.484409Z registry object write rip=...0x274b403 at=0x14ecacae4 ... count=2522 ... tag=0x0 flag=0x9d9 name=bvhpack:/packs/base/models/metaped_fragments_bvh.rpf tid=284
02:18:24.669518Z last write trap (drain end)
02:18:24.684307Z first-chance 0xc0000005 at +0x58a8b2a (read 0x20: nothing mapped there)
```

The trap fires on the count store after the entry was built, and the capture reads entry `count-1` - index 304, the record just appended - so this is the record's own status word. `0x130 != 0xffffffff`, so the `cmp dword [rsi+0x94],-1 / jz skip` at `0x1d7b2f0` would have taken the assign branch at `0x1d7b2fc` if the lookup had seen the record. **Rejected:** the record is a placeholder like the inline fallback at `singleton+0x60` (tag `0x2aa`, flag `-1`). The transient record is a fully valid mount.

Timeline: mounted at T+36 s (run start 02:17:21.0), erased by the drain at T+61 s, and only ~2 s later the rebuild runs and faults. 5,269 write traps in the run.

### 15.15.2 Confirmed - the catalog lookup runs exactly once, after the drain (run 83)

Run 83 used a single probe, `VICTORY_PROBE='1d7b2e5:48'`, with no guard and no hold:

```text
02:10:13.992036Z registry lookup result rva=0x1d7b2e5 rsi=0x14ebd1500 gptr=0x14ebd14a0 rel=0x60 rcx=0xdf80 rdx=0xdf80 cap=3597 count=299 table=0x14ba806a0 guard_page=0x0 tag=0x2aa flag=0xffffffff name=
02:10:14.000773Z registry lookup context ... mount_count=299 tag294_index=-1 chain=0x1d7b2e5 0x31b7fce 0x63e78 0x4eaa05a 0x221c29c 0x2215eca 0x126014a9 0x127f0da3
02:10:14.00... first-chance 0xc0000005 at +0x58a8b2a (read 0x20)
```

One hit in the whole run. This is the mode-2 branch's lookup, so the catalog is not populated earlier by any partial build; it matches the guard samples of 15.14.6 that never saw `type_count != 0`.

### 15.15.3 Observed - the rebuild work item is queued at ~T+5 s but serviced much later (run 84)

`VICTORY_PROBE='5b43b00:48,31b7fc0:48,1d7b2e5:48'`:

```text
02:11:41.264178Z probe first hit rva=0x5b43b00 rcx=0x14eb3db20 rdx=0x20 r8=0x120 r9=0x1f tid=276
```

`0x5b43b00` is the only site that builds the 4-qword functor and calls `0x141c86590` with event id `0x26f1db5e`; it ran 5.1 s after start. Neither `0x31b7fc0` (the callback) nor `0x1d7b2e5` (the lookup) was reached in this run before it ended: the callback is genuinely deferred by the event/task system, not run at enqueue time.

The run did not reach the catalog fault. It ended at 02:12:10.95 with the Rosetta abort `unexpectedly need to EmulateForward on a synchronous exception x86_rip=0x6ffff217f059` (RVA `0x2d9f059`, exit 133) after ~3,500 submissions. This is the same class of Rosetta sensitivity as run 61; no probe was installed at that RVA. **Observed:** a one-shot probe can perturb the translated code enough to hit the Rosetta limitation on an unrelated path.

### 15.15.4 Confirmed - the catalog fault is not instrumentation-induced (run 82)

Clean control: no `VICTORY_PROBE`, no guard, no hold, unchanged skip list.

```text
02:09:18.010805Z first-chance 0xc0000005 at +0x58a8b2a (read 0x20: nothing mapped there)
  #0 +0x58a8b2a  #1 +0x2bc2dd6  #2 +0x2bc3008  #3 +0x1d7b315  #4 +0x31b7fce  #5 +0x63e78  ...
```

Same fault and stack as the instrumented runs. Frame `#1 = 0x2bc2dd6` is the return site of the `call 0x1458a8ac0` at `0x142bc2dd1`; the `0x2bc2ddc` seen in one earlier sample is a mis-unwind of the same frame (both runs 80/81 and this control show `0x2bc2dd6`).

### 15.15.5 Confirmed - diagnostics cleanup and bounded logging (runs 80-87)

- The `0x1d7b24e | 0x2d5f36a` handler used to log and `return EXCEPTION_CONTINUE_EXECUTION` **without restoring the stolen byte**, so the `int3` re-trapped forever: run 79 produced 29,646 lines at ~28/s and then died at an unrelated address. The block now logs at most 6 times and falls through to the shared restore + single-step path. Run 87 (`VICTORY_PROBE='1d7b24e:48'`) shows exactly one hit, 1,838 log lines and the ordinary catalog crash.
- Log caps: `0x1d7b2e5` full record 8 times plus every `tag=0x294` hit; its stack dump 2; `VICTORY_SAMPLE` chain 4. The sampler remains experimental: at `0x1d7b2e5` the caller is only reliable through the `.pdata` unwind; `[rsp+0x68]` held `0x0`, not a return address.
- Restore path verified: `probe installed ... before=0x48 after=0xcc`, one trap, and the instruction bytes were back to `48 89 f9 c5 f8 77` at `0x1d7b2ee` after the handler (run 78). All probe RVAs are below 4 GiB.
- Probes kept in the safe set: `1d7b2e5`, `31b7fc9`, `2bc2fa0`, `1d7b2f0/2fc/301`, `21b8fa0`, `5b43b00`. `1d7b24e/2d5f36a` are safe only with the restore path above.

### 15.15.6 Confirmed - final fault arithmetic for the empty catalog

```text
0x142bc2dc0  mov edx,[0x149251cd0]      ; 0xdf80
             mov cl,[0x149251ccc]        ; 2
             call 0x1458a8ac0
0x1458a8ac0  call 0x1458a8c70            ; find: count==0 -> eax = -1
             mov edx,[0x14983c0c8]       ; count = 0
             mov rcx,[0x14983c0d0]       ; table = NULL
             shl edx,4                   ; 0
             cmp eax,-1 ; jz 0x58a8b11
0x58a8b11    mov eax,edx                ; 0
             and edx,0xf                ; 0
             shr eax,4                  ; 0
0x58a8b1c    imul rax,rax,0x190          ; 0
0x58a8b23    add rcx,rax                ; NULL
0x58a8b26    lea rax,[rdx+rdx*2]        ; 0
0x58a8b2a    mov rdi,[rcx+rax*8+0x20]   ; read 0x20 -> AV
```

The find helper accepts `{0,NULL}`; the get-or-create path does not - it indexes the bucket table even when `count == 0`. Feed into that state:

```text
0x1d7b220(2) -> lookup tag 0x294 (miss, 299 mounts) -> 0x1d7b2e5 skip -> 0x142bc2ff0 -> 0x142bc2f80
   0x142bc2f40 returns the empty SSO string at 0x147bde548
   0x145b24d90 serializes it (empty)
   0x140075140 selects a 16-byte slot
   0x145ab1ce0 clears the catalog {0, NULL}
   0x141da57e0 merges the empty slot (nothing)
```

`0x147bde548` is in the file-backed part of `.data` but is zero on disk (`/tmp/image.bin`, RVA `0x7bde548`, 32 zero bytes), and its only writer `0x142bc2f70` is called only from the skip branch at `0x1d7b2fc`. With the tag absent, no other path can make the catalog non-empty. **Hypothesis:** the title expects the queued rebuild to run before the content drain removes the transient batch; it is not relying on a persistent mount reference. **Unresolved:** what the work item at event id `0x26f1db5e` waits on (`0x14258d750` node, byte `+0xc8 = 5`) and why it is serviced only after the drain.

### 15.15.7 Next

1. Name what releases the deferred rebuild: a one-shot page guard on the task node's page (not a long-lived data watchpoint) with the node address taken from `0x14258d750`'s return.
2. Find the intended reference holder of the anim eval config mount between insertion and drain (the animation system's mount handle), to decide between making the item run earlier and keeping the record alive.
3. Rendering blocker unchanged: 43 native PSO stage digests still have no DXBC among 63,625 spilled containers. `shaders.rpf` (411,695,600 bytes, first bytes `39 46 50 52`, i.e. ASCII `9FPR`, the reverse of `RPF9`) still has no parser.

## 15.16 Runs 88-90: the deferred task node, the event deferral, and the drain/rebuild race

### 15.16.1 Confirmed

- `0x141c86590` is a generic task-enqueue dispatcher with **2,074 direct call sites**; the
  node constructor `0x14258d750` has **6**. The node a given call builds is therefore
  identifiable only by its caller frame, not by the generic site at `0x1c865cc`.
  The only caller that builds the mode-2 callback is the registration thunk
  `0x145b43b00` (`lea r9,[rel 0x1431b7fc0]` at `0x145b43b0e`), which calls
  `0x141c86590` at `0x145b43b3a` (return `0x145b43b3f`, `edx=0x26f1db5e`, `r8d=0`) and
  then `0x141549b40` with the event registry at `[0x149844898]+0x628/+0x630`
  (`r8d=0xa599b5cb`).
- `0x1c865cc`'s original byte is `0x48` (second byte of `mov rdi,rax`,
  `48 8b fa`), verified by `/tmp/imgdis.py` (file offset for `.text` is RVA - 0xc00,
  not RVA - 0x1000). The page guard armed from that probe traps reliably and no
  longer self-corrupts the code (runs 89-90).
- The enqueue tail writes `[node+0xd8] = [ctx+0x120]` at RVA `0x1c8669a`
  (`ctx` = return of `0x1412ec210`, i.e. TLS `[gs:0x58] -> [-> [..]] -> [+0x128]`),
  and the constructor stores `esi` at `node+0xdc`.
- Run 89 (`VICTORY_PROBE='1c865cc:48'`, no caller filter): the first hit armed a
  generic node `0x14eac5f00` / page `0x14eac5000` at T+10.46 s
  (`temp=77fa730100000000a0ccb5f0ff6f000080433eedff6f000080433eedff6f0000`,
  `state=05`). 74 touches followed: write of `+0xd8` at `0x1c8669a`, then worker
  writes of `+0x74`/`+0xc8` at RVA `0x3eccc7a`/`0x3eccc7e` and reads at RVA
  `0x500975a`/`0x5009761` (`+0x80`/`+0x88`); the guarded page went cold at
  T+12.06 s. The catalog AV at `0x58a8b2a` still occurred, at T+~41.7 s, unchanged:
  that node was unrelated.
- Run 90 (same probe plus caller filter `[rsp+0x98] == base+0x5b43b3f`): the first
  eight hits had the same-family return addresses `0x6ffff2f2171f`, `...176f`,
  `...17bf`, `...180f`, `...185f`, `...18af`, `...18ff`, `...194f` (0x50 apart), i.e.
  one-shot static-registration thunks. The ninth hit matched the event thunk and
  armed on the *event* node `0x14eb73670` / page `0x14eb73000` at T+11.87 s:
  `temp=77fa730100000000c07f59f0ff6f000080433eedff6f000080433eedff6f0000`,
  `state=05`, `event=5edbf126`, `owner=20d6ac4e010000007000000000000000`, tid 276.
  Seven writes to the node were logged within the first 0.2 s (`+0xd8`, `+0x130`,
  `+0x110`, `+0x170`, `+0x150`, `+0x1b0`, `+0x190`, `+0x1f0`) and the polled state
  became `00`; the worker read `+0x80`/`+0x88` hundreds of times per 100 ms.
- The `+0xdc` field of the event node held `0x5edbf126`, **not** the registration id
  `0x26f1db5e` passed to `0x141c86590`; the constructor's `[+0xdc]=esi` field is a
  derived id/hash, or `esi` differs at constructor entry. Field meaning remains open.
- Run 86 is the clearest ordering datum: the tag-`0x294` mount record was inserted at
  T+47.6 s (`count=305`, `flag=0x130`, name
  `platform:/anim/evaluationcoordinatorconfig`), the mount table's bulk erase ran at
  T+75.4 s (count 304->300 at `rip=0x274b403`), and the catalog AV at `0x58a8b2a`
  followed immediately (T+75.5 s). The deferred rebuild therefore does not fire at a
  fixed wall-clock delay; its fire time tracks runtime progress (I/O / content drain).

### 15.16.2 Observed

- Run 88 (`VICTORY_PROBE='1c865cc:dd'`): the guard armed at T+4.3 s and the very next
  fault was a *write* at `+0x1c865cc` (`at=0x12a2d7047`), i.e. the handler resumed
  into `0xdd`. Cause: my ad-hoc offset (`rva-0x1000`) is wrong for `.text` (raw delta
  0xc00), so `0xdd` was read from the wrong file position. The **second tuple value is
  the byte the handler restores over the breakpoint**, so a wrong value rewrites the
  instruction. Rejected as instrumentation error; the true byte is `0x48`.
- The event node is not merely dormant: within 0.2 s of arming, its page was read
  hundreds of times per 100 ms at RVA `0x500975a`/`0x5009761` (reading `+0x80`/`+0x88`)
  and one poller wrote `+0x74`/`+0xc8` at RVA `0x3eccc7a`/`0x3eccc7e`. A page guard
  trapping every one of those touches is far too hot for Rosetta.
- Run 90 ended at T+12.07 s with
  `rosetta error: unexpectedly need to EmulateForward on a synchronous exception
  x86_rip=0x6fffed521ef8 arm_pc=0x20225d668 num_insts=3 inst_index=2`
  after 768 logged touches, before the catalog AV. This is the same failure class as
  runs 61/84: a hot `PAGE_GUARD` + TF single-step probe is not viable on a queue node.
- The node's page is shared: touches at `+0x130`, `+0x150`, `+0x1b0`, `+0x730`,
  `+0x770` are writes to neighbouring allocations on the same 4 KiB page, not to node
  fields (the node is 0x100 bytes). Any page guard on the node necessarily traps the
  neighbours as well.

### 15.16.3 Rejected

- Node-level page guarding as the way to find what releases the deferred rebuild: the
  queue services its nodes immediately and polls the node's owner/index hotly; the
  guard storm distorts and then aborts Rosetta.
- Probing `0x1c865cc` without the caller filter: the site is generic (2,074 callers).
- Reading the node `+0xdc` as the raw registration event id: it is not.

### 15.16.4 Next

1. Stop instrumenting the node. The deferral is in the *event* registered by
   `0x145b43b58` (`0x141549b40`, key `0x26f1db5e`, id `0xa599b5cb`), not in the node.
   Audit that event: who signals it at drain completion, and in which order the
   transient mount records are erased relative to the signal. The observer must stay
   off the hot queue page (e.g. a one-shot guard on the event object, or a probe in
   the title's signal path).
2. Decide the legitimate fix from that ordering: either the drain must not erase a
   record whose deferred consumer is still pending (reproduce the title's reference
   lifetime), or the consumer must run before the drain. No fabricated catalog entry,
   no delayed drain, no skipped lookup.
3. `shaders.rpf` is still unparsed; see 15.17 (header now validated against the
   observed 64-byte layout; TOC is block-encrypted).

### 15.16.5 Handler cleanup and verification (12-04 09:20 UTC)

**Confirmed by inspection after the edit; both builds are clean.**

- Removed the rejected task-node page-guard scaffolding from `crash.rs`: the
  `TASK_NODE`/`TASK_PAGE`/`TASK_TRAPS`/`TASK_REARM`/`TASK_LOGS` statics,
  `task_guard_page`, its dispatch arm in the `0x8000_0001` branch and its
  single-step re-arm. The enqueue site `0x1c865cc` now only logs `ret`, capped at
  eight lines, so the deferred rebuild's enqueue time still appears in a run log
  without guarding a shared queue page (the run-90 Rosetta abort).
- Fixed the stale documentation: the `install_probes` doc block had been left
  above `sample_spec`, producing an `unused doc comment` warning; the
  `SAMPLE_BUSY` comment moved inside the `thread_local!` item (its doc comment
  could not attach to the macro invocation). All diagnostics-only statics are now
  `#[cfg(feature = "diagnostics")]`, and `EXCEPTION_SINGLE_STEP` is imported only
  with the feature.
- Probe install (`0x142b8fa0`-family, `VICTORY_PROBE`): reads the original byte,
  leaves skip-listed `int3`s intact, logs `probe installed` with `before`/`after`.
  The probe byte is written with a one-byte `VirtualProtect` that restores the
  original protection and flushes the instruction cache each time; the second
  tuple value is the byte the handler restores, so it must be the true original
  instruction byte (run 88's `0xdd` was a self-inflicted write fault).
- Original-byte restore and single-step: the probe first hit restores `*original`,
  sets `EFlags.TF`, records `PROBE_PENDING`, and resumes; `EXCEPTION_SINGLE_STEP`
  re-inserts `0xcc` at `PROBE_PENDING` and clears TF. The single-step branch order
  is data watch (`WATCH_ADDR`, clears `Dr7`/`Dr6`), registry object page
  (`REG_REARM`), ScriptStore page (`GUARD_STEP`), then the probe.
- Skip list (`VICTORY_SKIP_TITLE_INT3`): `install_probes` never patches a listed
  RVA; a title `int3` there is logged and resolved one-shot by restoring the
  original byte (when the RVA is also probed) or advancing `Rip` by one (not
  probed). Every step-over is logged so a patched run is never silent.
- Hardware watchpoints: `arm_data_watch` writes DR0/DR7 (len 4 = `0b11` at bits
  18-19, write watch, local enable bit 0) through `Get/SetThreadContext`; the
  `EXCEPTION_SINGLE_STEP` arm with `Dr6&1` logs the first write to the watched
  key, disables DR7 bit 0, zeroes `Dr6` and the watch, and clears TF. The unused
  `arm_key_watch` was deleted.
- `rustfmt --edition 2024` over `crash.rs`; `cargo build --release -p victory
  --target x86_64-pc-windows-gnullvm` and with `--features diagnostics` both
  finish with no `victory-loader` warnings (the only remaining warning is the
  pre-existing `victory-gpu` `native`/`STUB_DEVICE_QUERY` dead code).

## 15.17 RPF9: the shader archive, its cipher, and the 43 native PSO stage digests (12-04 15:10 UTC)

### 15.17.1 Confirmed: the archive format and cipher

- `shaders.rpf` (411,695,600 bytes) is a genuine `RPF9` archive. Its 64-byte
  header is plaintext and reads `payload_start 0x8640`, `split 0x8620`,
  `trailer_size 0xa0`, `archive_id 0xefb33e670d31e3f9`, `gen_word 0x47a00`,
  `gen_const 0x150`, version `(5, 1)`, `entry_count 3`, `key_id 0xda72573e`,
  `flags 0x90f01`, `alignment 0x10`. The TOC is the CBC ciphertext
  `0x40..0x8640` (34,304 bytes, 16-aligned), decrypted with the fixed IV
  `c17aad4c53d60efad601d6aeba5fc60e`.
- The cipher is the one described by the public forge9 notes: 128-bit tags,
  13 rounds of four T-table lookups per word, 60 round-key words, and the
  final byte permutation through the key's own 16 S-boxes. **The first
  decryption attempts were wrong because they used the tables' input S-boxes
  for that final permutation; the per-key output S-boxes at key-blob
  `+0xF4` are the correct ones (Rejected: table S-boxes for the output).**
- The game's cipher data sits in the executable at file offsets
  `0x066E4940` (key 0, size `0x10F4`), `0x066E5A60` (key 1), then stride
  `0x1100` through key 21; the T-table bank is the `0x5000` bytes at
  **`0x06035D30`** (16 permutations of `0..=255`, then 16 T-tables whose
  four per-word taps span rank 32 over GF(2)). Of the nine 16-permutation
  runs in the image, only this one passes the word-span rank test; the other
  eight (`0x603AD30`, `0x603FD30`, `0x60B59E0`, `0x60BA9E0`, `0x60BF9E0`,
  `0x60C49E0`, `0x60C99E0`, `0x60CE9E0`) have 8-bit word spans and are not
  the cipher tables. The earlier rank-27..31 readings were a broken basis
  selection, not evidence against `0x6035D30`.
- Key index 6 opens this archive (the documented slot for `shaders.rpf` in
  the public notes), which also validates the key order in `keys.bin`.

### 15.17.2 Confirmed: the three entries of `shaders.rpf`

| # | offset | stored | decoded | magic | content |
|---|---|---|---|---|---|
| 0 | `0x9000` | 271,048,480 | 271,048,467 | `SGD5` | shader database: 11,018 vertex, 10,944 pixel, 195 geometry, 2,647 compute shaders; 910 effects |
| 1 | `0x10579000` | 137,521,488 | 275,540,780 | `PS\0\t` | pipeline cache: 25,471 graphics records, 2,693 compute records, 54,576 blobs, 21,522 programs; 31,120,020 blob bytes, 240,894,464 program bytes |
| 2 | `0x10287000` | 3,086,896 | 3,086,891 | `SGD5` | shader database: 500 vertex, 1,157 pixel, 42 compute shaders; 22 effects |

- Entry 0 and entry 2 are raw (`stored == decoded` padded to 16). Entry 1
  is a chain of zlib streams whose 64 KiB parts end 16-aligned inside its
  stored span; inflating all of them yields exactly 275,540,780 bytes.
- Entry 1's pack is the format `crates/victory-game/src/shaderpack.rs`
  already parses: driver `0x65F41EDD`, compiler `930.048.020`, fingerprint
  `0x7efb73d13c391cf` (the same fingerprint as the SGD5 headers). Its
  graphics records hold the per-stage program indices and the stage metadata
  blobs, and each stage metadata blob carries tag `0x43` followed by the
  stage's 16-byte digest, exactly as `pipeline.rs`'s `digest` walk expects.

### 15.17.3 Confirmed: all 43 native PSO stage digests resolve to real DXBC

The 43 unique stage digests dumped from 40 native graphics pipeline
descriptions (`/tmp/pso1/pso-*/stage_[ab].bin`, tag `0x43`) **all occur
verbatim inside unpacked shader containers of entry 2**, the small SGD5
database. Entry 0 contains none of them. Scanning entry 2's shaders and
matching each digest against the unpacked container resolves 43 of 43:
22 are vertex-stage shaders and 21 pixel-stage shaders. This corrects the
earlier claim that they had no matching DXBC among the spilled containers:
the spill set simply never contained this database.

Each digest is *inside* the DXBC container, not in its header checksum or
its filename; the match offsets are `0x17c..0x2e0` in the containers. The
pipeline pack's record `+0x10` vertex hash is the SGD5 hash of the same
shader (e.g. digest `dfa41dd2...` ↔ `0xe53a588d1419f69e`), so a pack record
and its stage metadata identify the source container without any guessing.

| stage digest | SGD5 hash | stage | name |
|---|---|---|---|
| `dfa41dd22aa09b6d99d7fe910f7b0e7d` | `0xe53a588d1419f69e` | vertex | `VS_TransformUnlit_IM_bb49edb0_Wrapped` |
| `27e7873917c003c91ef65434b2bc69cb` | `0x2fa95746d10c9f55` | vertex | `VS_Blit_f0d2c907_Wrapped` |
| `ef2594ee061714eb52fe6bc9e845da6c` | `0x56525fad47337dfa` | vertex | `VS_Blit_a250f417_Wrapped` |
| `e33e733ca1a2fe3fed99bd45421b046c` | `0xed4ef48cb4777912` | vertex | `VS_Blit_020a423f_Wrapped` |
| `903b71572235f771cc3d56d82dca4eb0` | `0xe2af8063e7940353` | vertex | `VS_Blit_6e5520d1_Wrapped` |
| `1c9ce1f1de559b61da7a6deab20e965b` | `0x28d3f2e44614f367` | vertex | `VS_BlitWorldNull_f2baa29c_Wrapped` |
| `d7b17e5dfee2040da1fc6ccb638b4e05` | `0x4c02d4aea576ec6` | vertex | `VS_BlitInteriorStencilQuads_7997295e_Wrapped` |
| `8764587d7891f493a6abaea4b593325c` | `0x2fdbfdf538cc06cd` | vertex | `VS_BlitWorld_f2baa29c_Wrapped` |
| `a4cb3f85b03c0ef2d39c6a8f283eb00d` | `0x213598d891f6295e` | vertex | `VS_Blit_cc340c69_Wrapped` |
| `664dca566429926d3fecd58acbdbd5ae` | `0x7c59ad347eaac043` | vertex | `VS_Blit_6fb26b7c_Wrapped` |
| `9d487126190b0824cc00d27fded5d898` | `0xe82a818bdd854111` | vertex | `VS_screenTransformFSQ_a250f417_Wrapped` |
| `da2430823349b7bdc58d2b5df84ed71a` | `0x7edf13bf180f5beb` | vertex | `sga_dr_vs_pos_color_feff6b5f_Wrapped` |
| `04cf10b425938ecca5b19f2ae14592ab` | `0xdfdef2ca175645d2` | vertex | `sga_dr_vs_pos_color_tex_c32788bc_Wrapped` |
| `e6c8503ef7f4c058562cfa95456107b3` | `0xc8d52c32a5f494da` | vertex | `sga_dr_vs_pos_feff6b5f_Wrapped` |
| `b2379f0b351ae9f9a133e34ab897f5cb` | `0x56ea7b53ce8a5ec4` | vertex | `VS_QrCode_a769d4a8_Wrapped` |
| `853a689c7c7538d65cf1176a9bb18db0` | `0x3ccb13f90caf38d6` | vertex | `VS_Bink_a55b8f10_Wrapped` |
| `f6f59643ed9329441adc8cf5565bd4b9` | `0xd81f7b63d7cc994e` | vertex | `VS_Bink_e9aa19fd_Wrapped` |
| `0ab77f42f13a962a6ff3d0d989f30dc7` | `0xc84b06ff3c7b11af` | vertex | `VS_Bink_47ebf39d_Wrapped` |
| `475af222c64f6f1446fc414bdd46ce69` | `0x5aff580806b90776` | vertex | `VS_Bink_0573489d_Wrapped` |
| `a89eea3aedbd64bb196b084b0c452779` | `0x5622cd44e59138d0` | vertex | `default_vs_dd820410_Wrapped` |
| `1fe9a6a184bfd0a686141bb130ac95ff` | `0xbcaa13fe9fc7ee8c` | vertex | `default_vs_f334d848_Wrapped` |
| `763a2048bc5c98905caee4c6efbfa8e3` | `0xfe4d3928ec989f56` | vertex | `VTexTG_a43f54bc_Wrapped` |
| `2e8d72b498ce9684536470b5f1a8e71d` | `0x1f3b5212b70de0cd` | pixel | `PS_TexturedUnlit_IM_bb49edb0_Wrapped` |
| `7ad2700d812d77d1bccee6a29b79d191` | `0x211c27f86c648149` | pixel | `PS_Blit_f0d2c907_Wrapped` |
| `4db2596e7e7182688a42b8acaf9fffd9` | `0x897b256653c22fbb` | pixel | `PS_BlitHDRGameScreenshotToSRGB_020a423f_Wrapped` |
| `b8e1f7f9f90f9d2198eca2e382969b5a` | `0x95701efbfbaf5bcb` | pixel | `PS_BlitColour_6e5520d1_Wrapped` |
| `a629f87af2d9402ba361e61aedcf4207` | `0xc41ccf6e195c699` | pixel | `PS_BlitDiffuse_f2baa29c_Wrapped` |
| `b25a5fbce19509282d5526a7c69228c2` | `0xb5bbb99051d47c1f` | pixel | `PS_DownsampleMinDepth_cc340c69_Wrapped` |
| `0e839256bb588f72f0a95793467d2315` | `0x759a3a82196aa120` | pixel | `PS_DownsampleMaxDepth_cc340c69_Wrapped` |
| `c23d528f6554e8780d473e17c90b3413` | `0xbbce56fb60ee083e` | pixel | `PS_DownsampleMinMaxDepth_cc340c69_Wrapped` |
| `006f63ff367951f66f652cc0af023064` | `0x5673d41dec91d188` | pixel | `PS_Copy_SRV_To_Depth_6fb26b7c_Wrapped` |
| `3741760c7c44a4496f412baaa9a65f85` | `0x6d9adf16c49fcbf5` | pixel | `sga_dr_ps_feff6b5f_Wrapped` |
| `b2e813c0805d55cf8c1656ea3e1a1f52` | `0xa444aed479b05d3b` | pixel | `default_ps_tex_c32788bc_Wrapped` |
| `c33319b1badbd2ed0f96054f056d58ae` | `0x90b3a537b3c1fd2c` | pixel | `PS_QrCode_a769d4a8_Wrapped` |
| `b31fdc04926ce5a1b592324b1f29f77a` | `0x13e658a24f61d6b1` | pixel | `PS_Bink_a55b8f10_Wrapped` |
| `de0f683b503d32eef4c753b926ca3b3a` | `0xc10ce7baf96e8957` | pixel | `PS_BinkNoAlpha_e9aa19fd_Wrapped` |
| `2f911d7605a2881e90c6431e0628c95e` | `0x5fc3ef7b370c7763` | pixel | `PS_BinkHDR_47ebf39d_Wrapped` |
| `8a33bb81dad3c57274fd786e81787060` | `0xb551adffda5c67f8` | pixel | `PS_BinkHDRNoAlpha_0573489d_Wrapped` |
| `9a3834561bb7c9c104005245db46a854` | `0xa3b7ce69d911d150` | pixel | `ps_linear_write_dd820410_Wrapped` |
| `5e9d9dbb4736554c13f6d6e9a6e8444c` | `0xe84a9788ad022802` | pixel | `ps_srgb_write_dd820410_Wrapped` |
| `6b8ec3a09ef7e9267c97f44404930a87` | `0xbd2fe7dc23e10e87` | pixel | `ps_blend_linear_write_f334d848_Wrapped` |
| `378abb8be659a7538a0ef44aa1e32225` | `0xe3ebf287ec38e439` | pixel | `ps_blend_srgb_write_f334d848_Wrapped` |
| `b2ca338239bd48f1af6ae20ec45772da` | `0x7f539c9e8bbd2d9c` | pixel | `FTexTG_a43f54bc_Wrapped` |

### 15.17.4 Confirmed: the reader

- Added `crates/victory-game/src/rpf9.rs`: a read-only, bounds-checked
  parser that never copies the archive. It parses the 64-byte header, finds
  the column directory by its run of known column ids, decrypts the TOC with
  supplied tables and the first working key, locates the 24-byte (or 20-byte
  compact) record table by scanning for non-overlapping in-bounds payloads,
  attaches the name hashes, and reads one payload at a time (raw or the
  zlib chain). Everything is checked against `payload_start`, the trailer
  boundary and a 1 GiB decoded-size cap.
- Added `crates/victory-game/examples/rpf9_list.rs` to list entries, extract
  one entry, and resolve digests through the SGD5 databases an archive holds.
- Added `crates/victory-game/examples/sgd5_scan.rs` to scan an SGD5 database
  and match/dump containers by digest.
- The Rust reader reproduces the Python prototype exactly: same header, same
  three entries and sizes, and the 43 extracted containers are **byte-identical**
  to the Python extraction (`cmp`). `cargo test --release -p victory-game`:
  20 passed.
- Unit tests cover header bounds, record and compact-record decoding, key/table
  size checks and zlib stream heads. The cipher tables and keys are the game's
  own data and are not committed.

### 15.17.5 Observed and next

- With the archive parsed, the source container for a native PSO stage can be
  taken from the title's own `shaders.rpf` (entry 2 has all 43; entry 0 has the
  24,804-shader general set) instead of the research-only `VICTORY_SHADER_SOURCES`
  scaffold. Wiring that lookup into `pipeline.rs` needs the cipher tables and keys
  at runtime; the honest source is the mapped executable (the same offsets above,
  or a structural scan), not a shipped copy of the data.
- Still open: the activation-order fault of §15.16 (the transient tag `0x294`
  mount erased before its deferred catalog build), and the hull/domain/geometry
  translation that drops the five-stage pipeline regardless of source availability.


### 15.17.6 Observed: pointing `VICTORY_SHADER_SOURCES` at the extracted containers changed nothing

- Run at 09:52 UTC (`/tmp/src1.log`) with `VICTORY_SHADER_SOURCES=/tmp/shaders-rpf/sources`,
  spill off, diagnostics on: **zero `native graphics pipeline` lines**. The
  console `DeserializeGraphicsPipelineStateX` slot is never reached, so the 43
  sources were never read. The run behaves exactly like the control (24-30 fps,
  2 draws/frame, one drop, the title's `0x80000003` at `0x1dac734` and the
  WER/dbghelp `0xc0000005` at `dbghelp.dll+0x1d549`). Resolving the digest
  sources is correct and verified, but it is not on the active path yet.
- The active drop is a **compute** stage:
  `shader does not translate; its pipelines' draws are dropped stage="compute"
  hash=795e737d291a19fe error=not a DXBC container` at 09:52:06.24 UTC, after 68
  shaders translated. Every frame line repeats `dropped 1 without a host
  pipeline`.
- That shader's container is spilled at
  `.../cache/shader-containers/79/795e737d291a19feb21d53a8e72511d55273c20efbf04e9b29dfba72a6f6ff33.bin`
  and is **28 bytes**:

  ```text
  00 cf 05 40 02 01 09 6c 00 00 00 00 80 00 01 00
  01 00 00 00 43 03 2c 40 8c 00 00 00
  ```

  Its first dword is `0x4005cf00`, a machine state blob (the native graphics
  state blob opens `0x4005d800`). `create_compute` reads the console description
  with the PC `ComputeHead { root, stage: Bytecode }` layout, so it takes the
  state blob at `desc+0x08` as shader bytecode; the real native programs and
  their stage metadata lie elsewhere in the console record. This is the same
  class of mistake the graphics path had before `dump_native_pso` decoded its
  0x68-byte pointer/size record.

### 15.17.7 Next

- Dump the console compute description the way `dump_native_pso` dumps the
  graphics one: 8 qwords of the record, with page-checked dereferences of the
  pointer/size pairs, then walk the stage metadata tags (`0x41`/`0x42` advance
  32, `0x43` gives the 16-byte stage digest) and resolve the digest through the
  SGD5 compute shaders (entry 0 has 2,647, entry 2 has 42). Matching sources
  exist for the graphics pair; a compute match is the next thing to verify.
- Do not guess the record layout from the 28-byte state blob alone, and do not
  feed it to the translator: the translator's rejection is correct.


### 15.18 The console compute description (Observed, run at 10:11–10:17 UTC)

Diagnostics (`VICTORY_DUMP_NATIVE_CS=<hash prefix>`, read in `create_compute`) show the
description is **not** a PC `D3D12_COMPUTE_PIPELINE_STATE_DESC`. The title passes a
pointer/size record, and the PC reader at `+0x08`/`+0x10` takes the first blob as
the compute shader. That blob is the 28-byte native state (`0x4005cf00` tag), so the
translator correctly reports `not a DXBC container`; the logged `hash=795e737d291a19fe`
is the BLAKE3 of those 28 bytes, not a game hash.

The captured description (`/tmp/pso-cs1/cs-failing/desc.bin`, run 10:14 UTC) is:

```text
+0x00 0x0000000026366c30   (root/signature handle; other compute descs 0x05604540)
+0x08 0x000000014af02d80   +0x10 0x000000000000001c   (28-byte state blob)
+0x18 0x000000014af0390c   +0x20 0x0000000000000014   (20-byte blob)
+0x28 0x0000000f14e80d00   +0x30 0x0000000000000900   (2304-byte native program)
```

- **Confirmed:** `+0x28`/`+0x30` point at real RDNA2 compute programs (first dwords
  `8b6980d5`, `306180d5`, `5e9980d5`, `775080d5`, `d4df80d5`; 2304, 3264 and 4224
  bytes in six dumps). The 20-byte `+0x18` blob begins `00 23 6e 92 03 00 00 00`
  and is not a `0x43` stage-metadata tag. The desc as read is only 0x38 bytes; the
  graphics console record is 0x68, so pairs at `+0x38`/`+0x48` are likely present but
  were not dumped.
- **Rejected:** the 28-byte state blob is not the compute shader and must not be
  translated or fed to `emit`. The six dumped programs are native code, not DXBC; they
  are evidence for the description layout, not sources.
- **Hypothesis:** one of the not-yet-dumped pairs (`+0x38` on) holds the stage metadata
  whose `0x43` tag carries the 16-byte digest, exactly as the graphics stages do. That
  digest should resolve through SGD5 entry 0 (2,647 compute shaders) or entry 2 (42),
  whose sources `rpf9_list` already extracts. Only then can `create_compute` translate a
  real source instead of the state blob.

The dump switch is diagnostics-only (`VICTORY_DUMP_NATIVE_CS`); the release build is
unchanged and still drops the compute draws. Next: dump 0x68 bytes of the record and the
pairs at `+0x38`, `+0x48`, walk the tags for the digest, and check it against the SGD5
compute databases.

### 15.19 The compute description resolves through SGD5 (Confirmed, run 11:01–11:18 UTC)

The console compute description is the graphics 0x68-byte shape, not 0x38. Dumping
`committed(desc, 0x68)` and every committed pair gives (last of six, 11:05 UTC):

```text
+0x00 0x00000000262c83c0   (root/signature handle)
+0x08 0x000000014af02d80   +0x10 0x000000000000001c   (28-byte state, tag 0x4005cf00)
+0x18 0x000000014af0390c   +0x20 0x0000000000000014   (20-byte blob)
+0x28 0x0000000f15080d00   +0x30 0x0000000000000900   (2304-byte native program)
+0x38 0x000000014af03920   +0x40 0x00000000000000f8   (248-byte stage metadata)
+0x48 0x000000014d2b7880   +0x50 0x000000014d2b74c0   (two pointers, not ptr/size)
+0x58 0x3d5353aef3626753   +0x60 0x00000000262c83c0
```

- **Confirmed:** `+0x38/+0x40` is the stage metadata. It begins with a 20-byte header
  (`03 04 00 00 e4 00 00 00 30 03 00 00 00 00 00 00 00 00 00 00`), then tag records at
  `+0x14` with a 32-byte stride: `0x41` at `+0x14, +0x34, +0x54`; `0x42` at
  `+0x74, +0x94, +0xb4`; **tag `0x43` at `+0xd4`**, whose `+0x04` is the 16-byte
  stage digest, and the blob ends at `+0xf8`. The graphics walker starts at `+0x10`;
  the compute blob's tags start at `+0x14`, so `stage_digest` tries both and finally
  the last `0x43`-tagged record. Every read is bounds checked.
- **Confirmed:** six captured computes (BLAKE3 `795e737d291a19fe`) carry six distinct
  stage digests. All six resolve in `shaders.rpf` entry 0 **slot 5 compute** via
  `sgd5_scan` (offset `+0x14c` in each container's DXBC `HASH` chunk):

```text
f7140cf7fed3e5ec867dcfe5fdadd696 -> hash 0x94da7da3ecce622a CS_BakeLUT_2DBezier_2Segment_LinearShaper_1cec76ec_Wrapped
d4dfeffda774feef33b952b6667e6ed8 -> hash 0x3dfac13c147e9262 CS_BakeLUT_2DBezier_4Segment_LinearShaper_1cec76ec_Wrapped
775023bd41c70afacde8ea46ac49e0ea -> hash 0xabfc322650468765 CS_BakeLUT_2DBezier_3Segment_LogShaper_1cec76ec_Wrapped
5e996e644b085b75f1d5ae3d25b73fb5 -> hash 0xa1d9c1dae3b5cb8c CS_BakeLUT_2DBezier_2Segment_LogShaper_1cec76ec_Wrapped
30619997cdb11eaa05217a94fc2020d0 -> hash 0x97fe330bf762d69 CS_BakeLUT_2DBezier_3Segment_LinearShaper_1cec76ec_Wrapped
8b6965e52128e0a9e7c3ba902dfaf008 -> hash 0x2ae0b96e0300f19e CS_BakeLUT_2DBezier_4Segment_LogShaper_1cec76ec_Wrapped
```

- **Confirmed:** the digest is the DXBC `HASH` chunk's 16 bytes, not the SGD5 shader
  hash. The shader hash is the descriptor's `+0x58` u64 (for the first captured
  pipeline `0x3d5353aef3626753` resolves to `CS_LUT3DBakeColorGradingAdjustments...`,
  whose digest is `549cd958f6c2f543923f65b93eafe69e`); `+0x58` is not the digest and
  is not a pointer.
- **Confirmed:** `crates/victory-game/examples/sgd5_compute_sources.rs` extracts every
  compute container by parsing the DXBC chunk table and reading the `HASH` chunk. Entry
  0 yields 2,647 shaders / 2,638 unique sources; entry 2 yields 42 (all unique against
  entry 0's set). The sources are written as `<digest>.dxbc` (62 MB together).
- **Confirmed:** `create_compute` now keeps the PC read for a real `DXBC` container but,
  when `VICTORY_SHADER_SOURCES` is set (diagnostics only), resolves the `+0x38` digest
  and hands the archive's own DXBC to the translator. The first run with all sources
  created **56 compute host pipelines**, zero compute translation warnings, and the
  frame report is now 3 draws/frame, dropped 0 without a host pipeline (run 11:18 UTC).
  The release build is unchanged: only the `diagnostics` build substitutes.

- **Unresolved (graphics):** the active `create_graphics` path still receives, for two
  vertex pipelines, a 396-byte blob with magic `0x4005d808` (BLAKE3
  `7f99764cd5ce1592`, `65868334becf7624`). These blobs contain no `DXBC`/`DXIL`
  signature and no `0x43` tag (stage digest `None`); the two differ in only three
  bytes (`+0x38` and `+0x178/+0x17c`). They are native graphics state records, not the
  stage metadata of a console native PSO. Resolving them needs the same source link the
  compute path now has, not a substitution from the BLAKE3 hash.

- **Blocker unchanged:** the run still faults at `0x58a8b2a` (event activation catalog,
  read `[NULL+0x20]`) and at `0x2d5f3e2`; the compute resolution does not move either.
  The staging-object task stays the primary target.

## 15.20 The 0x294 staging entry is consumed by a task-completion/thread-exit path

Runs 12:04–12:26 UTC (diag, delayed event guard, one-shot `0x274b403` stack probe)
resolved the drain caller chain. All labels below are evidence-scoped.

- **Confirmed (chain):** the one-shot stack at `0x274b403` (the erase's count store)
  is `0x274b406 -> 0x274a907 -> 0x275933f -> 0x27580c6 -> 0x275ae30 -> 0x293240a`
  `-> 0x292dbf1 -> 0x292d289 -> 0x1d77df0 -> 0x1dac730 -> 0x5b97b29 -> 0x63e78`
  `-> 0x4eaa05a -> 0x221c29c -> 0x2215eca -> 0x126014a9` (kernel32 thread start).
  `0x1dac730` is the return address of `0x141d77d90`; `0x141d77d90` calls
  `0x14292d220` at `0x1d77deb`, and `0x292d289` is inside that callee. The caller is
  therefore the task-completion wrapper at `0x5b97b20`
  (`sub rsp,0x28; call 0x1dac680; mov al,1; add rsp,0x28; ret`), reached from the task
  release at `0x63e78` (`call qword [rax+0x28]` on the registered functor) and the
  thread-exit path `0x2215eca` / `kernel32+0x114a9`.
- **Confirmed (callee semantics):** `0x14292d220` is a single-entry remove. It checks
  the key at `0x14292d130`, finds the bucket via `0x14292cf90`, writes the value at
  bucket `+0x10`, sets the status byte at `+0x14`, then forwards to
  `0x14292dc80`/`0x14292dcb0`. The `0x274a870` wrapper (entry around `0x274a68a`,
  first visible block `0x274a6aa`) is the deferred per-bucket deletion it invokes,
  not a catalog insert path.
- **Observed:** the first remove call seen (instrumented `0x292d220` entry) used key
  `0xc1fa30c2`, object `0x147396980`, map `0x146fc6a30`; at that moment the mount/type
  registry singleton (`0x14ebd82f0`, guarded at `0x21b8fa0`) had count 0, so this call
  is pre-population and is not the 0x294 record's removal. The populated-registry
  remove was not isolated by key: gating on the guarded object's count > 2000 never
  fired, because the page guard is re-armed on single-step and misses the tight erase
  loop; the first observed `0x274b403` hit already shows count 302. The 2,223
  erasures therefore happen in the re-arm gap, not in a different map.
- **Hypothesis (supported, not yet key-proven):** this same completion path removes
  the transient tag `0x294` record (`platform:/anim/evaluationcoordinatorconfig`,
  inserted at count 305) during thread exit. The delayed event-object guard's first
  touch after arming is the same `0x63e78` release chain, and the later deferred
  mode-2 activation (`0x2d5f3e2`) then resolves only the inline fallback
  (`0x2aa`/flag `-1`). That yields the empty staging object and the `[NULL+0x20]`
  read at `0x58a8b2a`.
- **Rejected:** the erase is not a loading-path producer and the record is not absent
  because the insert never happened; `0x274a870` is not a mount-registration loop.
- **Unresolved:** why the completion callback runs during thread exit rather than at
  the load-completion point, and which event must activate mode 2 before the remove.
  The current HLE never signals that event; the event object stays untouched until
  the `0x63e78` release. The next probe should target the event signaller (the write
  that would publish the `0x9844898` map value or invoke the registered functor
  `[r12]+0x28`) and the enqueue site, not the erase itself.


## 15.21 The two-key teardown, the registration thunks, and the enqueue/append chain

Runs 79-91 (diag) plus static disassembly of /tmp/image.bin. All addresses are
image RVAs unless marked VA. These findings **correct two earlier readings**: the
mode-2 dispatcher is per-frame, not one-shot, and the erase at `0x274b403` is a
small scoped removal (309 -> 299), not the 2,223-entry drain it was first taken for.

### 15.21.1 Confirmed (static): `0x1dac680` removes two 16-byte static keys

- The asserting teardown at `0x141dac680` does `sub rsp,0x28`;
  `rax=[0x147f00510]`; if zero returns normally at `0x1dac735`.
- Key **A** at `0x1463011e0` (first u32 `0x02e801f9`): `rcx=[rax+0x2a0]`,
  `rdx=[rax+0x2b0]`, `r8=0x1463011e0`, `call 0x141d4f770`; if `al==0` skip;
  `rcx=[0x147f00510]`, `rdx=0x1463011e0`, `call 0x141d5ec00`; if `al==0` skip;
  then `0x141d77d90`; **the result is ignored** (no `test` before the next key).
- Key **B** at `0x1463011dc` (first u32 `0xc1fa30c2`): same three calls; after
  `0x141d77d90` the result is tested (`test al,al; jnz 0x1dac735`) and a failure
  reaches `int3 0x1dac734`.
- So A's removal failure is tolerated and B's is fatal. The counterpart at
  `0x141b9a90` (jumped to from `0x141b9a80`) removes **B first, then A**, both
  conditionally and without the assert, each via `0x141d4f770` + `0x141d5ec00` +
  `0x14292e0c0`. Which of the two is the normal path, and which key owns the
  `0x294` record, is still unresolved.
- Static xrefs (4-byte RVAs): `0x1dac680` at `0xacac9ac`, `0x21b9a90` at
  `0xaccdee0`, `0x5b97b20` at `0xaf01520`, `0x5b43b00` at `0xaefc1e0`.

### 15.21.2 Confirmed (static): all 72 registration thunks share one map key

- The registration thunk's shape (e.g. `0x145b43b00`) builds a 4-qword functor on
  the stack at `[rsp+0x28..0x48]` =
  `{&rsp+0x27, callback, 0x140004380, 0x140004380}`, sets `edx=0x26f1db5e`,
  `r8d=0`, `r9=callback`, and calls the enqueue at `0x141c86590`; the return
  address of that call is `0x145b43b3f`.
- It then does `rax=[0x149844898]`; `ecx=[rax+0x628]` (cap); `rdx=[rax+0x630]`
  (table); `r8d=0xa599b5cb`; `call 0x141549b40`; if a slot is returned,
  `0x1413ec8b0(slot, 1)`.
- The sibling thunk at `0x145b43b70` uses the same key `0xa599b5cb` but a
  different callback `0x143411140` and a different enqueued event id
  `0xb015d41e`. Every one of the 72 thunks therefore carries its per-event
  callback/id in the functor payload, while the map key is a **shared singleton**
  (a completion/scheduler record), not the per-event identity. The earlier guess
  that `0xa599b5cb` is the path hash of the anim config is **rejected**: FNV1a32
  `0xc2e69c59`, Jenkins/joaat `0x363806fd` and the x33 hash `0x307920b4` all
  differ.

### 15.21.3 Confirmed (static): the enqueue and the append

- `0x141c86590` calls `0x1412ec210` (TLS context), copies the functor and calls
  `0x14258d750(ctx, functor, event id)`; then takes
  `r13 = [[ctx+0x40] + (([ctx+0x3c])-1)*8]` (the last context object = task
  queue). From `[r13+0x80]` it reads `rax=[...+0x20]` and calls `0x144f2e340`
  (container); the container has count at `+0xf08` and the vector at `+0xf00`.
  The functor is appended at `[table+count*8]`, the vector grows when
  `count == [container+0xf0a]`, and `byte [r13+0xf6]=1`. It also copies
  `[rsi+0x120] -> [rdi+0xd8]` and `[rsi+0x128..0x1a8] -> [container+0..0xa0]`.
- `0x1413ec8b0` gets the TLS context, picks the last element of
  `[ctx+0x40]` / `[ctx+0x3c]` (again the task queue), and tail-jumps
  `0x141903010` with `r8d=1`.
- `0x141903010` appends the record `rdx` into the task's `[+0x80] -> +0xf00`
  vector (count `+0xf08`, grows when full) and sets `byte [rdi+0xf6]=1`. Only
  when `r8b != 1` does it also append a `{u16 index=count-1, u8 flag=bl}`
  pair into the parallel vector `+0xf18` (count `+0xf14`, cap `+0xf10`). The
  registration path passes `r8b=1`, so the `0x294` record never enters the
  ordered `+0xf18` list.

### 15.21.4 Observed: the event record at `0x14eb705a0`

- `+0x00 = 0x6ffff2f77b20` = image `+0x5b97b20`, the completion handler (not a
  vtable; there is no RTTI).
- `+0x50 = 0x6fffedd3eb60` (image `+0x95eb60`, code),
  `+0x58 = 0x6ffff2600e00` (image `+0x5800e00`, code),
  `+0x68 = 0x6ffff228a040` (image `+0x4eaa040`, code).
- `+0x80 = 0x14eac92e0` (heap payload), `+0x88 = 0x6d`,
  `+0xc8 = 0xffff000000000005`, `+0xdc = 0xa599b5cb` (the map key),
  `+0xf0 = 0x0001000300000000`. All other qwords from `+0x08` to `+0x48` are 0.
- `+0xd8` holds the key as the high dword of
  `0xa599b5cb00000000`, i.e. the key lives at `+0xdc`, and `+0xd0` is the qword
  the release path clears.

### 15.21.5 Confirmed (static): the task release order at `0x63d60..0x63ec0`

- `0x63e30`: `call [r12]->vtbl+0x20(r12, rbx, 1)` — the task body/dispatch.
- `0x63e75`: `call [rbx+0x50]` (the completion handler; here
  `[rbx+0x50] = 0x5b97b20` for the drain task, while the activation task's
  completion is a function that returns to `0x2d5f99e`).
- `0x63e78`: the return address stored by that call, and the one-shot stack probe
  labels it as the caller of the drain. `0x63e8f`:
  `call [r12]->vtbl+0x28(r12, rbx)` — continuation of teardown.
- The body therefore precedes the completion for one object. The observed drain
  (`0x274b403`) at 12:21:26.95 and the activation consumer at 12:21:27.002 are
  **two different task objects** released in this loop (their `[rbx+0x50]`
  values differ), so the completion of the drain task runs before the completion
  of the activation task. This is an ordering fact, not yet a proven race.

### 15.21.6 Confirmed (static): the `0x2d5f3e2` consumer and the `0x27e` tag

- The consumer walks the mount table with stride `0xc0` and compares
  `dword [r8+rcx+0x150]` against `0x27e` at `0x2d5f37f`, i.e. record `+0x90`
  (the tag) of the next entry. When the scan exhausts, `r14` is the inline
  fallback with `dword [r14+0x94] == -1`; the code then reloads
  `r14=[r12]` and executes `cmp word [r14+0x10], 0` at `0x2d5f3e2` **before**
  testing `r14` for zero, so an empty list head produces the observed read of
  address `0x10`. The title-side handler has no null guard on this path.
- The tag `0x27e` is a real transient record: in the hold run it was inserted at
  count 551 with `name=platform:/data/ai/speechcontextruledictionary`. Tag
  `0x294` was inserted at count 305 with
  `name=platform:/anim/evaluationcoordinatorconfig`. Neither tag exists in the
  299-entry boot mount list (`/tmp/vreg1/table.bin`, tags 0..`0x2a6`), so both
  are appended by the loading task and removed by the same completion drain.
- The mode-2 dispatcher is **per-frame**, not one-shot: the `0x1d7b24e` probe hit
  thousands of times at ~4 ms intervals with the mount count at 299, and its scan
  target is tag `0x294`. The activation fault happens on the first frame after
  the drain removed that record, and the next consumer then needs the also-removed
  `0x27e` record.

### 15.21.7 Rejected

- Hardware watchpoints (DR registers) on the hot event node/page: run 90 trapped
  768 times in 0.2 s and aborted under Rosetta (`EmulateForward num_insts=3
  inst_index=2`, exit 133). Page-guard-per-touch is not usable here.
- `0x141b9a90` is not the asserting path; it is the tolerant counterpart.
- `0xa599b5cb` is not a path hash (three candidate hash functions all differ).

### 15.21.8 Next

The remaining blocker is the **signaller**: the write that should publish the
`0x9844898` map value or invoke the registered functor `[r12]+0x28` before the
completion drain. The next probe should log, at the `0x63e30` body call and at
`0x14258d750`, the object `r12`/`rbx`, their vtables, `[rbx+0x50]`, the four
functor qwords, and the task/event ids, on both the drain and activation objects,
then correlate the ids with the 72 thunks. Until that ordering is explained, do
not fabricate the `0x294` or `0x27e` records, and do not re-enable the removed
hot-page probes.


### 15.21.9 Observed: the 24-entry event map stores 4-char key fragments

The map object behind `[0x149844898]` (dump at 12:47:23) has cap `0x20` (32),
count `24`, table `0x14eb398f0`; each 16-byte entry is `{u64 key, u64 value}`.
The low dword of the key is the hash compared by `0x141549b40`; the high dword is
an ASCII 4-char fragment of the key's name. Examples from the dump:
`0x4e6c6564a599b5cb` (shared key; bytes `64 65 6c 4e` = "delN"),
`0x6c65646f00000000` ("odel"), `0x6361525f00000000` ("_Rac"),
`0x5f62313000000000` ("01b_"), `0x6b63696800000000` ("hick").
The fragments are not the first four bytes of a contiguous string in the table, so
the offset of the fragment inside the name is not yet known; it is a collision-check
hint, not the name itself. Entry 13 is the `0xa599b5cb` record used by the 72
registration thunks. Reconstructing the full names from the fragments (and from the
name string that the registration code must hash) is the cheapest way left to
identify which global object the thunks share; do not guess the name from the
fragment alone.


## 15.22 2026-12-04 13:50-14:01 UTC - producer of the delN record, and the registry wipe

Two runs close the questions left open in 15.20-15.21: run insert1 (13:50:04Z, probe
0x1b8e670 filtered on [rdx+0xdc]==0xa599b5cb) and run erase2 (14:00:04Z, probe
0x274b0e9, the registry swap-remove). Both are diagnostics builds
(cargo build --profile diag -p victory --features diagnostics --target
x86_64-pc-windows-gnullvm), 1280x720, VICTORY_SKIP_TITLE_INT3=1dac734,1ddf97f,
VICTORY_KEYS=20:Enter,30:Enter,40:Enter, VICTORY_SHADER_SOURCES=/tmp/shaders-rpf/sources.

### 15.22.1 Confirmed - the 0xa599b5cb record is created by static registration

The event map ([image+0x9844898]) is filled during its own construction, not lazily
by a runtime signaller:

- 0x21b8960 at 0x21b8a58 calls the map constructor 0x145bf0b10; the only store to
  [0x149844898] outside the registration block is at 0x5bf0b2a.
- 0x5bf0b10 calls the map initializer 0x141deccb0 at 0x5bf0b25; 0x141deccb0 calls
  the master registrar 0x145b41260 from exactly one site, 0x1decc48.
- 0x145b41260 (push rsi; sub rsp,0x20; mov rsi,rcx) is a flat sequence of ~222
  direct calls, one per registered event, in a fixed order. The listing runs from
  0x5b41268 (call 0x145b416e0) through 0x5b416d6 with int3 padding at 0x5b416d7; the
  calls at 0x5b413c1 / 0x5b41466 / 0x5b41470 enter the 0x5b43xxx family that carries
  the shared-key sites.
- A small per-event registrar (e.g. 0x145b416e0) is 0x45 bytes: sub rsp,0x48;
  lea rax,[rsp+0x27]; lea rcx,[rsp+0x28]; lea r9,[rel <callback>];
  lea r10,[rel 0x140004380]; mov edx,<own event key>; xor r8d,r8d; functor stores;
  call 0x141c86590; ret. It enqueues one record and nothing else.
- The shared record itself is the block at 0x5b484a0: call 0x1412ec180,
  lea rcx,[rsp+0x50], lea rax,[rel 0x145b97b20], mov edx,0xa599b5cb, xor r8d,r8d,
  functor stores, call 0x141c86590 at 0x5b484c5, two call 0x1413ec8b0(...,dl=1)
  appends, two 0x1412ec180 clears, then mov rcx,rsi; mov rdx,rbx;
  call 0x141b8e670 at 0x5b48503. The next block starts at 0x5b4850d with its own key
  0x36cc186c and handler 0x1421b8f60.

Runtime proof (run insert1): the filtered insert fires exactly once:

```text
13:50:40.722472Z WARN victory_loader::crash: map insert of shared key
  rcx=0x14eac9230 rdx=0x14eb70270 key=0xa599b5cb
  rec= 0x6ffff2f77b20 0x0 ... 0x6ffff228a040 0x100500000000 0x0 0x14eac9230 0x6d ...
       0xffff000000000005 0x0 0xa599b5cb00000000 0xff000000 0x0 0x1000300000000 0x0
  chain=0x1b8e670 0x5b48508 0x5b4146b 0x1decc4d 0x21b8a5d 0x81b2e8 0x53ec05e
        0x53ebf3a 0x661f0 0x1d109c9 0x5a91c0d 0x56a1e5a 0xffff900152d7175b
        0xffff900152d76272 tid=276
```

The record's first qword is the runtime form of the completion handler 0x5b97b20
(0x6fffed3e0000+0x5b97b20); +0x74 holds 0x1005 (0x100500000000 at qword 14), +0xc8
is 5, +0xdc is the key 0xa599b5cb and +0xf0 is the refcount/fence. The insertion
completes ~6.0 s after process start, before any content is mounted. So the answer to
15.21.8's question - the record is NOT created by a runtime signaller at all; it is
registered during static initialization. The signal that starts its completion is the
enqueue at 0x5b484c5; its consumer is the callback 0x5b97b20, which is the teardown
entry of the whole asset subsystem.

### 15.22.2 Confirmed - the teardown purges the registry, tag 0x294 and tag 0x27e included

0x274b0e9 is the mount/type registry swap-remove (sub rsp,0x258; mov rsi,rcx;
rsi=wrapper, count at [rsi+4], table at [rsi+8], element stride 0xc0; the count store
mov [rsi+4],ecx is at 0x274b403). For each call it receives the wrapper in rcx and the
ELEMENT POINTER in rdx (not an index: rdx equals a heap element, e.g. 0x14ba08010).
Probed with a page-guarded dump of the element, run erase2 logged exactly one element
per tag:

```text
14:00:45.059718Z WARN ...: registry erase rcx=0x14ebb9dd0 rdx=0x14b95a060 count=1242
  tag=0x294 flag=0xffffffff hash=0x0 path=platform:/anim/evaluationcoordinatorconfig
  chain=0x274b0e9 0x274a907 0x275933f 0x27580c6 0x275ae30 0x293240a 0x292dbf1
        0x292d289 0x1d77df0 0x1dac730 0x5b97b29 0x63e78 0x4eaa05a 0x221c29c tid=284
14:00:45.145170Z WARN ...: registry erase rcx=0x14ebb9dd0 rdx=0x14b9658e0 count=996
  tag=0x27e flag=0xffffffff hash=0x0 path=platform:/data/ai/speechcontextruledictionary
  chain=0x274b0e9 0x274a907 0x275933f 0x27580c6 0x275ae30 0x293240a 0x292dbf1
        0x292d289 0x1d77df0 0x1dac730 0x5b97b29 0x63e78 0x4eaa05a 0x221c29c tid=284
```

Both are the NEGATIVE-CACHE fallback elements: tag equals the requested tag (not
0x2aa), flag=-1 and hash=0, exactly the [rsi+0x94]==-1 form the activation's consumer
skips. The valid form seen in run 86 (flag=0x130, hash set) is NOT in this container at
wipe time. The wipe starts at count 2522 and runs down by one per call; the first six
hits (14:00:44.44, count 2522..2517) are bvhpack:/levels/... paths, so the container is
the whole path/mount registry, not a small per-batch list. The 8 logged hits (cap 6 +
tag matches) end at the two tag entries; the whole container is destroyed. The
activation fault follows at 14:00:45.398170Z (0x2d5f3e2 read of 0x10), i.e. AFTER the
wipe on the same thread (tid 284). This confirms the 15.20 chain at the element level:
the completion callback 0x5b97b20 reached from the release loop (0x63e78) calls
0x1dac680, whose 0x1d77d90 -> 0x292d289 -> ... -> 0x274b0e9 path erases the registry
entries.

### 15.22.3 Observed - the order is fixed, not a same-frame race

The failing run is straight-line on tid 284: registration of the shared record at T+6 s,
registry population by the content mount, the registry wipe at T+47.3 s
(14:00:44.44-45.15), the activation scan at T+47.4 s, fault at 0x2d5f3e2. The negative
entries in the wiped container show the activation had already looked up tags
0x294/0x27e and cached missing BEFORE the wipe; those entries carry the requested tag
with flag=-1. The negative insert therefore occupies the slot a later real producer
would fill, and the later mount either does not replace it or never runs. Runs
66/72/86 instead show the real 0x294 record at count=305 with flag=0x130 and the name
platform:/anim/evaluationcoordinatorconfig; those runs reached the activation after
the mount insert and were then killed by the wipe. Both outcomes are consistent with
one ordering rule: the activation's lookup must happen after the valid mount insert and
before the registry wipe. VIctory currently lets the activation's per-frame task run
while the content mount is still in flight, so the negative entry wins the race and the
real entry never becomes visible.

### 15.22.4 Rejected

- The 0xa599b5cb record is a path hash. Its registration block is a plain
  mov edx,0xa599b5cb; the path-hash attempts (FNV1a32 0xc2e69c59, Jenkins
  0x363806fd, multiply-by-33 0x307920b4) still do not match. It is a literal event
  key chosen by the registrar, and the shared key in the map entry is a copy of it
  (+0xdc).
- The map is rebuilt by a second constructor before activation. In run insert1 the
  insert fires once; the map object pointer differs between runs only because it is
  heap-allocated per process, so there is no second construction to explain.
- 0x1dac680 is only a lookup/validator. At the element level its chain does the
  registry erase (0x274b0e9); it is a teardown, not a read-only check.
- The negative entries are harmless. They are the exact records the activation's
  [+0x94]==-1 filter skips, so they keep the real lookup from succeeding.

### 15.22.5 Unresolved / next

1. Identify the producer that writes the valid flag=0x130 element for tag 0x294 in
   run 86 (write observed at 0x2747070, element 0x14ecacae4, count=305). Probe that
   write path and log the wrapper, index, tag, flag and hash to learn whether the
   insert is skipped when a flag=-1 entry already exists.
2. Probe the NEGATIVE insert for the same container (the path that writes flag=-1,
   hash=0 with the requested tag) and name its caller (activation or a registration
   thunk); this decides whether the fix belongs in the lookup or in the task ordering.
3. Only after 1-2: make the activation's task wait for the mount producer (or make the
   negative entry replaceable by the real insert), then re-run and verify both 0x294
   and 0x27e through insert -> signal -> consumer read -> removal -> catalog state. Do
   not patch the title's instructions or fabricate catalog entries.
4. The 9 dl=2 callers of 0x1413ec8b0 (0x2977e6e, 0x2977f9a, 0x2977fa9, 0x29780bb,
   0x29780c5, 0x29780cf, ...) are the only callers that make 0x1903010 append the
   +0xf18 pair list (dl=1 skips it). They are the remaining lead for the queue-ordering
   question of 15.21.5 if the mount lookup turns out to be ordered through it.

### 15.22.6 Confirmed - the activation is one of the 72 task-release callbacks

A probe at the mode dispatcher entry (`0x1d7b220`) logs the caller chain and the
registry state. Run `disp2` (14:11Z) hit it once:

```text
14:11:39.869882Z WARN ...: mode dispatcher mode=0x2 count=299 live294=0
  chain=0x1d7b220 0x31b7fce 0x63e78 0x4eaa05a 0x221c29c 0x2215eca 0x126014a9
        0x127f0da3 tid=288
```

- `0x31b7fce` is the return site of the call the stub makes: `0x31b7fc0` is
  `sub rsp,0x28; mov ecx,2; call 0x145b63da0; mov al,1; ret`, i.e. a per-event
  callback stub. `0x63e78` is the return of `call qword [rbx+0x50]` in the task
  release loop, so the dispatcher is a **task-release completion callback**, not a
  per-frame body.
- The call site that registered that callback is `lea r9,[rel 0x131b7fc0]` at
  `0x5b43b0e` inside the registrar `0x5b43b00`, which enqueues with
  `edx=0x26f1db5e` (its own event key) via `0x141c86590` at `0x5b43b3a`, then finds
  the shared record (`r8d=0xa599b5cb`, `0x1d549b40`) and appends it with
  `0x1413ec8b0(rec, dl=1)` at `0x5b43b63`.
- The shared teardown registrar is `0x5b48380` (entry around `0x5b48380`; the block
  reached at `0x5b484a0` is inside it). The master registrar `0x5b41260` calls
  `0x5b48380` from `0x5b41466` (call 31 of 133 in the 0x5b43-0x5b49 family) and
  `0x5b43b00` from `0x5b41470` (call 33). So the teardown task is enqueued **before**
  the activation task on the same queue, and the release order follows it.
- In `disp2` the teardown ran on tid 284 at 14:11:38.9 and the activation on tid 288
  at 14:11:39.87, i.e. after the registry wipe. In `insert1`/`erase2` both were on
  tid 284 and still teardown-first. The order is therefore structural (queue
  position), not a same-frame race.
- At the activation's dispatcher entry the registry count is already back to the
  persistent 299 and no tag-0x294 entry with `flag != -1` exists (`live294=0`), so
  the scan takes the count->0 route, `rsi` becomes the inline fallback
  (`wrapper+0x60`, `flag=-1`), the setter `0x2bc2f70` is skipped and the SSO global
  `0x147bde548` stays empty.

### 15.22.7 The +0xf18 pair list is not the completion gate (experiment, rejected)

The registrar append at `0x5b43b61` is `mov dl,1` (immediate at `0x5b43b62`). With
`dl=1` the append `0x1413ec8b0` -> `0x141903010` adds the record pointer to
`obj+0xf00` (count `+0xf08`, cap `+0xf0a`) and skips the parallel pair list at
`obj+0xf10` (cap `+0xf10`, count `+0xf14`, data `+0xf18`), whose entries are
`{u16 index-1, u8 flag}` at 4-byte stride (`0x1903197`: `mov [r14+rax*4],r13w`,
`0x190319c`: `mov [r14+rax*4+2],bl`). The 9 `dl=2` call sites (0x2977e6e, 0x2977f9a,
0x2977fa9, 0x29780bb, 0x29780c5, 0x29780cf, ...) are the only ones that record the
pair.

Experiment `dl2` (diagnostics-only patch of `0x5b43b62` from 0x01 to 0x02, logged
`experiment: activation dependency flag 1 -> 2`) changed nothing: the activation
still ran after the wipe with `count=299 live294=0` and the fault was unchanged.
**Rejected:** the missing `+0xf18` pair on the activation's dependency append is the
completion gate that holds the shared record until the activation consumes the
mounts. Whatever holds the shared record's completion is not this list.

### 15.22.8 Confirmed - the two-key teardown keys are runtime asset IDs, not static events

`A` at `0x1463011e0` = `f9 01 e8 02 c5 0e 7b df 00 00 00 00 00 00 00 00` (low qword
`0xdf7b0ec502e801f9`), `B` at `0x1463011dc` =
`c2 30 fa c1 f9 01 e8 02 c5 0e 7b df 00 00 00 00`; B's 16 bytes overlap A's, i.e.
the two statics are adjacent and B's low u32 is `0xc1fa30c2`, A's low u32
`0x02e801f9`. Neither value appears among the 145 distinct `mov edx,imm32` keys of
the 141 per-event registrars called by `0x5b41260`, so A/B are **not** registered
events; they are runtime asset IDs that the content mount must insert. `0x1dac680`
looks them up (`0x1d4f770` with the static's address in `r8`) and asserts when B is
missing (`int3` at `0x1dac734`); every captured run skips it only because
`VICTORY_SKIP_TITLE_INT3` names `0x1dac734`. B asserting is therefore the title
reporting the same missing pre-completion transition that the activation later
faults on: the transient mount records were never inserted (or were purged) before
the teardown completion ran.

### 15.22.9 Revised unresolved / next

1. Find the writer of A/B (asset IDs `0xdf7b0ec502e801f9` / `0xc1fa30c2...`) and the
   map they live in: probe the two lookup callees `0x1d4f770` (args `rcx=[obj+0x2a0]`,
   `rdx=[obj+0x2b0]`, `r8=&static`) with a cold one-shot probe at `0x1dac680` entry,
   logging the map/range object, its count, and whether A/B are present. This names
   the container the teardown expects to be populated.
2. The teardown registration (call 31, `0x5b41466` -> `0x5b48380`) precedes the
   activation registration (call 33, `0x5b41470` -> `0x5b43b00`) on the same queue.
   Since queue position alone cannot be the intended order (the title must consume
   the transients before the drain), the completion of the shared record must be
   gated by a status written by the content/mount producer (`+0xc8` state or `+0xf0`
   refcount). Probe the shared record's `+0xc8`/`+0xf0` from registration through
   release and identify every writer; the one that runs *after* the producer's
   insert in a working boot is the missing signal.
3. Do not force the pair list (rejected above), do not skip the teardown, do not
   fabricate A/B or 0x294/0x27e. The next run must capture, in one trace:
   registration order, content inserts (tag 0x294 flag 0x130), A/B lookups, teardown
   completion, activation dispatcher entry with `live294`, and the fault.

### 15.22.10 Confirmed - the 0x1dac734 assert is a removal postcondition, not a missing key

All three lookups in `0x1dac680` use the same shape:

```text
0x1dac694 rcx=[obj+0x2a0]; rdx=[obj+0x2b0]; r8=&A; call 0x1d4f770
0x1dac6ae test al,al; jz 0x1dac6dc        ; A absent -> skip A
0x1dac6c0 call 0x1d5ec00                  ; A value check
0x1dac6c7 jz 0x1dac6dc                    ; -> skip A
0x1dac6d7 call 0x1d77d90                  ; remove A
0x1dac6f6 r8=&B; call 0x1d4f770          ; B lookup
0x1dac704 jz 0x1dac735                    ; B ABSENT -> clean exit, no assert
0x1dac714 call 0x1d5ec00
0x1dac71b jz 0x1dac735
0x1dac72b call 0x1d77d90                  ; remove B
0x1dac730 test al,al; jnz 0x1dac735; int3 ; assert only when remove(B) returns 0
```

So `VICTORY_SKIP_TITLE_INT3=1dac734` was masking the **failure of B's removal**, not a
missing B. This corrects the earlier reading of the assert.

`0x1d77d90(obj,key)` (disassembled this session):

- `0x292d0b0(obj,key)`; if false -> unlock, return 0.
- `rbx=[obj+0x2a8]`; if 0 -> skip the strict removal and **return 0**.
- if `[obj+0x2b0] != 0`: `0x292d130([rbx+8],[rbx+0x10],key)`; if true -> return 0.
- else `edi = 0x292d220(rbx,key)`; unlock; return edi.

A cold probe at `0x1dac680` entry shows `[obj+0x2a8]`'s reference map is **empty** at
that point (`rcount=0`, no refs), so the failure comes from `0x292d220`. That
function: `r14=[rdi+0x78]`; if 0 -> 0; if key present in the ref map
(`0x292d130`) -> 0; `0x292cf90([r14+0x30],[r14+0x38],key)`; if 0 -> 0; then
`0x292d370(rdi,entry+0x20)`; if false -> 0; otherwise erase and return 1.

### 15.22.11 Confirmed - the failing step is the container destroy 0x292d370

The erase chain captured at `0x274b0e9` already proves the order
`0x292d220 -> 0x292d370 -> ... -> 0x274b0e9 ... -> 0x292d289 -> 0x1d77df0`,
i.e. the bulk remove of 2223 children happens inside `0x292d370` and the
`test al,al` at `0x292d289` then takes the `jz 0x14292d360` (return 0) branch. The
registry count goes from 2522 down to **299** and stops there, so the strict
destroy returns false because the container is not empty.

Static confirmation of the structure used by the check:

- `0x292d130(ecx=count, rdx=table, r8d=key)` uses element stride `0x90`
  (`lea r11,[r9+r9*8]; shl r11,4`), a 16-byte header compared against a broadcast of
  `key&0x7f` (`vpcmpeqb`), and per matching slot a u32 at `[elem+slot*8+0x10]`
  compared with the full key (`cmp [r11+rax*8+0x10],r8d`). So elements are 16-slot
  (low-7-bit byte -> full u32) mini-maps: a reference/hold map.
- The container's own map is the 16-byte-entry map at `[obj+0x2b0]` used by
  `0x1d4f770`: count `+0x30`, table `+0x38`, stride `0x110`, same 16-byte header
  scheme. At teardown entry it holds **2 entries, cap 4**:
  `0: 12 7d 80*14 | 12 d5 62 9f 00 00 00 00 | 80 d4 31 47 01 00 00 00` and
  `1: 55 42 80*14 | d5 ce 37 a1 00 00 00 00 | 40 d5 31 47 01 00 00 00`.
  `0x80` is the empty-slot marker; element 1's header contains byte `0x42`, which is
  `0xc1fa30c2 & 0x7f` (B's low-7-bit key). The 0x08 elsewhere in the record is a
  pointer (`0x14731d480` / `0x14731d540`).

### 15.22.12 Confirmed - the boot teardown and the shutdown teardown are different

`0x1dac680` uses `0x1d77d90`, which enforces the strict postcondition above and
asserts. The shutdown path `0x21b6b2d` (reached after `0x1456be4b0`, `0x141d24c80`,
`0x142225cc0`) looks up a **third** static key at `0x1463011cc` (16 bytes before A)
and removes it with `0x292e0c0`, which does not assert; `0x21b9a80 -> 0x21b9a90` is
the same shutdown-side helper. Therefore `0x1dac680` is the legitimate boot-time
teardown, and the failure is that the container destroy cannot empty the container:
299 entries remain. This is not a missing event and not a signaller being absent; it
is **Case F - VIctory (or the title-side HLE mount path) leaves entries in a
container whose destroy requires it to be empty.** The later activation fault is a
downstream symptom: the container is gone, so the tag-0x294 lookup at `0x1d7b220`
finds `count=299` and `live294=0`.

### 15.22.13 Unresolved / next

1. Identify the 299 survivors. The erase probe already shows their shape: path
   `bvhpack:/levels/americas/interiors/instanced/...`, `tag=0x0`, `flag=0xffffffff`,
   `hash=0`. Dump the survivors at `0x292d370` return (or at `0x1d7b220`) with their
   paths, and trace who created them (the negative-cache insert path).
2. Decide whether they belong in the same container: compare the container pointer at
   `0x292d370` (`[rdi+0x78]`) with the global wrapper `[0x14abcd238]` scanned by the
   dispatcher. If the 299 are the title's persistent base mounts sharing the table
   with the content layer, the destroy's postcondition is VIctory-specific and the fix
   is to keep HLE-created entries out of the content container. If they are the
   title's own persistent entries, the destroy should tolerate them and the assert is
   a title-side invariant VIctory breaks elsewhere.
3. Do not patch `0x1dac734`, do not skip the removal, do not force the pair list
   (rejected in 15.22.7).

### 15.22.14 Correction to 15.22.11 - two different maps; lookup match still unproven

`0x1d4f770(rcx=[obj+0x2a0], rdx=[obj+0x2b0], r8=&key)` probes the map at
`[obj+0x2b0]` (count `+0x30`, table `+0x38`, stride `0x110`, 16-byte header where
`0x80` is an empty slot, and a u32 per slot at `[elem+slot*8+0x10]`). That is the map
dumped in 15.22.11 (count=2, cap=4). It is **not** the container map used by
`0x292d220`: that one is `[r14+0x30]/[r14+0x38]` with `r14=[[obj+0x2a8]+0x78]`. The
two must not be conflated.

Also, the match is not established yet: `0x1d4f770` requires a header byte equal to
`key & 0x7f` at slot `pos` **and** `[elem+pos*8+0x10] == key`. B's `key&0x7f` is
`0x42`; element 1's header has `0x42` at pos 1, but the slot u32 at `+0x18` is
`0xa137ced5`, not `0xc1fa30c2`. So the cold dump does not by itself prove that B's
lookup succeeds or that the int3 at `0x1dac734` fires. The captured erase chain
(`... 0x1d77df0 0x1dac730`) only proves that the **remove for B was called** (return
address `0x1dac730`), which implies the lookup and value check passed at that
moment; the probe dump and the lookup semantics are inconsistent and must be
reconciled before drawing the final conclusion.

Unaffected by this correction: the container destroy runs (`0x274b0e9` chain), the
count drops 2522 -> 299, and `0x292d370`'s `test al,al` sees false at
`0x292d289`, which is what `0x292d220` returns and what makes the caller assert.

### 15.22.15 Next concrete step

1. Probe `0x292d370` entry and exit for `[rdi+0x78]`'s container: log count/cap before
   and after, and the first returned-false child, to name why the destroy cannot
   empty the container. Also dump the 299 survivors' paths at that point.
2. Recheck the lookup semantics with a probe at `0x1d4f770` logging the return value
   for the A/B static keys together with the bucket walk; settle the true/false
   convention before trusting `0x1dac734`.

## 15.23 The container retain (`0x292d370`), the licence pack, and the 299 survivors

This section supersedes the destroy reading in 15.22.11/15.22.13/15.22.15. It keeps
the observed traces and corrects the interpretation.

### 15.23.1 Confirmed - `0x292d370` is a batch retain/insert, not a destroy

Signature and container. `0x292d370(rcx = holder, rdx = list)` with
`list = { u32 count at +4, u32* keys at +8 }`. `holder` is the C++ object at
`[G + 0x2a8]` (`0x147396980` this session), vtable `base + 0x6301540`; the vtable
slots used are `+0x18` (`0x194be30`, child check), `+0x20` (`0x1d4c7e0`, insert
one child) and `+0x28` (`0x2932190`, destroy holder).

Per key, in order:

1. Child lookup with `0x292dd50(map = [holder + 0x78], key)`. A miss is skipped
   silently (`CHILD_MISS`), not an error.
2. `call [vtable + 0x18](holder, child)`. False is skipped (`CHILD_REFUSE`).
3. The ref map `[holder + 0x18] / [holder + 0x20]` (element stride `0x290`) is
   searched for the child key (element `+0x10`, refcount `+0x34`). Existing:
   `inc [slot + 0x34]` and the key is appended to the temporary list. New:
   `call [vtable + 0x20](holder, child, &local)`; false goes to `0x292d98f`, then
   `0x292d9a3`, then `jz 0x292da9e` - **the whole batch aborts**; no later key is
   attempted.
4. At the end `inserted = [rsp + 0x28]` is compared with `accepted = [rsp + 0x3c]`.
   Equal sets `bl = 1`; a mismatch runs the cleanup (decrement the refcounts of the
   keys already inserted, free the temporary list) and returns 0.

The 16-byte headers in both `0x110` maps are low-7-bit marks (`0x80` = free);
bucket = `(key >> 7) & (cap - 1)`; slots are 16 bytes. The child registry element
is `{ 16-byte header, 16 x { u32 key, u32 pad, u64 value } }`.

`0x292d220(holder, keyptr)` is remove-one-key, not destroy: it looks the record up
in the ref map (`0x292d130`), then the child in `[holder + 0x78]` (`0x292cf90`),
calls `0x292d370(holder, element + 0x20)` (the element's own child list), and only
then erases the record with `0x292b8a0`. When the retain returns 0 the erase is
never reached; the shared cold fragment `0x292d360` (`xor esi,esi; jmp 0x292d348`)
is taken and `0x292d220` returns 0.

### 15.23.2 Confirmed - the batch on B and the first failing child

B's key is `0xc1fa30c2`. `0x1d4f770` finds it (A `0x02e801f9` is absent), the
`0x1d5ec00` value check passes, and `0x1d77d90 -> 0x292d220 -> 0x292d370` runs on
tid 288 (td12) / 288 (td15). The list is exactly 7 keys:
`dbf9fe73 fa1a014a d55ac38b 7850d105 46b8336a ab498be2 3f79597d`.

Observed progression (td15, `/tmp/td15.log`):

* `16:18:10.824` `release counts inserted=5 accepted=6 seen=6 miss=0 refuse=0`.
* The 6th key `0xab498be2` is the first failure (`accepted` is incremented before
  the insert, so the refused child is the 6th). The 7th key is never reached.
* `release grow refused key=0xab498be2 elem=0x1473afa20 vvt=0x6ffff36e17c0
  vt=0x29284f0 holder=0x147396980 hcount=2 hlimit=17`.
* `16:18:31.350` `release result ebx=0x4d036e00 eax=0x12000000001 tid=288` -
  **20.5 s** in the batch, almost all of it in the insert of the five good
  children and the refused sixth (`0x1d4ccd8` builds and opens paths).
* `0x1dac730 al=0`, then the title's `int3` at `0x1dac734`.

With `VICTORY_SKIP_TITLE_INT3=1dac734` the title continues and dies 1.3 s later:
`unhandled exception 0xc0000005 at 0x14eb705a0 (execute 0x14eb705a0: read-write)`,
then `dbghelp.dll+0x1d549`. That is the use-after-free of the batch's temporary
entries - the reason the skip is not a fix.

### 15.23.3 Confirmed - what the refused child actually is

The refused child is not a duplicate of anything. Its `+0x80` string is `c`
(`+0x90 = 1`), but that byte is only the object's short tag; the **path** the
resolver builds and opens is

`core_licenses_GC:/core_licenses_data.rpf`

and the open returns `0xffffffffffffffff` (`-1`). The decisive probe pair is
`0xfc239d` (device object in `rax`) and `0xfc23bd` (open result in `rax`):

`insert dev at=0xfc239d rsi=0x1559d1cc0 text=core_licenses_GC:/core_licenses_data.rpf rax=0x151334ac0`
`insert dev at=0xfc23bd rsi=0x1559d1cc0 text=core_licenses_GC:/core_licenses_data.rpf rax=0xffffffffffffffff`

The sibling with the same vtable and type (`0xd55ac38b`, element `0x1473af970`)
does not go through this failure: it reaches `0x1d4cd1f` with a real object and
`0x1d4cd51 al=1`. The `c` in the earlier logs is therefore a red herring and the
"duplicate name consumes the lookup entry" theory is rejected.

Context around the failure (td15): the **other** container retain on tid 276 at
`16:17:57` returned `ebx=1` and resolved `packroot:/appdata0.rpf` and
`G:/common.rpf`, `G:/movies.rpf`, `G:/shaders.rpf`, `G:/anim.rpf`, `G:/data.rpf`,
`G:/levels.rpf`, `G:/navmeshes.rpf`, `G:/packs.rpf`, `G:/textures.rpf`,
`G:/audio.rpf`, `G:/script.rpf` to device `0x6ffff4cd5e80` without error. Before B's
retain, the content unload opened thousands of `bvhpack:/levels/...` paths on device
`0x14d045700`, also without error. Only `core_licenses_GC:` fails.

### 15.23.4 Confirmed - the 299 survivors

Dump taken at the `0x1dac730` probe (`survivor2`, `/tmp/td8.log`, extracted to
`/tmp/surv.txt`). 299 records, fields `i tag flag hash path`:

* `flag` (`record + 0x94`) is **0..298, each once** - a per-record self-index, not
  a state flag. `0xffffffff` means removed. The mode dispatcher's `flag == -1` skip
  therefore skips removed records, not uninitialised ones.
* 299 unique `hash` values (`+0xb8`); no duplicate.
* Paths: 236 `platform:`, 63 `common:`; e.g.
  `platform:/data/ui/scaleform/scaleform_platform_xbsx.rpf` (tag 0),
  `platform:/data/ui/scaleform/scaleform_startup.rpf` (tag 0xd9),
  `common:/data/ai/mindsets.meta`, `platform:/levels/americas/map/minimap.rpf`.
* Tags: 0x0 x47, 0x1d5 x9, 0x201 x6, 0x102 x5, 0xd9 x4, ... (no 0x294, no 0x27e).

These are base-game asset registrations. None is a `bvhpack:` content record, none
mentions `core_licenses`, and none was fabricated by the loader. The 2522 -> 299
drop is the content-layer unload of the 2223 `bvhpack` assets, which happens**before**
the retain; 299 is the persistent base set. The container destroy does **not**
require an empty container - it requires its child group to be retainable and then
removable. The "299 leftovers block an empty-container destroy" reading of 15.22.13
is rejected.

### 15.23.5 Observed - A/B lookup layout

`0x1d4f770(rcx = obj, rdx = map = [obj + 0x2b0], r8 = &key)` walks the map's bucket
and returns `al`. Map: capacity `+0x10`, base `+0x18`, element stride `0x110`; at
`element + 0` a 16-byte header of low-7 marks (`0x80` empty), at `element + 0x10`
16 slots of 16 bytes `{ u32 key, u32 pad, u64 value }`.

B (`0xc1fa30c2`) has `key & 0x7f = 0x42`, so bucket 1, slot 1. Slot 1's u32 is at
`element + 0x10 + 0x10 = element + 0x20`; the earlier `0xa137ced5` was slot 0's key
at `element + 0x10`. The removal reaching `0x292d220` with `key = 0xc1fa30c2`
(`0x292d360 remove zero key=0xc1fa30c2`) proves the lookup returned the record.
The dump of `element + 0x20` itself was not taken before the time budget ran out;
that single 4-byte read is the remaining confirmation for 15.23.5.

### 15.23.6 Observed - ownership and the HLE boundary

* The holder, its `0x78` child registry, the `0x290` ref map, the 299 records and
  the `0xabcd238` mount table are title C++ objects (vtables in the image at
  `0x6301540`, `0x63011dc`, ...). The loader does not create, size or edit them.
* The loader's relevant surface is `crates/victory-hle/src/modules/files.rs`
  (virtual drives: `mount(root)`, `mount_at(letter, root)`; `G:` is the game
  folder) and `crates/victory-hle/src/modules/xpackage.rs`
  (`mount_async` returns `NO_PACKAGE`, `mount_path` returns `E_INVALIDARG`).
* In td15 the title never called the package mount: no `package mount` log line,
  and `0x146788979`-style strings such as `core_licenses_GC` do not exist in the
  image (`core_licenses` = 0 hits), so the device name is built at runtime from
  data.
* `G:` pack opens and `bvhpack:` opens succeed; only the licence device's open
  fails.

### 15.23.7 Hypothesis - why `core_licenses_GC:/core_licenses_data.rpf` fails

The licence pack is a title-side mount whose device object still exists
(`0x151334ac0`) but whose backing file handle is gone by the time the container
retains its children. The unload phase runs first (2223 content records and the
thousands of `bvhpack:` opens complete), and the retain then re-opens each child's
path to take its reference. For the base packs (`G:`) the backing file is still
open; for the licence pack it is not, so `[device_vtable + 0x28]` returns -1 and
the insert refuses.

Two mechanisms are compatible with the trace and are not yet separated:

1. The content unload closes the licence pack's host handle early (title ordering
   or an HLE `CloseHandle` on a shared device).
2. The licence device is created by a platform/licensing call that VIctory HLE
   answers without a real backing object (`XPackage` mount paths return
   `NO_PACKAGE`/`E_INVALIDARG`), so an open on it can never succeed and the
   container's first retain of it fails by construction.

Nothing in the trace implicates the 299 records or the A/B lookup.

### 15.23.8 Confirmed - instrumentation and probe caveats

`crates/victory-loader/src/crash.rs` now carries:

* `0x1dac680`, `0x1dac6ae`, `0x1dac702`, `0x1dac719`, `0x1dac730`: the branch
  trace and, at `0x1dac730`, the one-shot 299-record dump.
* `0x292d370` entry (`rcx`, `rdx`, count, keys, per-key `key=slot:elem:value:type`,
  holder map state), `0x292d432` (`seen/miss`), `0x292d44a` (`refuse`),
  `0x292d5cd` (`grow refused` plus per-element slots), `0x292d9a3` (`abort`),
  `0x292daa2` (`counts`), `0x292dc66` (`result`), `0x292d360` (`remove zero`).
* `0x1d4cca7/ccd8/cd1f/cd51/d2a6/d2b3/d2c0`: insert path with the child's
  `+0x80` tag and the `rbx`/`r14` results.
* `0xfc239d` (resolved device) and `0xfc23bd` (open result), decoding the wrapper's
  path from `+0x38`/`+0x47` (pointer or inline) as a C string - these are the
  probes that found the licence path.

Probe caveat: a probe on the **call** at `0xfc236b` corrupts the single-step resume
(`c000001d` at `0xfc232d`, bytes `db 74 17`). Call-site probes are removed; only
entry/return probes are kept.

### 15.23.9 Rejected

* "`0x292d370` destroys the container and 299 must be zero" (15.22.11/13).
* "The `c` name collides in the name/lookup map" (this session, before the
  `0xfc239d` probe).
* Skipping the assert, forcing `inserted`, skipping the removal, hardcoding the
  catalog tags, or synthesising a licence mount.

### 15.23.10 Unresolved / next

1. Identify the creator and closer of the `core_licenses_GC:` device (the name is
   built at runtime; instrument the title's device create/close, or watch
   `CloseHandle`/the `+0x28`-open pair for device `0x151334ac0`).
2. Prove the ordering: is the licence pack's handle closed before B's retain, and by
   which call (title code or an HLE export)?
3. If a real integration defect exists, the smallest correction is on the loader
   side only where the close/open passes through an HLE export; otherwise the
   title's ordering is at fault, which the mission forbids patching.
4. Only after that, re-check activation: `0x1d7b220(2)` never ran in any run
   (mode dispatcher probe never fired), so the `0x294`/`0x27e` question stays
   downstream of this failure.

**Correction (2026-12-04, §15.24):** this last line is superseded. After the
package-root correction the `0x1d7b220` probe fires with `rcx=2` (mode `0x2`,
`count=2523`, `live294=1`); see §15.24.6. The old probe never firing was a
consequence of the failed licence open, not of the activation path.

---

## 15.24 2026-12-04 — the `core_licenses_GC:` package device, the missing pack directory, and the proven correction

**Scope.** Mission §15.24: reconstruct the lifetime of the `core_licenses_GC:` package device, trace the failed open to its exact `-1`, compare it with the successful sibling mounts, prove whether the fault is title-side or HLE-side, correct only what the evidence proves, and verify end to end. No title code was patched, no original game file was edited, and `~/Documents/Data` was not modified.

**Result in one line.** `core_licenses_GC:` is a normal **pack-mount device** for the `core_licenses` content pack, named after its mount point `G:/pack/core_licenses` and parented to the `G:` drive. Its open composes `G:/pack/core_licenses/core_licenses_data.rpf` and delegates to the `G:` device, which returned `-1` **only because that file did not exist in the package root**. The title's own appx layout manifest requires the file at exactly that path. Supplying it in the external package-root overlay (a symlink to the untouched original RPF) makes the open succeed, the retaining batch reach `inserted=7 accepted=7` with `bl=1`, the `0x1dac730` check return `al=1`, the `0x1d7b220` dispatcher run with `mode=0x2`, and the title reach the menu and stay alive.

### 15.24.1 Confirmed — the device object and its class

- The object read at `0xfc239d` (`dev = [rsi+0x10]`) carries `[dev] = base+0x62fc810` and its parent at `+0x8` is the `G:` device (`0x6ffff4cd5e80`, class `base+0x62fc550`, open `0xe4e980`). Its name at `+0x10` is `G:/pack/core_licenses`.
- The class constructor `0x165fa50` calls the base initializer `0x165fa80` (which sets `[this] = base+0x62fcaa0`), then sets `[this] = base+0x62fc810` and clears `[this+8]`; the caller then writes the name (`+0x10`) and the parent (`+0x8`).
- Class slots: `+0x20` `0x175b840`, `+0x28` **open** `0x968680`, `+0x30` `0x2758940`. The `+0x30` wrapper calls the `+0x28` open and then `[vtable+0xa0]` (`0x188ebf0`) on the result — it closes/imports a **file handle**, not the device.
- This is the same class as the successful `packroot:/appdata0.rpf` mount (`0x1473aa380`, class `base+0x62fc810`, open `0x968680`); the `G:` device itself is a different class (`base+0x62fc550`).

### 15.24.2 Confirmed — creation, ownership, and lifetime

- The path resolver chain is `0x140fc21c0` → wrapper `0x140fc2240` → name resolver `0x140968480`. `0x968480` recognises the fixed DOS device names first (`\??\`, `tcpip:`, `globalroot`, `T:`, `G:`, ...; hash table `0xb37535d9`/`0x46b0fb26`/`0x5dccb711` plus string compares) and for an unrecognised token **tail-calls `0x1428c8ec0`**.
- `0x1428c8ec0` searches the mount table at `[base+0x1478f5ec4]` (count) / `[base+0x1478f5ec8]` (0x20-byte entries) for the longest matching name and returns the mounted device. The pack device itself is built by the title's mount machinery with constructor `0x165fa50` (call sites in the mount/insert region `0x1d4c*` and in the static mount initialization `0x28c2*`), which sets the class and leaves the name (`+0x10`) and parent (`+0x8`) to the caller.
- The device therefore exists **before** the open in every run (`0xfc239d` already reads it), is owned by the mount table entry, and is **not** destroyed or unregistered while the pack is mounted. The sibling open of the pack content (`core_licenses:/data/licenses/license_additional_content.rpf`) succeeds through the same class in the same sequence (`rax=0x1558b4e90` in td17), so the device is not transient.
- No close/unregister/destroy of the device appears in the failing path. The container teardown at `0x1dac680` operates on the task's key-list container, not on the device.

### 15.24.3 Confirmed — the complete open path and the exact `-1`

```
0xfc21c0  resolver wrapper: 0x968480(path) -> sret wrapper
  0xfc239d  dev = wrapper+0x10 (pack device, name G:/pack/core_licenses)
  0xfc23b9  call [dev->vtable+0x28]  = 0x968680
    0x968680  compose [dev+0x10] + '/' + relative  via 0x140643c10
              cmp composed, local_buffer; != -> rax = -1
              == -> rcx = [dev+0x8] (G: device); call [G:->vtable+0x28] = 0xe4e980
    0xe4e980  [out] = 0; call 0xe4e9d0(path); null -> rax = -1
    0xe4e9d0  host open of  <VICTORY_PACKAGE_ROOT>/pack/core_licenses/core_licenses_data.rpf
```

- With the file absent, `0xe4e9d0` returns null, `0xe4e980` returns `-1`, `0x968680` returns `-1`, and `0xfc23c1` (`cmp rax,-1`) takes the failing branch. The `-1` is therefore the **parent `G:` open's** result, not a package-HLE or license check.
- Measured before the correction: `insert dev at=0xfc23bd text=core_licenses_GC:/core_licenses_data.rpf rax=0xffffffffffffffff` (td16, 16:41:29.763).

### 15.24.4 Confirmed — what `core_licenses_GC:` represents

- The literal pack name is **not** in the 95 MB image (no `core_licenses` hit in the image), nor in `MicrosoftGame.Config`, `microsoft_gameconfig.bin`, `Catalog000.bin`, `resources.pri` or `appxmanifest.xml`. The only data-side declaration is the title's own appx layout map `layout_3202719e-b4b4-421c-9f8f-70d1c4a7d60b_xs.xml`, chunk 3005:

```xml
<FileGroup SourcePath=".\..\..\packs\core_licenses\content\" DestinationPath="\pack\core_licenses\" Include="core_licenses_data.rpf" />
```

- Observed mapping: the `<pack>_GC` token resolves to the pack device whose mount point is `G:/pack/<pack>` (here `G:/pack/core_licenses`), and the pack's data RPF is `core_licenses_data.rpf`. `_GC` marks the game-content pack namespace; `core_licenses_GC` is **not** a licence-check device, an RPF alias for a different pack, or a loader-invented name.
- The layout declares **9** pack directories (`story000`, `story000_bvh4`, `story000_restofworld`, `shared_minigame000`, `shared_minigame000_bvh4`, `core_licenses`, `core_bvh4`, `core_restofworld`, `core_restofworld001`). The Data `pack/` directory holds 29 entries; comparing layout destination paths with the disk shows **exactly one missing directory: `pack/core_licenses/`**, and one extra, misnamed directory `pack/core_licenses_data/` (a session-made symlink farm). `core_licenses_data` is never requested by the title. The original RPF is `~/Documents/Data/core_licenses_data.rpf`, 13,536 bytes, 2025-11-22 23:49.

### 15.24.5 The correction (proven, in the external package root only)

The correction is the package-root layout, not loader or title code: present the declared file at the declared path. It is applied to the external overlay `/tmp/gta-root`; `~/Documents/Data` is untouched.

```sh
DATA="$HOME/Documents/Data"
OVL=/tmp/gta-root
rm "$OVL/pack"                       # old: one symlink to $DATA/pack
mkdir -p "$OVL/pack"
for d in "$DATA"/pack/*; do ln -s "$d" "$OVL/pack/$(basename "$d")"; done
mkdir -p "$OVL/pack/core_licenses"
ln -sfn "$DATA/core_licenses_data.rpf" "$OVL/pack/core_licenses/core_licenses_data.rpf"
```

Nothing is copied, extracted or rewritten; every pack entry remains a symlink to the original Data file.

### 15.24.6 Confirmed — the verification evidence

| Run | Package root | Probes | Open result | Retain batch | `0x1dac730` | After the teardown |
|---|---|---|---|---|---|---|
| td16 | `/tmp/gta-root` (missing dir) | full | `-1` | `inserted=5 accepted=6`, `ebx=0x4d036e00` | not reached (batch failed first) | run ends (probe fault) |
| td15 | `/tmp/gta-root` (missing dir) | full | `-1` | `5/6`, `ebx=0x4d036e00` | — | probe fault `0x14eb705a0` |
| td17 | `/tmp/gta-root-lic` (fixed) | full | handle `0x1558b4e90` | `inserted=7 accepted=7 seen=7 miss=0 refuse=0`, `ebx=0x4cd7b901` (`bl=1`) | `al=0x1` | probe fault `0x14eb70a70` |
| td18 | `/tmp/gta-root-lic` (fixed) | **none** | (license RPF opened via dstorage at 17:00:31) | — | — | **no fault; menu; 60,407 submissions in 9 m 23 s** |
| td19 | `/tmp/gta-root` (fixed) | light | handle | `bl=1` (`ebx=0x5354b901`; counts line not printed) | — | probe fault `0x14eb70a70` |
| td20 | `/tmp/gta-root` (fixed) | `0x1d7b220` only | (license RPF opened 17:12:02) | — | — | **`0x1d7b220` hit with `rcx=2`, `mode=0x2`, `count=2523`, `live294=1`**; probe fault later |
| td21 | `/tmp/gta-root` (fixed) | none, **release** | license RPF opened via dstorage at 17:14:33 | — | — | menu, then **Start**: 10 draws/frame, then the **pre-existing post-Start title `int3` at `image+0x29defb1`** (17:15:18) |

Key lines:

```text
td17 16:46:06.339 insert dev at=0xfc23bd text=core_licenses_GC:/core_licenses_data.rpf rax=0x1558b4e90
td17 16:46:06.343 insert dev at=0xfc23bd text=core_licenses:/data/licenses/license_additional_content.rpf rax=0x1558b4e90
td17 16:46:06.348 release counts inserted=7 accepted=7 seen=7 miss=0 refuse=0
td17 16:46:06.348 release result ebx=0x4cd7b901
td17 16:46:06.349 teardown branch at=0x1dac730 al=0x1
td18 17:00:31.266 dstorage: file opened path="G:\\pack\\core_licenses\\core_licenses_data.rpf"
td18 17:00:31.410 XUserAddAsync: the offline local user options=1
td18 17:00:40.384 input watch: keys [0d]
td18 last: submission=60407 (no unhandled exception)
td20 17:12:02.786 probe first hit rva=0x1d7b220 rcx=0x2
td20 17:12:02.869 mode dispatcher mode=0x2 count=2523 live294=1
td20 17:12:41.691 mode dispatcher mode=0x20 count=2764 live294=1
```

The corrected run therefore (a) opens the pack device's RPF successfully, (b) completes the retaining batch 7/7 with `bl=1`, (c) passes the `0x1dac734` assertion with `al=1`, (d) reads the licence RPF through dstorage, (e) adds the local user, (f) runs the `0x1d7b220` dispatcher with `mode=0x2` and a live `0x294` object, and (g) reaches the menu (diag run: stable at 3 draws/frame for 9 m 23 s; release run: Start accepted, 10 draws/frame). The release run then meets the **pre-existing post-Start failure** at `image+0x29defb1` (RESEARCH §13.7/§14), which is outside the licence path and is the next blocker.

### 15.24.7 Observed — the `0x14eb70a70` fault is an instrumentation artifact

- Every run with `VICTORY_PROBE` int3 probes (td15, td16, td17, td19, td20) faults in freed heap ~1 s after the teardown (addresses `0x14eb705a0` / `0x14eb70a70`; td20 also traps the image's own `int3` at `image+0x29defb1` after the second dispatcher call). The fault address and the instruction at it differ between runs and the crash follows the probe's single-step.
- The same binary and the same overlay **without probes** (td18) passes the same teardown, opens the licence RPF, adds the user, reaches the menu and runs 60,407 submissions with no exception.
- Conclusion: the fault is caused by the int3/single-step probe machinery on this multi-threaded title, not by the loader's retain path or the title. It is not treated as harmless in the sense of ignored: it is attributed to the diagnostics and no product change is made for it. Future probes must avoid hot/multi-threaded sites.

### 15.24.8 Rejected (again, with new evidence)

- **`0x292d370` is a container destroy / "299 must be empty".** Rejected. It is the batch **retain/insert** of a child-key list: `rcx` = holder, `rdx` = `{u32 count@+4, u32* base@+8}`; each key is looked up with `0x292dd50`, checked through `[holder->vtable+0x18]`, inserted through `+0x20`, and `bl=1` only when `inserted == accepted`. The failing `5/6` is one child that could not be opened.
- **The device is a fabricated loader name.** Rejected: the compiler has no `core_licenses` string; the name is composed from the pack mount point declared by the title's layout.
- **XPackage HLE `NO_PACKAGE` caused the `-1`.** Rejected: no XPackage call is on this path (the log shows no package-mount request); the pack device is created by the title's mount manager (`0x165fa50` / `0x1428c8ec0`). `mount_async` returning `E_NO_PACKAGE` remains a separate HLE limitation, not exercised here.
- **A title-side lifetime/ordering defect (device freed before the open).** Rejected: the device is valid and stable across the two opens; the open reaches the host and fails on a missing file.
- **`core_licenses:` is a separate device/alias.** Rejected: it is the same pack content device (same class, same handle in td17); the token selects the pack's content root.
- **The `core_licenses_data` directory is the correct install path.** Rejected: the layout's `DestinationPath` is `\pack\core_licenses\`; `core_licenses_data` is a session-created misnomer and is never requested.

### 15.24.9 Unresolved

- Which exact title routine composes the `<pack>_GC` token and calls the resolver first (the mount table search at `0x1428c8ec0` creates the device, but the token producer was not located; the layout XML is the only data-side declaration).
- Why the probe machinery corrupts state at the teardown (the int3/single-step VEH path); not diagnosed further because it is diagnostic-only and the clean run is stable.
- The menu-to-gameplay sequence after Start: the release run (td21) accepts Start and renders 10 draws/frame, then hits the **pre-existing** title `int3` at `image+0x29defb1` (chain `0x1d7b220 0x2225c03 0x21b7851 0x2afe5c3 0x54267e5 ...`, registers `rax=0xffc00000 rcx=0x5b5eeffe rdx=0x76 rsi=0x20`). This assert is the documented §13.7/§14 post-Start failure and is **not** part of the licence defect; it is the next blocker.
- `0x294`/`0x27e` beyond `live294=1` and `count=2523 → 2764`: not enumerated without probes.

### 15.24.10 Answers to the 19 questions (summary)

| # | Question | Answer |
|---|---|---|
| 1 | Where is the device created? | In the title's mount machinery (constructor `0x165fa50`, callers in the `0x1d4c*` mount/insert region and the static initialization `0x28c2*`); the path resolver `0x140968480` tail-calls `0x1428c8ec0`, which returns it from the mount table. |
| 2 | Who registers/owns it? | The title's mount table (`[base+0x1478f5ec4]/+0x1478f5ec8`, 0x20-byte entries); owned for the life of the mount. |
| 3 | Is it closed/unregistered? | No close/unregister/destroy of the device was observed; the `+0x30` slot closes file handles only. |
| 4 | Complete open path? | `0x140fc21c0` → `0x140fc2240` → device → `[vt+0x28]` = `0x968680` → parent `G:` open `0xe4e980` → host open `0xe4e9d0`. |
| 5 | Exact reason for `-1`? | `0xe4e9d0` could not open `<root>/pack/core_licenses/core_licenses_data.rpf`; the parent returned `-1`, propagated unchanged. |
| 6 | What is `core_licenses_GC:`? | The pack-mount device for the `core_licenses` content pack, mount point `G:/pack/core_licenses`, declared by the appx layout. |
| 7 | Which XPackage export? | None; no XPackage call is on this path. |
| 8 | HLE status? | Not involved. `mount_async → E_NO_PACKAGE` is a separate HLE limitation. |
| 9 | Does a backing package exist in the supplied data? | Yes: the original `core_licenses_data.rpf` at the Data root; the title expects it under `pack/core_licenses/`. |
| 10 | Title or HLE fault? | **Data-layout fault** (neither title logic nor HLE logic): the declared install path was absent from the package root. |
| 11 | Proven root cause? | Missing `pack/core_licenses/core_licenses_data.rpf` in the package root; the loader correctly propagated the host open failure. |
| 12 | Files changed? | `~/Documents/Data`: none. External overlay `/tmp/gta-root`: `pack` replaced by a directory of symlinks + `pack/core_licenses/core_licenses_data.rpf`. Repository: diagnostics in `crates/victory-loader/src/crash.rs` (feature-gated) and this section. |
| 13 | Tests/builds? | Diag build green; release build via `tools/macos/victory.sh` (td21). |
| 14 | Does the retain batch now succeed? | Yes: `inserted=7 accepted=7`, `ebx=...b901` (`bl=1`). |
| 15 | Does the activation run? | Yes: `0x1d7b220` hit with `rcx=2`, `mode=0x2`, `count=2523`, `live294=1`. |
| 16 | Is the UAF gone? | The probe-only UAF is an instrumentation artifact (no fault without probes). The licence path itself is clean; the release run's crash is the separate post-Start assert, not a UAF. |
| 17 | Furthest verified milestone? | Licence path complete and menu reached: licence RPF read via dstorage, `XUserAddAsync`, menu input watch (diag run stable at 3 draws/frame for 9 m 23 s; release run accepts Start and renders 10 draws/frame). |
| 18 | Next concrete blocker? | None on the licence path. The next failure is the **pre-existing post-Start title `int3` at `image+0x29defb1`** (§13.7/§14), reproduced on the release binary once Start is accepted (10 draws/frame). |
| 19 | Exact repro commands? | See 15.24.5 and the command block below. |

```sh
cd /Users/apple/Documents/VIctory-macOS-halfwave50-main-mac
VICTORY_PACKAGE_ROOT=/tmp/gta-root \
VICTORY_KEYS='20:Enter,30:Enter,40:Enter' \
VICTORY_WINDOW_MAX=1280x720 VICTORY_SPILL_SHADERS=0 \
VICTORY_SHADER_SOURCES=/tmp/shaders-rpf/sources \
tools/macos/victory.sh run --execute 'Z:\Users\apple\Documents\Data\game_scarlett_master.exe'
```

Via the official launcher, the same environment must be set for the process that opens Napoleon (the launcher spawns `tools/macos/victory.sh` with the inherited environment):

```sh
VICTORY_PACKAGE_ROOT=/tmp/gta-root open -a Napoleon
```

## 15.26 Post-Start `startContent`: the link path is complete, the ScriptStore is never asked — and the presented image is black

Scope: (1) trace the `Story000` `startContent` hand-off from the Start handler through URL construction, parse and dispatch to the content load and the ScriptStore, and establish exactly where the request stops; (2) establish whether frames are actually rendered, presented and visible, for the report "black screen but audio". Nothing below changes game data, skips the assert, or inserts store entries. All RVAs; image base `0x140000000`; data addresses are the ones used throughout this document (a loaded-image dump, so file offset = RVA).

Runs: **td27** (probe run, nine traps, `/tmp/td27.log`), **td28** (capture + audio capture attempt, `/tmp/td28.log`), **td29** (capture + target dumps, `/tmp/td29.log`). Binary: `target/x86_64-pc-windows-gnullvm/diag/victory.exe` (`--features diagnostics`), keys `20:Enter,30:Enter,40:Enter`, `VICTORY_PACKAGE_ROOT=/tmp/gta-root`, `VICTORY_WINDOW_MAX=1280x720`.

### 15.26.1 Confirmed — what the Start handler does (`0x1b6b6b0`)

The handler is one straight-line block; every step below is static (disassembly) and was observed at run time in td27.

| Step | Address | What it does |
|---|---|---|
| 1 | `0x1b6b6b0` | entry; `rsi` = UI context (observed `0x14ebf0650`, tid 276) |
| 2 | — | `[rsi+0x48] = 0x31b22b23`; and `0x31b22b23 = joaat("defaultgamemode")` |
| 3 | `0x1b6b734` | builds link #1 for mode name `DefaultGameMode`, `MODE=Current`, `newgame = 0`, stores it at `[rsi+0x50]` |
| 4 | — | `call 0x145946390` → `ebx` (a gate); if `ebx == 1` and `[0x149df77d0] > 0` then `[rsi+0x1b1] = 1` (new game) |
| 5 | `0x1b6b734` | builds link #2 for `Story000`, `MODE=Current`, `newgame = [rsi+0x1b1]`, stores it at `[rsi+0x50]` |
| 6 | `0x1b6b77d` | `call 0x142930890(link, out)`; out holds `word0`, `mode hash` at `+4`, `word2` |
| 7 | `0x1b6b782` | reads the parse result; `[rsi+0x48] = hash` when the parse returned non-zero |
| 8 | `0x1b6b7a7` | `call 0x2afc890(ctx, hash, newgame, 0)` when `ebx == 1` |

The builder is `0x2afd3e0(out, mode name, flag, useCurrent)`: it formats `"americas://%s/startContent?MODE=%s"` (literal at `0x677cd41`, `"Current"` at `0x677a379`), appends `"&NEWGAME"` when `flag`, then `"#Code"`, and finalises the string with `0x1401bd1f0`.

### 15.26.2 Confirmed — the URL built is byte-identical to a registered literal, and the parser recognises it

The six registered `startContent` literals are consecutive, and one of them is exactly what the handler produces:

| RVA | literal |
|---|---|
| `0x678388f` | `americas://Current/startContent?MODE=Current#Code` |
| `0x67838c1` | `americas://Story000/startContent?MODE=Current#Code` |
| `0x67838f4` | `americas://Current/startContent?MODE=Current&NEWGAME#Code` |
| `0x678392e` | `americas://Story000/startContent?MODE=Current&NEWGAME#Code` |
| `0x6783969` | `americas://Story000/startContent?MODE=Story000&NEWGAME#Code` |
| `0x67839a5` | `americas://Story000/startContent?MODE=Story000#Code` |

td27 (nine traps, all installed and verified `before`/`after`):

| Time | Trap | Observed |
|---|---|---|
| `18:19:41.494` | `0x1b6b6b0` | `ctx=0x14ebf0650` tid 276 |
| `18:19:41.501` | `0x1b6b734` | `start handler builds link ctx=0x14ebf0650 mode_name=Story000 newgame=1` |
| `18:19:41.510` | `0x1b6b77d` | link object at `0x14ebf06a0` |
| `18:19:41.511` | `0x2930890` | the parser is entered with that same link |
| `18:19:41.512` | `0x2930c9d` | `known link classifier link=0x16987a400 as_text=americas://Story000/startContent?MODE=Current&NEWGAME#Code` |
| `18:19:41.517` | `0x1b6b782` | `ok=0x1 word0=0x0 hash=0x5b5eeffe word2=0x1` |
| `18:19:41.520` | `0x2afc890` | `rdx=0x5b5eeffe` (the mode setter) |

So the whole front half of the hand-off works: the handler builds the canonical link (`0x678392e` verbatim, including `NEWGAME`), the classifier at `0x2930c9d` runs **inside** the parse call (0.5 ms after the parser entry and before the parse-return trap), the parse returns success with the correct mode hash, and the switch is requested. `0x5b5eeffe = joaat("story000")`, i.e. a mode id here is the name hash of the mode name, and `0x2f59a00` is the internal-id → name-hash mapper.

### 15.26.3 Confirmed — the ScriptStore pipeline is never entered at all

Two more traps were installed in the same run:

- `0x1dd66a0` — the store's asynchronous item updater (the only caller of the descriptor loader `0x2f591b0`).
- `0x2f591b0` — the descriptor load that fills a mode's entries.

**Neither fired in the whole run**, while the other seven traps fired within 30 ms of each other. The store dump printed at the assert agrees:

```
registry: scriptstore 0x6ffff71b7bc8 cached Some(...)
registry: scriptstore entries 0x148c036a0 count 1100 buckets 0x148c03020 cap 409 used 1 generation 0x1e initialized Some(1)
registry: scriptstore id 0x5b5eeffe bucket 118 first 0xffffffff
scriptstore: cached current id 0x5b5eeffe
scriptstore: source [ctx+0xc8] 0x5b5eeffe
scriptstore: entry 0: key 0xb407af85 value 0x00000000 next 0xffffffff
scriptstore: cached id not in 1100 entries
scriptstore: bucket 118 head 0xffffffff
```

That is a store whose mode cache **is** set to the right id (`+0xc8 = 0x5b5eeffe`) and whose map holds exactly one used record, for a different key, with a null value; the bucket for `0x5b5eeffe` is empty. The lookup side therefore works and the data side is absent — the store was never asked to load anything.

Static confirmation of where a request would have to be armed: image-wide there are 3147 `disp32` sites for the offset `0x1d8`; inside the class's own region (`0x1dc0000`–`0x1de0000`) there are three, and all are in the updater itself (`0x1dd66b2` reads, `0x1dd66c4` writes `0xffffffff` when it takes an item). `[store+0x1d8]` is the id of the item the store is advancing; no sibling function in that region ever arms it, so the request side is elsewhere and was not located.

### 15.26.4 Observed — the mode's own content is never requested from disk

Unchanged across td20/21/25/26/27/28/29: startup opens `script.rpf`, `movies.rpf`, `audio.rpf` and the appdata/shader/anim/level/navmesh/texture/audio packs; about 12 s after the switch, `pack\story000_restofworld\story000_restofworld.rpf` (`18:19:53.718`) and `pack\story000_bvh4\story000_bvh4.rpf` (`18:19:53.818`). **`pack\story000\story000.rpf` and any `story000_script` pack are never requested**, although the external overlay `/tmp/gta-root` contains them. The assert follows about 21 s after the switch (`18:20:02.8`, `0x29defb1`, `rax=0xffc00000 rcx=0x5b5eeffe`).

### 15.26.5 Where the request stops (the answer to the mission's question)

| Stage | Status | Evidence |
|---|---|---|
| Start handler entered | Confirmed | trap `0x1b6b6b0` |
| URL constructed | Confirmed | trap `0x1b6b734`, string identical to `0x678392e` |
| URL classified as a known link | Confirmed | trap `0x2930c9d` with that text |
| URL parsed | Confirmed | `ok=1`, `hash=0x5b5eeffe` |
| Mode switch dispatched | Confirmed | trap `0x2afc890`, `rdx=0x5b5eeffe` |
| Mode's content requested | **Not observed** | no request; the mode's own packs are never opened |
| Store item queued/advanced | **Not observed** | traps `0x1dd66a0` and `0x2f591b0` never fire |
| Store populated for the mode | **Absent** | bucket 118 empty, `+0xc8` already `0x5b5eeffe` |

The request does not "disappear" between URL construction and dispatch — that chain is complete and correct. It stops **between the mode switch and the store's asynchronous item request**: nothing arms `[store+0x1d8]`, so the updater is never called, so `0x2f591b0` never runs. The assert is the first component that needs the result.

### 15.26.6 Hypothesis — what the missing step is

The store's item carries a descriptor blob formatted as `memory:$<ptr>,<len>,<count>:<name>` with the name `0xfaed44a8` (built in the updater; the literal `"0xfaed44a8"` at `0x6788ce6` has exactly one code reference, `0x1dd6801`; the 32-bit value itself has exactly one data reference, `0x40ead58`). Such an item can only come from a content request that reads that resource out of a pack and hands the blob to the store. Since the mode's own packs are never opened either, the hypothesis is that **one step ("start the mode's content") is never taken for this session, and that step is what both mounts the mode's pack and arms the store item.** Its identity is unresolved (15.26.8).

### 15.26.7 Confirmed — frames are rendered and presented, and the presented image is black

Presentation is exercised: `title window fitted to the screen width=3840 height=2160 to=(1280,720)`, `presenting to a window width=3840 height=2160 format=28`, `presenting a title texture frame=1 width=3840 height=2160 swap_format=28`, eleven `frame presented` lines in a 70 s run at 20–27 fps, `Present(0, DXGI_PRESENT(0))` per frame. Drawing is exercised too: `frame=512 draws=2411 drawn=950 dispatches=258 dispatched=258`, `frame=1024 draws=3813 drawn=3378 dispatches=512 dispatched=512`.

But what is presented has no pixels. `VICTORY_CAPTURE` reads the presented source texture back after its list has been executed and waited for (the present-ahead relay is **off** by default in these runs — `VICTORY_LANDER` is unset, `relay::on()` is false, `goes_ahead` is false — so the read-back is not racy): twelve captures, frames 1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 700, 1024, all 1920×1080, every one `mean=0.0 max=0 non-black-pixels=0` — and all twelve files are byte-identical (md5 `5f58f896c300f3002eeddf7acf9de5da`), as are the two independent td29 captures at frames 256 and 512, so the second run reproduces the first exactly. The 4×4 probe the queue keeps agrees (`a black frame after a frame that was not frame=1 … draws=0`, `levels after the black frame frame=7 levels=[0, 0, 0, 0, 0, 0, 0]`).

The title's own render targets are black as well (`VICTORY_DUMP_TARGETS`, frames 256 and 512): every 3840×2160 target of formats 28, 19 and 29 dumps to a `-black` PNG with `target values (8-bit, RGBA) low=[0,0,0,0] high=[0,0,0,0] zero=[8294400,…]` — i.e. all 8294400 pixels zero. The only target with content is a 33×33 `format=10` compute target (`p50=0.25 p99=1.0 nonzero=1.0`).

Audio, for contrast, is alive: `audio decoder connected streams=256`, `audio DSP connected base_length=393216`, and `movies.rpf` is opened at startup — the startup movie plays, which is exactly the reported "black screen but I hear the game's audio".

Two vertex shaders have no host pipeline (`hash=7f99764cd5ce1592` and `hash=65868334becf7624`, both `len=396`, `error=not a DXBC container`), and their draws are dropped: `dropped 7.5/frame` and `dropped 0.8/frame`. That is far too few to turn 3378 draws into a black image.

### 15.26.8 Unresolved

- Which component arms `[store+0x1d8]` and ticks `0x1dd66a0`. The updater appears in no code reference: the only pointer to it is the descriptor-table slot at `0xacadaf8`, and that table's consumer was not located.
- What the store's single used record (`key 0xb407af85`) is. It is not `joaat` of `defaultgamemode`, `story000`, `story000_script`, `boot`, `startup`, `menu`, … and its value is null.
- Whether the mode's content is meant to come from `pack\story000\story000.rpf` or from a `story000_script` pack. Neither is requested; the overlay contains both names.
- Which pipeline should paint the menu/movie into the 3840×2160 target. No captured frame and no dumped target shows a single non-zero pixel, so the loss is upstream of presentation but its cause is not yet isolated (view state, geometry, or the movie's upload path are all open).

### 15.26.9 Rejected

- **R1** "the link is never built for `Story000`" — built, verbatim `0x678392e`, with `NEWGAME` set because the new-game gate was 1 (15.26.2).
- **R2** "the link is not recognised or the parse fails" — the classifier sees that exact text, `ok=1`, `hash=0x5b5eeffe`.
- **R3** "dispatch is skipped" — `0x2afc890` is entered with `rdx=0x5b5eeffe`.
- **R4** "the store is queried with the wrong mode id" — the store's cached id and `[ctx+0xc8]` are both `0x5b5eeffe`; only the entries are missing.
- **R5** "the black screen is a window/layer/swapchain visibility problem" — the image copied into the back buffer, and the title's own targets, are black; a hidden window would still contain pixels.
- **R6** "audio proves something is rendering" — the audio path is APU/DSP-side and the startup movie is open; black video with movie audio is the exact reported symptom.

### 15.26.10 Answers to the mission's questions

| # | Question | Answer |
|---|---|---|
| 1 | Is `startContent` built with the right mode? | Yes: `Story000`, `MODE=Current`, `NEWGAME` (15.26.2). |
| 2 | Is it byte-identical to a known link? | Yes, `0x678392e`. |
| 3 | Does the classifier run on it? | Yes, at `0x2930c9d`, inside the parse. |
| 4 | Does the parse succeed? | Yes, `ok=1 hash=0x5b5eeffe word2=1`. |
| 5 | Is the mode switch dispatched? | Yes, `0x2afc890` with that hash. |
| 6 | Is the mode's content requested? | No request observed. |
| 7 | Is the ScriptStore's updater ever called? | No: trap `0x1dd66a0` never fires. |
| 8 | Is the descriptor loader ever called? | No: trap `0x2f591b0` never fires. |
| 9 | Is the store populated for `Story000`? | No: bucket 118 empty, one unrelated used record. |
| 10 | Where does the request stop? | Between the mode switch and the store's item request (15.26.5). |
| 11 | Are frames rendered? | The title submits thousands of draws and dispatches and the GPU runs them; they write no colour. |
| 12 | Are frames presented? | Yes: `Present` per frame, present lines, 20–27 fps. |
| 13 | Are they visible / non-black? | No: 12/12 captured presented frames are all-zero; the title's own targets are all-zero. |
| 14 | Could the read-back be a race? | No: the present-ahead relay is off in these runs, so the copy is executed and waited before the map. |
| 15 | Does audio explain the report? | Yes: the APU/DSP path is connected and `movies.rpf` plays while the picture is black. |
| 16 | Files changed for this section? | `crates/victory-loader/src/crash.rs` only (diagnostics-gated probes and log blocks). No game data, no store writes, no assertion changes. |

### 15.26.11 Repro

```sh
cd /Users/apple/Documents/VIctory-macOS-halfwave50-main-mac
cargo build --profile diag -p victory --features diagnostics --target x86_64-pc-windows-gnullvm
# probe run (nine traps)
PROBES='1b6b6b0:41,1b6b734:e8,1b6b77d:e8,1b6b782:41,2930890:41,2930c9d:48,1dd66a0:41,2afc890:41,2f591b0:41' /tmp/run-td27.sh > /tmp/td27.log 2>&1
# presented frames + the title's targets
VICTORY_CAPTURE=/tmp/cap29 VICTORY_CAPTURE_FRAMES=256,512 VICTORY_DUMP_TARGETS=1 /tmp/run-td29.sh > /tmp/td29.log 2>&1
python3 /tmp/pngstat.py /tmp/cap29/frame-256.png /tmp/cap29/frame-512.png
```

The capture dumps live in `/tmp/cap28` (frames 1…1024) and `/tmp/cap29` (same frames plus the per-target dumps); both are diagnostics-build only.

## 15.27 — ScriptStore request producer and first black-frame dependency

Session span: 2026-12-04 23:57 → 2026-12-05 00:2x UTC. Baseline re-verified before any change:
`RESEARCH.md` 3744 lines (§15.26 at 3586), `crates/victory-loader/src/crash.rs` 5007 lines (diagnostics probes only),
diag `target/x86_64-pc-windows-gnullvm/diag/victory.exe` 101251584 B Dec 4 23:48, release `…/release/victory.exe`
97428992 B Dec 4 22:44 (untouched this session), `/tmp/cap28` 12 files and `/tmp/cap29` 30 files intact,
overlay `/tmp/gta-root` unchanged (`pack/core_licenses/core_licenses_data.rpf` still a symlink to `~/Documents/Data/…`),
11 GiB free. `/tmp/image.bin` (184995840 B) remains the flat image where file offset = RVA.

All addresses below are RVAs. `ndisasm` output through `/tmp/imgdis.py` prints absolute VAs (base + RVA);
every target in this section was recomputed as a raw RVA so that `e8 rel32` scans match (this caught one
false negative: a call printed as `0x1452ffc50` is the RVA `0x52ffc50`).

### A. ScriptStore orchestration

**A1. `0xacadaf8` is not a descriptor slot — it is a function-boundary record (Confirmed; corrects §15.26).**
The 4-byte words around it are
`0x67a0f28 0x1dd6270 0x1dd6373 | 0x67a6bf0 0x1dd6380 0x1dd644c | 0x67a0d64 0x1dd6470 0x1dd6691 | 0x67a5d6c 0x1dd66a0 0x1dd68a1 | 0x67a7ee4 0x1dd68b0 0x1dd69d3 | 0x67a0cc4 0x1dd69e0 0x1dd6d36 …`
— triples of {.rdata pointer, begin-of-code RVA, end-of-code RVA} that tile consecutive, non-overlapping
functions (the 15-byte gaps `0x1dd6691→0x1dd66a0` and `0x1dd68a1→0x1dd68b0` are inter-function padding).
The .rdata members decode as x64 unwind info (`01 <prologue codes>`, e.g. `01 13 0a 00 13 01 09 01 0c 30 0b 50 …`).
A callback/descriptor table does not tile code ranges this way. **Therefore `0xacadaf8` is the .pdata
entry for `0x1dd66a0`, not a consumer, and §15.26's "descriptor-table slot" (Rejected).** The consequence is
stronger than before: the updater has **no data reference and no direct `call` anywhere in the image**, so the
only way it can run is an indirect call from state the static image does not pin down.

**A2. Nothing in the store's translation unit arms the in-flight field (Confirmed).** Image-wide the disp32
`0x1d8` occurs 3147 times; inside `0x1dc0000–0x1de0000` only three sites exist, all inside the updater
(`0x1dd66b2` read, `0x1dd66c4` write of `0xffffffff`). The arm-site is in another translation unit.

**A3. The store has a status protocol, and the failing component is the one that reads it (Confirmed).**
`0x5ae8980` (`sub rsp,0x38`; `mov rax,[rel 0x149dd7bc8]`; `lea rcx,[rel 0x149dd7bc8]`) returns a 2-dword status
through `r8`: `mov dword [r8],0x3` and `mov dword [r8+8],0xb407af85` — both **constants**. Its callers are
`0x2bb6d27` and `0x5ae8932`. The first lives in function `0x2bb6d10`, whose only caller in the image is
**`0x29df04f`, inside the function that asserts at `0x29defb1`**: both sites are in the single function whose prologue is at `0x29deb90` (the assert 0x3e0 bytes in, the call 0x4bf bytes in; verified by backward `int3`-padding scan, not by the §15.26 shorthand `0x29def70`, which is an interior label). That function therefore
(a) hits the empty-handle assert, (b) asks the store for its status (receives state `3`, content `0xb407af85`),
(c) on a failed sub-check calls `0x41c82b20` with `cx=0xffff`, then (d) looks content `0xb407af85` up through
`0x52ffc50` (5 call sites in the image) and calls `0x5a05310`, `0x5ad6140` on the result. `0x2bb6d3b` also
holds a second title `int3` guarded by `test ~status,0x3fffff` (not reached in our runs: state `3` passes).

**A4. `0xb407af85` is the store's tracked content id, not a name hash (Confirmed negative; Hypothesis for identity).**
Brute force over **127 927** distinct printable strings of the whole image finds **no** string whose joaat *or*
FNV-1a is `0xb407af85` (the method is validated: the same scan returns `DefaultGameMode→0x31b22b23` at
`0x678378f` and `Story000→0x5b5eeffe` at `0x67896cc`). The raw bytes also do not occur in `Catalog000.bin`,
`story000.rpf` or `pack/script/script.rpf`. It is used as an argument in exactly three code sites
(`0x2bb6d92`, `0x5ae89a5`, and the pair above). So it is a title-internal content/component id.

**A5. The store is not idle: it holds one unanswered record (Confirmed by the §15.26 dump re-read).**
The dump's single entry `key 0xb407af85 value 0x00000000` is keyed by *the same id its status reports*.
Combined with status `3`, `[store+0x1d8] = 0xffffffff` and an empty bucket 118, the reading is: a request for
`0xb407af85` **was registered** and a placeholder record was inserted, but no *item* was ever allocated for
it, so the per-item updater `0x1dd66a0` never runs and `0x2f591b0` is never reached. §15.26's "the store is
never asked" is therefore refined (Hypothesis refined): the arrival of the request is not the missing step;
**the missing step is item creation/queueing and the tick that would drive it.**

**A6. Unresolved (A).** (i) the function that inserts into the store's map (only three static references to
the object exist: `0x64f66`, `0x6512e` (both `lea rcx,[0x9dd7bc8]` in init/TLS code) and `0x5ae8993`);
(ii) which scheduler ticks the store (updater has no reference at all); (iii) the meaning of `0xb407af85`
(its low 22 bits are `0x07af85` = 503685, which is the width of the mask the caller applies);
(iv) why the title never requests `pack\story000\story000.rpf` or a `story000_script` pack although both
exist in the overlay.

**A7. No correction was made.** No evidence identifies a VIctory-side omission in this chain: the observed
stop is a title-side record that nothing advances, and the only VIctory-visible candidates (§15.24's package
device) are already fixed. Fabricating the record, arming `+0x1d8` or calling the loader was not done.

### B. Render pipeline

**B1. The 4K targets are bound and read back zero; the only attributed producer in the frame is one compute (Confirmed).**
Dump names carry the title address and the pipeline that rendered to or wrote the texture (`capture.rs:235`, `:409`,
`:442` — `TARGETS` is filled with the textures the frame's lists rendered to or wrote):
`frame-256-00-0x4d7d35b0-33x33-f10-by-compute052a2316a03b9ba1.png`,
`frame-256-01-0x1039dfc0-3840x2160-f28-black.png`, `frame-256-02-0x1039e090-3840x2160-f19-black.png`,
`…-f29-black.png` (2 more). Only the 33×33 has a writer; every 4K plane is zero and unattributed.
The two 4K addresses differ by `0xd0`, i.e. they are adjacent **descriptor/heap slots**, not pixel stores.

**B2. There is no raster-state diagnostic at all (Confirmed).** `td29.log` contains 0 occurrences of
`viewport`, `scissor`, `raster` or `cull`. 3378 `drawn` draws therefore say nothing about fragments.

**B3. Resource-side evidence that the inputs are empty (Observed).** `bindless` reports 0 textures
uploaded/frame through the first frames, then 3 title-written textures total; and `left null: … placed
texture 545` grows to `14229` views over `12849` addresses / 492 MB. `movies.rpf` is opened through
DirectStorage (`dstorage: file opened path="G:\\movies.rpf"`), audio is connected (`audio decoder
connected streams=256`, `audio DSP connected base_length=393216`) — and no video texture is ever reported
as title-written at 3840×2160.

**B4. Hypotheses for the black frame, in order of support.** H1 (best supported): the draws rasterize with
null SRVs/heap views, so every fragment is transparent black and clears are `0,0,0,0` — it explains full draw
counts, all-zero 4K planes, the single non-zero compute plane, and the 14 229 null placed-texture views.
H2: the movie/UI pipeline is one of the untranslated ones (the two known ones drop only 8 draws/frame, so a
third, common pipeline would have to be involved). H3: viewport/scissor or OM state mistranslation —
untested and unmeasurable today because B2 shows nothing is logged.

**B5. Next experiments (each answers one question; none is a trap in a hot path).**
(i) `VICTORY_DRAW_TRACE=<frame>:<n>`: for the first *n* draws of one frame log pipeline hash, the RT0
resource address/size/format, `RSSetViewports`/`RSSetScissorRects` values as set, vertex/index counts, and the
number of sampled resources that resolve to **null**. Separates H1 (nulls) from H3 (viewport).
(ii) Dump the SRV contents of that draw's pixel shader (the existing `VICTORY_TRACE_READS` path already
prints `read texture … not all zero / all zero`): if the movie texture reads all-zero, the defect is
decode/upload (B3), not rasterisation.
(iii) Identify the consumer of the 33×33 `f10` compute output (`by-compute052a2316a03b9ba1`) to learn which
graphics path is supposed to read compute output and never runs.

**B6. No correction was made**, no graphics code was touched, and no visible frame was produced or claimed.

### Status table

| claim | label |
| --- | --- |
| `0xacadaf8` is the .pdata record of `0x1dd66a0`, not a callback slot | Confirmed |
| updater `0x1dd66a0` has no data reference and no direct caller | Confirmed |
| no write of `[store+0x1d8]` exists in `0x1dc0000–0x1de0000` besides the updater's own clear | Confirmed |
| the assert function itself queries the store status and gets `{3, 0xb407af85}` | Confirmed |
| `0xb407af85` is not a joaat/FNV-1a of any of 127 927 image strings | Confirmed |
| the store holds one pending record keyed by that id with value 0 | Observed |
| the request arrived; item creation/scheduling is the missing step | Hypothesis (refined §15.26) |
| the 4K targets are bound (they appear in `TARGETS`) and read back all zero | Confirmed |
| only one compute output is attributed non-zero in the frame | Confirmed |
| draws rasterize with null sampled resources | Hypothesis, untested |
| a visible frame exists | Rejected — none |

### Repro

```
python3 /tmp/a2.py     # string→joaat dictionary (DefaultGameMode, Story000)
python3 /tmp/a3.py     # disp32 0x131 store scan (rejected as non-discriminating)
python3 /tmp/a5.py     # RIP-relative refs into 0xacadaf8 and 0x9dd7bc8
python3 /tmp/a8.py     # e8 rel32 caller scan (validated on 0x1dd6835 → 0x2f591b0)
python3 /tmp/a10.py    # function start before 0x5ae8993 and its callers
python3 /tmp/imgdis.py 0x2bb6ce0:0xd8   # readiness check that reads the store status
python3 /tmp/imgdis.py 0x5ae8980:0x28   # the status getter ({3, 0xb407af85})
```


## 15.28 — ScriptStore placeholder provenance and the first black-frame dependency

Baseline: no git repository exists (nothing initialised, nothing committed). `RESEARCH.md` was 3878 lines
with §15.27 at 3746; release `…/release/victory.exe` Dec 4 22:44 97428992 B untouched; diag `…/diag/victory.exe`
Dec 4 23:48 reused **without a rebuild**; 10 GiB free before the run, 6.4 GiB measured immediately
after it, and 9.4 GiB a few minutes later: the dip was transient cache/work-tree pressure, not artifacts
(`/tmp/vreg30` is 288 K and `/tmp/cap30` 168 K). `/tmp/cap28`, `/tmp/cap29` and every
log retained. New artifacts are `/tmp/td30.log`, `/tmp/cap30`, `/tmp/vreg30`, `/tmp/run-td30.sh`, `/tmp/an30.py`.

### A. ScriptStore placeholder provenance

**A1. The status getter is a virtual call that hands the store a pre-filled status record (Confirmed).**
`0x5ae8980` is 0x31 bytes: `sub rsp,0x38`; `mov rax,[rel 0x149dd7bc8]` (the store's vtable at +0);
`mov rdx,rcx`; `lea r8,[rsp+0x28]`; `lea rcx,[rel 0x149dd7bc8]`; `mov dword [r8],0x3`;
`mov dword [r8+8],0xb407af85`; `call qword near [rax+0x10]`. So the store's **slot 2** receives
`(this = store, rdx = caller's out, r8 = &{3, 0xb407af85})`. The `{3, 0xb407af85}` pair is *constructed in the
caller of the call*, i.e. inside this getter, not read from the store's fields.

**A2. That reframes the one map entry (Hypothesis; corrects §15.27's reading).** The dump that showed
`key 0xb407af85 value 0` was taken *at the assertion* — i.e. after `0x29deb90` had already called this getter.
The second dword of the record, `0xb407af85`, is precisely the value the getter hard-codes, so the entry is
most simply explained as the **status record this virtual call writes** (content = the id it reports), not as a
content placeholder inserted earlier by a request. Consequences: (a) §15.27's "a request was registered" is
**Rejected** as unproven; (b) the open question becomes *whether anything ever asked the store for content at
all*. Distinguishing test: dump [+0x1d0..+0x1d8] **before** `0x29deb90` runs (e.g. at the Start handler's
return); if the map is empty there, nothing ever requested content.

**A3. Caller chain, verified end to end (Confirmed).** getter `0x5ae8980` ← `0x2bb6d27` (in `0x2bb6d10`) ←
`0x29df04f` (in `0x29deb90`). `0x29deb90` was confirmed by backward `int3`-padding scan as the enclosing
function of both the assert `0x29defb1` (0x3e0 in) and the call `0x29df04f` (0x4bf in). Inside `0x2bb6d10`,
`0x2bb6d2c` loads `[rdi]` (the returned state), computes `not eax`, and tests `0x3fffff`: the `int3` at
`0x2bb6d3b` is only reached when all low 22 bits of the state are set. State `3` passes, so this component
**does not** treat 3 as terminal: it goes on to `0x2bb6d3e` (reads `[store+0x8]` = `0x9dd7bd0`), and later
`0x2bb6d92` looks content `0xb407af85` up through `0x52ffc50` (5 call sites image-wide) and calls
`0x5a05310`, `0x5ad6140` on the result.

**A4. State 3's semantics: Unresolved.** No switch on the value exists on this path, and no other producer of
states is reachable statically (`0x5ae8980` is the only writer of this record). The only arithmetic on it is the
`~state & 0x3fffff` mask. The consumer neither waits nor retries here — it proceeds to the content lookup.

**A5. Item lifecycle: still not identified.** The updater `0x1dd66a0` has no direct `call`, and the store's
translation unit contains no writer of `+0x1d8` other than the updater's own clear. The one new structural
fact is that the store's methods are reached **through its vtable** (`[store]+0x10` = slot 2 at least), so a
direct-call search cannot find the tick either; the vtable must be read at runtime (it is zero in the file).

### B. Graphics draw-state experiment

**B1. Run.** `/tmp/run-td30.sh` on the unchanged diag artifact: `VICTORY_LOG=victory_gpu::draw=debug,victory_gpu=info`,
`VICTORY_CAPTURE=/tmp/cap30`, `VICTORY_CAPTURE_FRAMES=700`, `VICTORY_DUMP_TARGETS=1`, same keys as td29.
Exit 5 at the title assertion; 19668 log lines; **70** draw trace lines, not 24 at frame 700: the tracer's
64-draw budget (`TRACED < 64`, draw.rs:1975) is consumed before frame 700, and frame 700 was not in
`capture::listed`, so the experiment produced the **first ~64 draws of the run** instead. This is recorded as a
shortfall of the experiment, not of the title.

**B2. Per-draw state (Confirmed, draw.rs:2011 line format).** 69 of 70 traced draws render to
`["3840x2160 f28"]`, one to `["3840x2160 f29"]`. Every one has
`view Some("3840x2160 at 0,0 depth 0-1")` and `scissor Some("0,0..3840,2160")`. **The viewport and scissor are
correct and non-empty on every traced draw, so H3 (viewport/scissor translation) is rejected for these draws.**

**B3. Sampled descriptors are mostly null (Confirmed).** Across the 70 draws the `reads` lists contain
**99 sampled/constant descriptor references: 83 `slot null`, 13 `slot made`, 3 `slot stale`.** Example, a
fullscreen draw: `0602c2384acbb3b2 Srv s0+0: placed uav=false dim 1 128x1 f0 layout 0x1 at 0x119cde20 slot null`
— the title's view exists, the host heap slot is a null descriptor. This is the same condition `bindless`
reported as `left null: … placed texture 14229` (§15.27 B3). **H1 (null sampled inputs) is supported** for the
traced draws; it is not yet proven for frame 700/1024, which were not traced.

**B4. The traced draws cannot write anything but black even when they run (Observed).** The fullscreen
triangles are `vb 0x119cef30 4080 stride 24 verts [-1,1,0] [-1,-1,0] [1,-1,0]` (screen-covering), and the
constant buffer bound to the pipeline that draws them reads `[0.0, 0.0, 0.0, 0.0]`
(`edc1cad8ffb79bc9 Cbv s0+0: Constant(0x119cff20, 96)`). Geometry covers 3840×2160, output is a zero colour.

**B5. Frame-1024 counters in this run**: `draws=4023 drawn=3623 dispatches=512 dispatched=512`; captures were
written for frames 1…1024 into `/tmp/cap30` (the power-of-two schedule took effect even though only 700 was
listed — `VICTORY_CAPTURE_FRAMES` merges with the built-in set), and `frame-1024.png` is byte-identical to the
td28 capture (md5 compared; both all-zero).

### C. Movie and texture path
No new evidence. The first traced draws (frames ≪ the movie's first frame) already sample mostly-null
descriptors, so the black is established before any movie frame could be sampled. Audio and `movies.rpf`
open are unchanged from §15.27 and still do not evidence video decode.

### D. 33×33 compute resource
Not investigated this session (no new evidence); §15.27 D stands: `0x4d7d35b0`, 33×33 f10, written by
`compute052a2316a03b9ba1`, the only attributed non-zero target in the frame.

### E. Conclusions
| claim | label |
| --- | --- |
| `0x5ae8980` makes a virtual call `[store+0x10]` with `{3, 0xb407af85}` built in the getter | Confirmed |
| the map entry is most simply that status record, not a content placeholder | Hypothesis (revises §15.27) |
| a request for content ever existing | Rejected as unproven |
| state 3 is terminal/loading | Unresolved (no evidence either way) |
| the tick/queue path is reached by direct call | Rejected (store is reached virtually) |
| RT0 is the 4K f28 target with a full viewport and scissor on every traced draw | Confirmed |
| 83 of 99 sampled descriptors are null host slots | Confirmed |
| H3 viewport/scissor mistranslation for the traced draws | Rejected |
| H1 null sampled inputs | Supported for the traced draws; unresolved for later frames |
| a visible frame exists | Rejected — none |

**Next highest-value experiment (one run).** Make the draw tracer selectable by frame (`VICTORY_DRAW_TRACE=<frame>`,
diagnostics-only, no rebuild of release): trace every draw of frame 900 with the same `trace` line, then, for the
draw whose `reads` show a non-null SRV, dump that texture through the existing `VICTORY_TRACE_READS` path.
Second: in the same build, dump `[store+0x1d0..+0x1d8]` at the Start handler's return (before `0x29deb90`), which
settles A2 without any watchpoint.


## 15.29 — Descriptor materialisation and runtime ScriptStore lifecycle

Baseline verified before any edit: release `…/release/victory.exe` 97428992 B Dec 4 22:44 (untouched), diag
`…/diag/victory.exe` 101251584 B Dec 4 23:48, 9.5 GiB free, no git repository (none created).
`/tmp/td30.log`, `/tmp/cap28`, `/tmp/cap29`, `/tmp/cap30`, `/tmp/vreg30` and all earlier research kept.
New this session: one diagnostics-only source change, one diag build, one run: `/tmp/td31.log`, `/tmp/cap31`,
`/tmp/vreg31`, `/tmp/run-td31.sh`, `/tmp/an31.py`, `/tmp/an31b.py`.

### A. Frame-selectable draw tracing
**Implemented** in `crates/victory-gpu/src/draw.rs` (+19 lines, inside the `diagnostics` feature):
`fn forced_frame()` reads `VICTORY_DRAW_TRACE=<frame>` once (`OnceLock`, `parse::<u64>`, absent ⇒ `None`), and
`trace()` computes `frame = presented()+1` and, when that equals the forced frame, traces the **first 24 draws
of that frame** with a dedicated counter, logging `draw trace: frame 900 selected (first 24 draws)` once.
Legacy behaviour is byte-for-byte unchanged when the variable is unset (same `TRACED < 64` rule, same
`capture::listed` rule). Built with
`cargo build --profile diag -p victory --features diagnostics --target x86_64-pc-windows-gnullvm`
→ `Finished` in 40.41 s, 2 warnings (not inspected), `target/…/diag/victory.exe` 101227520 B Dec 5 08:30.
Run: `/tmp/run-td31.sh` (`VICTORY_DRAW_TRACE=900`, `VICTORY_CAPTURE_FRAMES=900`, `VICTORY_CAPTURE=/tmp/cap31`,
`VICTORY_DUMP_TARGETS=1`, `VICTORY_LOG=victory_gpu::draw=debug,victory_gpu=info`, same keys/prefix as td30).
Result: exit 5 at the title assertion, 87 trace lines = 63 legacy (first 64 budget) + **24 from frame 900**, and
the INFO selection line is present ⇒ **frame 900 was reached and was the traced frame**; the budget was not
spent on earlier frames. Frames seen: `frame=256/512/1024` counters, last `draws=4183 drawn=3743`.

### B. Descriptor materialisation
All 24 selected draws: RT0 `["3840x2160 f28"]`, `view Some("3840x2160 at 0,0 depth 0-1")`,
`scissor Some("0,0..3840,2160")` — **H3 (viewport/scissor) rejected again, now explicitly at frame 900**.
Sampled references at frame 900: **33 `slot null`, 2 `slot made`, 6 `slot stale`** (early frames: 81 null,
0 made, 0 stale). By class, the null ones are SRVs of *placed* resources, CBVs, and one full 4K SRV; the made
ones are the 96-byte constant buffer of the fullscreen tint pass.

**The 4K image itself is sampled, and its descriptor is sometimes materialised (Confirmed).** The key line,
from a full-screen quad draw (`pipeline 0x4bf3ec0`, `vb 0x11decb70 4080 stride 24`, verts
`[0,0,0] [0,2160,0] [3840,2160,…]`):

```
0602c2384acbb3b2 Srv s0+0: placed uav=false dim 1 128x1 f0 layout 0x1 at 0x11c4de20 slot null
0602c2384acbb3b2 Cbv s0+16: Constant(0x11c4dc40, 480) [1.0, 0.0, 0.0, 0.0] slot null
a78d088fa55aa495 Sampler s2+0: ImmediateSampler
a78d088fa55aa495 Srv s0+8: 3840x2160 f28 flags 0x1 mem 0xf270c0000 words [28, 4, 5768, 0, 0, 1, 0, 0, 0, 0] slot null
```

i.e. the composite pass cannot read the 4K source plane (its slot is null) *or* its tint CBV. Across the 24
draws there are **3 references to a `3840x2160 f28` SRV, of which 2 are non-null**: the same title-side view
does reach a host descriptor in other draws. So materialisation is neither wholly absent nor a raster defect;
**it is per-slot and inconsistent**, and the draws that would produce the visible image are on the null side.
Early frames are uniform instead: 20 of 20 4K SRV references null.
Finding per §2.3's stage list: stages 1–3 (resource, title view, view received) are present; stage 6–7
(host descriptor creation and view→slot mapping) is where the inconsistency lives. Which of 6/7 fails for a
given slot is **not yet proven** — the tracer reports the heap slot's content (`describe_slot`) but not the
code path that wrote it.

### C. Render pipeline
RT0/viewport/scissor as above. Two state observations that matter and are **not** proven faults:
(i) the fullscreen tint pass (`pipeline 0x25b58a60`) binds `Constant(0x11def210, 96) [0.0,0.0,0.0,0.0]` with
`slot made` — a zero tint is plausible for a fade-from-black, so it is not classified as a failure;
(ii) `pipeline 0x2254a230` binds `vb 0x14a9498c0 1037376 stride 16` whose first vertices decode to
`-2.28e20`-scale values, and its CBV is `slot stale` with `[3.77e-5, -5.8e-13, 0.0, 0.127]` — geometry that
cannot rasterise into a sensible image. Whether that is title data for a decal/particle pass or a translation
error is **unresolved**.
Blend/write-mask/rasterizer state: still **no** logging exists, so it is untested rather than correct.

### D. Movie and menu resources
No progress on decode/upload this session; the frame-900 composite already fails to sample the 4K plane, so the
movie path is not the first blocker observed. `/tmp/cap31/frame-900.png` and `frame-1024.png` are
md5 `5f58f896c300f3002eeddf7acf9de5da` — the verified all-zero image.

### E. 33×33 compute resource
Not re-investigated (§15.27 D stands: `0x4d7d35b0`, 33×33, f10, `compute052a2316a03b9ba1`).

### F. ScriptStore runtime structure
**Not performed this session.** No loader probe and no second run were added, so no claim is made about the
runtime vtable, slot 2's implementation, the store fields at Start, or item/queue state. §15.28's static
results stand, including the correction that `{3, 0xb407af85}` is constructed by the getter and handed to
vtable slot 2. The mission's separate store run remains open.

### G. Conclusions
| claim | label |
| --- | --- |
| `VICTORY_DRAW_TRACE` selects by frame and does not consume the budget early | Confirmed (run td31) |
| 24 draws of frame 900 traced, all RT0 = 3840x2160 f28, full viewport/scissor | Confirmed |
| frame-900 sampled slots: 33 null / 2 made / 6 stale | Confirmed |
| the composite draw cannot sample the 4K plane (slot null) nor its tint CBV | Confirmed |
| the same 4K view does reach a host slot in other draws (2 of 3 refs) | Confirmed |
| the defect is upstream of rasterisation and per-slot | Hypothesis (supported) |
| viewport/scissor translation | Rejected as cause |
| zero tint CBV is a fault | Unresolved (probably intentional) |
| runtime vtable / slot 2 / item lifecycle | Unresolved — not executed |
| visible image / menu / gameplay | Rejected — none |

**Next:** dump, in one run, the *host* side for the null 4K SRV slot — `bindless` slot index, heap identity,
and the title view's `words` — immediately at the draw that fails to sample it, to decide between "slot never
written" (registration missing) and "slot written by a different view" (identity/aliasing). §15.28's store dump
at the Start handler's return remains the second, independent experiment.


## 15.30 — Frame-900 composite descriptor provenance

Baseline re-verified: release `…/release/victory.exe` 97428992 B Dec 4 22:44 untouched; diag
`…/diag/victory.exe` 101227520 B Dec 5 08:30 (the §15.29 artifact); 9.1 GiB free; no git repository.
`/tmp/td31.log`, `/tmp/cap31`, `/tmp/vreg31` and all earlier artifacts retained. **No build and no run were
performed this session**, so no new slot or heap identity was observed; §15.29's identifiers stand
(`a78d088fa55aa495`, `0602c2384acbb3b2`, view `[28,4,5768,0,0,1,0,0,0,0]`, `mem 0xf270c0000`).

### A. Descriptor lifecycle — what the source establishes
`crates/victory-gpu/src/descriptor.rs` documents the design in three comments that reframe the question:
`descriptor.rs:560` "Makes the views of slots `slots` that were **left null** (textures the title …)";
`descriptor.rs:713` "views **left null** when their textures were given up"; `descriptor.rs:746` "textures
`textures` (raw pointers) are **left null, made again when read**". Together with the counters in
`bindless.rs:1865` ("Placed textures left null: the largest at each address") and the summary at
`bindless.rs:1901`, the architecture is: a view is written as a **null descriptor on purpose**, and a later
pass (`descriptor.rs` 560–760 region, driven from `bindless::refresh` / `refresh_slot` / `refresh_slot_counted`)
**re-materialises it when the view is read**. `describe_slot` reporting `null` therefore does not by itself mean
a write never happened; it means the slot is in the left-null state at the instant of inspection.

### B. Consequence for the §15.29 observation
The failure is now narrower: at the composite draw of frame 900 the 4K SRV (`a78d088fa55aa495`, index
`s0+8`) and the tint CBV (`s0+16`) are both still left-null, while two other references to the same 4K view are
made/stale in the same frame. The decisive unknown is whether the "make again when read" step ran **before**
this draw and failed, or never ran for this slot at all — the tracer observes slot content, not the
materialisation attempt.

### C. Classification
**E — evidence remains insufficient.** No new lifecycle event was observed this session: no last-writer record,
no heap generation, no materialisation attempt for `a78d088fa55aa495`. Categories A (never written) and C
(written then invalidated) are both still live; B (different view) is unlikely because the title's view words
are present and identical across the successful references, and D (wrong slot lookup) is not excluded.

### D. Next experiment (one run, no production change)
Instrument the single central site that turns a left-null slot into a descriptor (the `descriptor.rs:560`
entry point) with a target filter on the 4K view: log every attempt, its result, and the slot's previous
content, for frame 900 only. If no attempt is logged before the composite draw, the answer is "never
re-materialised" (A/C); if an attempt is logged and fails, the log names the failing condition.


## 15.31 — Lazy materialisation of the frame-900 4K SRV

Baseline: release 97428992 B Dec 4 22:44 untouched; diag 101227520 B Dec 5 08:30; 10 GiB free; no git.
**No build and no run this session.** The result below is source-derived and is labelled as such.

### A. The actual lazy path (Confirmed from source)
`crates/victory-gpu/src/descriptor.rs:560` `pub(crate) fn make_read(slots: &[u32])` is the left-null →
descriptor transition. Its doc comment names both ends of the chain: it makes the views "that were left null
(textures the title placed itself, textures given up) in every shader-visible view heap, **now that shaders read
them (`crate::shadow::take_reads`)**". The body confirms three things:
1. **The trigger is the read shadow, not the draw.** `slots` comes from `shadow::take_reads`; `make_read` never
   inspects a draw or a pipeline. A slot the shadow did not report is never considered.
2. **It is asynchronous by default.** With `heap_worker::on()`, per heap it calls
   `host.stamp_read(i)`, classifies with `host.unmade_read_kind(i)` → `None` | `Background` | `Sync`;
   `Background` slots are pushed to `unmade` and the heap is `heap_worker::kick`-ed; `Sync` UAVs are mirrored
   inline (`host.mirror(i, handle, true)`). Nothing synchronously guarantees the descriptor exists before the
   next draw that reads it.
3. **`None` is a legitimate outcome** — `UnmadeRead::None => {}` — so a read can pass through the transition
   with no materialisation at all.
The counter side matches: `bindless.rs:1865` ("Placed textures left null: the largest at each address") and
`:1901` report the same left-null population `make_read` is meant to drain.

### B. Answer to the question
When the composite draw of frame 900 reads `s0+8`, the descriptor is not created by the draw. The draw records
a read; `shadow::take_reads` later yields slot indices; `make_read` stamps them and, for `Background` slots,
asks the heap worker to prioritise and make them. Therefore the composite can sample a null slot whenever the
read shadow has not yet surfaced that slot or the worker has not yet run for it — an ordering gap inherent to
the design, not necessarily a translation defect. This is the mechanism behind §15.29's mixture of
null/made/stale in one frame.

### C. Classification
**A — no materialisation attempt at read time**, with a precise reason: the transition is driven by
`shadow::take_reads` and executed by a background worker, so an inline attempt for the composite's `s0+8` does
not exist by construction. Runtime confirmation (which slots `take_reads` returned in frame 900, and whether
`unmade_read_kind(slot)` was `None`) was **not** obtained.

### D. Consequence and honest limits
Because the transition is asynchronous and read-shadow-driven, "slot null at sample" is expected behaviour in
the short term. Whether it is *only* an ordering artefact or a permanent state (the read never surfacing) is
undetermined; §15.29's all-zero capture after 900 frames hints at the latter but does not prove it. No
correction was made; forcing materialisation would violate the mission's rules.

### E. Next experiment (one run)
Log, for one frame only, `shadow::take_reads`' returned slot set and, per slot of the view heap that holds the
4K SRV, `unmade_read_kind` and the subsequent `stamp/mirror/kick` outcome. That distinguishes "read never
surfaced" (A) from "worker ran and failed" (B/C).


## 15.32 — Frame-900 read-shadow and descriptor-worker lifecycle

Baseline: no git; release 97428992 B Dec 4 22:44 untouched; diag 101227520 B Dec 5 08:30; **10 GiB free**;
`/tmp/td31.log`, `/tmp/cap31`, `/tmp/vreg31` and all earlier artifacts retained. **No build, no run, no source
change this session** — the findings below are source-derived (`crates/victory-gpu/src/shadow.rs`,
`descriptor.rs`), and the runtime classification is explicitly unfinished.

### A. How a read is actually recorded (Confirmed)
Reads are **not** recorded by the draw on the CPU. `shadow::take_reads()` (`shadow.rs:2176`) returns the slot
set by dereferencing the shader-written read bitmaps:
`let words = HEAP_VIEWS/32; let first = VIEW_READS/32;` then for both bitmap variants
`bitmap(b) -> from_raw_parts_mut((b.data as *mut u32).add(first), words)`, with the comment "the GPU is done
with them (one submission runs at a time)". On top of that it takes host marks
`crate::marks::take_for_reads()` ("mac (prep115, `VICTORY_READ_MARKS=host`): the reads the host marked …
also when no shader binds a bitmap"), and in `VICTORY_READ_MARKS=verify` mode it folds the shaders' verify
marks in (`VIEW_READS_VERIFY`). If neither a bitmap nor host marks exist, `take_reads` **returns an empty
vector** — the early return `if maps.is_empty() && host.is_empty() { return Vec::new(); }`.

### B. Consequence: the chain is necessarily at least one submission late (Confirmed structurally)
Because the marks live in GPU memory and are harvested only after the submission that wrote them has finished,
a slot that is left-null when a draw binds it **cannot** be materialised for that draw. The earliest possible
materialisation is the submission after the read. This makes §15.31's ordering gap a property of the design, and
it means the *first* frame in which any newly-bound left-null view is sampled is necessarily black.

### C. What that implies for the persistent black image
Two distinct regimes follow, and the evidence so far cannot separate them:
1. **Transient (F by construction)** — reads do surface, `make_read` queues `Background` work, the worker makes
   the descriptors, and later frames should composite correctly. §15.29 saw 2 of 3 frame-900 4K references
   non-null, which is consistent with this regime already working.
2. **Permanent (A/B)** — `take_reads` returns nothing for these draws (no bound read bitmap and no host
   marks), so `make_read` is never called with the slot at all and the slot stays null forever. The growing
   `left null … 14229` counter through frame 1024 is consistent with this regime.

### D. Classification
**H — evidence insufficient**, with the chain narrowed to a single observable: whether `take_reads()` returns
a non-empty set (and whether the target slot is in it) around frame 900. Categories A and B are the live
candidates and cannot be distinguished from source alone; C–G require that first answer.

### E. The one-line discriminator (single run, no behaviour change)
In `make_read` (`descriptor.rs:560`), log at most once per frame: `slots.len()`, whether the view heap
containing `s0+8` appears, `crate::marks::read_marks()` mode, and the target slot's `unmade_read_kind`. If
`slots` is empty or lacks the slot, the chain breaks before scheduling (A/B). If it is present and classified
`Background`, the break is in the worker (D/E). Nothing else in this chain is currently observable.

### F. Limits
No instrumentation was added, so no `take_reads` invocation, queue insertion, worker dequeue, descriptor
creation or draw-time lookup was observed in this session. The reported hash `a78d088fa55aa495` remains
unresolved to a physical heap index, and the 4K source remains zero-filled in every capture
(md5 `5f58f896c300f3002eeddf7acf9de5da`). No visible image, menu or gameplay was produced or claimed.


## 15.33 — GPU read-bitmap provenance for the frame-900 4K SRV

Baseline: no git; release 97428992 B Dec 4 22:44 untouched; diag 101227520 B Dec 5 08:30; 10 GiB free; all
earlier logs and captures retained. **No build, no run and no source change this session**, so no bitmap bit, no
`take_reads` output, no host mark and no worker event was observed. Classification: **G — evidence remains
insufficient**; A and B remain the live candidates and are not separable without the measurement below.

### A. What the source fixes about the target/bitmap relationship
`descriptor::make_read` applies **one** slot vector to **every** registered shader-visible view heap
(`for &(_, _, at) in heaps.iter() { … for &i in slots.iter().filter(|&&i| i < heap.desc.count) { … } }`).
The harvested `slots` are therefore treated as heap-local indices valid in any heap that is large enough;
the harvest itself (`shadow.rs:2176`) is the union of the two GPU bitmaps' `VIEW_READS` words plus
`crate::marks::take_for_reads()`. Two consequences: (a) an empty harvest makes `make_read` a no-op for all
heaps; (b) a non-empty harvest cannot, by itself, prove that a *specific* heap's bit was set — the filter is
`i < count`, not an ownership test. Any claim about the target bit must therefore inspect the raw word, as the
mission requires, not the output vector.

### B. Why the target bit could not be observed here
Inspecting `VIEW_READS/32 + slot/32` requires the GPU-mapped bitmap base (`bitmap(b).data`), which is owned by
the submission being harvested (`shadow::bitmap`, "one submission runs at a time"), and the only existing
diagnostics gate on it is `VICTORY_READ_MARKS` (host/verify) — a mode change, which this session must not make
without understanding its cost. No safe, non-invasive accessor exists today, and none was added.

### C. The exact measurement that settles A vs B (one run, diagnostics-only)
In `make_read`, before the heap loop: log `slots.len()`, `crate::marks::read_marks()` mode, and (once) whether
a bitmap is bound at all; then, per heap, the target slot's `stamp_read`/`unmade_read_kind` result. Read the
raw target word through the existing bitmap slice already materialised there (`b.data + first*4 + slot/32`)
and record it before the harvest clears it. An empty `slots` with a **set** raw bit is B (harvest/mapping); a
**zero** raw bit is A (shader-side recording/indexing).

### D. Unchanged facts
The composite's slot still reports null at the draw (§15.29), the 4K source remains zero-filled
(md5 `5f58f896c300f3002eeddf7acf9de5da`), no visible image, menu or gameplay exists, and no correction was made.


## 15.34 — Raw read-bitmap state for the frame-900 4K SRV

Baseline: no git; release 97428992 B Dec 4 22:44 untouched; diag 101227520 B Dec 5 08:30; 10 GiB free; all
earlier logs/captures/research retained. **No build, no run, no source change.**

### A. The precondition this mission set could not be met
The mission requires resolving the target's **physical slot index** and the **bitmap allocation and generation**
before any raw word may be interpreted, and forbids reading GPU-owned memory outside the established
completion/fence guarantees. Neither is currently resolvable:
1. **No proven slot mapping.** `a78d088fa55aa495` is the string the draw tracer prints for the bound descriptor
   (`describe_slot`), and nothing in the studied code establishes it as a heap slot index. `s0+8` is a shader
   register offset, not a physical slot; `mem 0xf270c0000` is a resource address, not a descriptor identity.
2. **No safe bitmap accessor.** `shadow::take_reads` reaches the bits through `shadow::bitmap(b)` and
   `from_raw_parts_mut(b.data + VIEW_READS/32*4, words)`, i.e. inside the harvest that consumes them and under
   the "one submission runs at a time" assumption. There is no read-only, pre-extraction hook, and adding one
   would mean either a new unsafe read of submission-owned memory or enabling `VICTORY_READ_MARKS` — the latter
   a semantic mode change this session must not make.
### B. Classification
**D — bitmap unavailable and identity/index unresolved.** A, B, C, E and F are all still possible; none is
supported. In particular, this session does **not** conclude that the shader failed to mark the read, because
the correct bitmap, generation and physical slot could not be verified.

### C. What is nonetheless established (§15.32–15.33, unchanged)
Materialisation is driven by a post-submission harvest of GPU-written marks, so it is at least one submission
late by construction; `make_read` applies a single slot vector to every heap with only `i < count` filtering,
so the harvest output cannot prove any particular heap's bit; an empty harvest makes the whole pass a no-op.

### D. The exact experiment that would satisfy §15.34
Add a read-only accessor next to `shadow::bitmap` that, for the harvesting submission only, reports the
bitmap base, its validated word length, the target's unresolved slot hypothesis set and the four candidate words
(`bits[slot/32]`, mask `1<<(slot%32)`) — plus the same for `VIEW_READS_VERIFY` and `crate::marks` — and
compute the target slot from the heap's own `handle(i)` table rather than from the draw's hash. Until the heap
that owns `s0+8` is identified by walking `SHADER_HEAPS` and matching `handle(i)`, any raw bit read would be
attributed to a guess.

### E. Unchanged
4K source still zero-filled (md5 `5f58f896c300f3002eeddf7acf9de5da`); no visible image, menu or gameplay; no
correction made.

## 15.35 — Descriptor heap ownership and the physical slot of the composite SRV

Baseline: no git; release 97428992 B Dec 4 22:44 untouched; diag 101457408 B Dec 5 09:11; 10 GiB free; every
earlier log, capture, registry dump, script and research section retained. Two diagnostics-only source additions,
one diag build, one run. No release-path change, no descriptor-semantics change, no forced materialisation, no
scheduling change, no `VICTORY_READ_MARKS` mode change, no bitmap bit read.

Mission: prove which heap owns the descriptor the black-screen composite draw reads at `s0+8`, and which physical
slot that descriptor is, before any bitmap bit is looked at.

### A. Verdict
The `s0+8` descriptor is **entry 1 of the root table bound at root parameter 0** of the composite draw (pixel
shader `a78d088fa55aa495`, vertex shader `0602c2384acbb3b2`, pipeline `0x10300380` in this run, target
`3840x2160 f28`). That table resolves into **one** registered heap — the view heap at `0x4a289d0`, `kind 0`,
`start 0x10eb0000`, `count 1245184`, stride 32 — at **physical slot 372470** at frame 2 (GPU handle
`0x11a0dec0`) and **507176** at frame 900 (GPU handle `0x11e2a500`).

Each index is computed twice, once from the draw's own bound heap (`self.heaps[0]`) and once from the global
`SHADER_HEAPS` registry (`Heap::owner_of`), and the two agree for **113 of 113** traced descriptor references of
the run. The host slot at that index holds no resource in every frame-2 sample (21 of 21, `slot null`) and holds
the 3840×2160 f28 image in every frame-900 sample (2 of 2, `slot made`).

Classification **A**: the owning heap and the physical slot are proven, and a bitmap read for slot 507176 is now
well posed. Nothing here says the host descriptor's *content* is right; only that the slot is the one the shader
reads and that the title's record at it describes the 4K image.

### B. Corrections to earlier sections
1. `a78d088fa55aa495` is the **pixel shader hash**, not a descriptor label: `INFO victory_gpu::pipeline: shader
   translated stage="pixel" hash=a78d088fa55aa495 user_data=1 samplers=1`, `INFO victory_gpu::pipeline::host:
   host pipeline shaders=[pixel a78d088fa55aa495, vertex 0602c2384acbb3b2]`, `INFO victory_gpu::pipeline: first
   bind pipeline=0x10300380 frame=2 stage="pixel" size=1588 hash=a78d088fa55aa495` (td35.log lines 193, 270,
   10485). Sections that call it a descriptor hash or a label are corrected here.
2. §15.34's `slot null` is the **frame-2** state only. At frame 900 the same logical entry is `slot made`
   (slots 507176 and 511272). `slot` is a property of one host slot at one moment, not of the pipeline.
3. §15.29's frame-900 sample of this draw showed `slot stale` (td31); this run shows `slot made` (td35). The two
   runs traced different instances in different windows of a title that re-bases the table continuously, so
   neither sample can be generalised. Only the mapping rule is stable across runs; every address is per run
   (the pipeline pointer moved `0x4bf3ec0` (td31) → `0x10300380` (td35), the source resource `0xf270c0000`
   (td31) / `0xf272c0000` (td35, frame 2) / `0x74cbeb0000` (td35, frame 900)); no index is portable across
   runs, only the rule is.

### C. Descriptor architecture, in nine propositions (each anchored in source)
1. **What a descriptor handle is.** A `D3D12_GPU_DESCRIPTOR_HANDLE` is the heap's GPU start plus a byte offset;
   here it is a plain address (`0x11a0dec0`), so the heap a handle belongs to is found by range, not by a tag.
2. **Which heaps are known.** `descriptor.rs` keeps `SHADER_HEAPS: RwLock<Vec<(u64, u64, usize)>>` — start,
   end and heap pointer — filled only for heaps whose `flags` include `SHADER_VISIBLE` and whose kind is
   `VIEWS_KIND` (0) or `SAMPLERS` (1) (`descriptor.rs:1508`, `:1544-1547`). Non-visible heaps cannot own a
   shader-visible descriptor.
3. **Stride.** `fn increment(kind) -> Option<u32>` is `[32, 16, 128, 128][kind]` (`descriptor.rs:806`): a view
   descriptor is 32 bytes, a sampler descriptor 16.
4. **Index arithmetic.** `Heap::index(handle)` is `(handle - start) / step` with `index < desc.count`;
   `Heap::handle(i)` is `start + i*step` (`descriptor.rs:131-143`). For a view heap these are exact inverses; a
   handle that is not 32-byte aligned, or past `count`, has no index.
5. **Host heap.** `Heap::host()` builds `HostHeap::new(samplers, desc.count)` on first use, with the same
   descriptor count and order as the title heap, and `pending` replays queued slot indices. So **a title heap
   index and the host heap index it is mirrored into are the same number**.
6. **Binding.** `set_heaps` (`draw.rs:508`) puts the view heap in `heaps[0]` and the sampler heap in
   `heaps[1]`; `heap_of` (`draw.rs:698`) returns the first bound heap whose `index(handle)` is `Some`.
7. **Table resolution, production path.** `tables` (`draw.rs:1849`) computes `end = table +
   table_offset_dwords*4`, finds the heap with `heap_of(table)`, then `heap.index(end)`; if that index is past
   `host.count()` the range is made afresh in a dynamic block (`host.dynamic(n)`, `make_at` / `make_null`),
   else the existing host slot is used. A root table is therefore a **byte offset into one bound heap**, not a
   separate array.
8. **Table resolution, tracer.** `reads` (`draw.rs:2230-2268`) does the same arithmetic: `handle = table +
   table_offset_dwords*4`, then `i = (handle - heaps[0].start)/32`, then `describe_slot(i)`.
9. **What the printed state means.** `describe_slot` (`descriptor/host.rs:1643`) is `find(index)?` — `keys[index]`,
   `None` only past `keys.len()` — and returns `Some("null")` when the record key is 0 or the slot keeps no
   resource, else the made view's text. So `slot null` means **the host slot holds no image**, `slot made` means
   the made text equals the current view's text, `slot stale` means it differs, `slot unknown` means the index
   is past the heap's records. All four are host-slot states; none is a statement about the shader's mark.

### D. `s0+8` → table entry → descriptor index
The shader blob's own root-layout record decodes `table_offset_dwords = 8` for the pixel shader's read
(`victory-shader/src/native.rs:643-658`, the `FSSM` record's usage table; fields at `:384-422`). The tracer's
`s0+8` therefore means **root parameter 0**, byte offset 32 = **dword 8 = descriptor 1** of that table.

At frame 2 the same draw's three table references are consecutive, which fixes the table base and the rule:

    ref        off   handle        - 0x10eb0000   /32   slot    state
    s0+0  VS    0    0x11a0dea0    11919008       0     372469  null   (placed buffer, 128x1 f0)
    s0+8  PS    8    0x11a0dec0    11919040      32     372470  null   (3840x2160 f28, mem 0xf272c0000)
    s0+16 VS   16    0x11a0dee0    11919072      64     372471  null   (CBV, 480 B)

`index = table_base + table_offset_dwords/8` with `table_base = 372469`, and every address is an exact multiple
of 32 (the view stride). At frame 900 the same three references are 507175 / **507176** / 507177, and the next
group's are 511271 / **511272** / 511273 — the same layout, one 4096-descriptor block later (0x20000 bytes).

### E. Candidate heaps, and why only one owns the address
A draw binds at most two descriptor heaps (`heaps[0]` views, `heaps[1]` samplers). For this draw the only
sampler the pixel shader reads is an `ImmediateSampler` at root parameter 2 (`a78d088fa55aa495 Sampler s2+0`),
i.e. a root-signature sampler, not a heap descriptor; neither stage references a sampler table. The remaining
candidate is the bound view heap.
Three independent checks exclude every other heap:
1. **Range.** The address lies inside one registered range: `0x10eb0000`+`1245184*32` = `0x134b0000`, and both
   `0x11a0dec0` and `0x11e2a500` are inside it. No second registered heap contains them (`owner_of` returned the
   same heap 113 of 113 times, never none, never two).
2. **Alignment and stride.** Each offset is an exact multiple of 32 and of no larger power of two than the
   stride implies, consistent with the view heap's 32-byte step; a sampler heap would only contain it if its
   range overlapped, i.e. if `owner_of` had returned it.
3. **The draw's own resolution.** `reads` computes the index from `self.heaps[0]` — the heap the title bound
   for this draw — before the registry is consulted, and the two agree.

### F. Owning heap and physical slot, measured
Trace format after this session's change (one reference of the frame-2 composite; td35.log:10487):

    a78d088fa55aa495 Srv s0+8: 3840x2160 f28 flags 0x1 mem 0xf272c0000 words [28, 4, 5768, 0, 0, 1, 0, 0, 0, 0]
    slot null at 0x11a0dec0 heap 0x4a289d0 kind 0 0x10eb0000+1245184 index 372470
    registry 0x4a289d0 0x10eb0000+1245184 index 372470

and at frame 900 (td35.log:16834, 16845):

    a78d088fa55aa495 Srv s0+8: 3840x2160 f28 flags 0x1 mem 0x74cbeb0000 ...
    slot made at 0x11e2a500 heap 0x4a289d0 kind 0 0x10eb0000+1245184 index 507176
    registry 0x4a289d0 0x10eb0000+1245184 index 507176

Counts over the whole run (both windows parsed by /tmp/an35.py, /tmp/an35b.py):

    window              refs  slots    states
    first 64 draws       84   21 composite s0+8 instances, 372470 + 4096k (k=0..20)   all null
    frame 900 (24)       29   2 composite s0+8 instances, 507176 and 511272            both made

The frame-900 window's remaining references are 23 `made` and 6 `stale`; the six stale ones are three BC1
(`f61`) texture reads per group in shader `3bfe730f7e24ee1a` (1920x1080 f61 ×2, 3840x2160 f61 ×1), a different
resource class from the composite's.

### G. What each step guarantees, and what it does not
Proven by this session's measurements:
* the byte arithmetic `handle = table + offset_dwords*4` (three references 32 bytes apart, consecutive indices);
* the owning heap's identity, start, count, kind and stride (bound-heap lookup and registry agree 113/113);
* the index formula `(handle - start)/32`, exact for every reference (remainder 0 for all 113);
* that the frame-2 slot 372470 and the frame-900 slot 507176 are the slots the pixel shader reads, not
  estimates from a hash or a register number.
Measured but weaker:
* `slot made` compares made text against current text, so an equivalent view made from another record would
  also read `made` (it would be equivalent, so this is tolerable, but it is textual, not an identity check);
* only two windows were sampled. Other frames may show other slots and other states; the rule, not the index,
  is what generalises.
Not established, deliberately:
* the view's stable key — `(index, generation)` of the record at the handle — was not printed. It is available
  from the same three words (`descriptor::view`) and would tie the slot to a `VIEWS` entry across frames;
* whether `heaps[1]` was zero for this draw (not printed);
* nothing about the bitmap: no bit was read.

### H. Bitmap layout, now established from source (still unread)
§15.34 left the bitmap's word offset and validity open. Both are settled by the constants:
* `HEAP_VIEWS = 1 << 21` (`victory-shader/src/emit/shader.rs:86`) is a **count of bits**, one per resource-heap
  index. This heap has 1245184 slots, fewer than 2097152, so **every slot of it has a bit and the bit index is
  the slot index**.
* `VIEW_READS = VIEW_WRITE_BITS = 1 << 22` (`:103`, `:107`) is a **bit** offset, not a word offset:
  `ATOMIC_LOCKS_AT = (VIEW_READS + HEAP_VIEWS)/8` (`:146`) and `VIEW_WRITES_BYTES = (VIEW_READS_VERIFY +
  HEAP_VIEWS)/8` (`:161`) convert bits to bytes, and `VIEW_READS_VERIFY = (ATOMIC_LOCKS_GAVE_UP_AT + 4)*8`
  (`:157`) converts bytes to bits.
* `shadow::take_reads` (`:2176-2186`) builds `words = HEAP_VIEWS/32` `u32`s at `(b.data as *mut
  u32).add(VIEW_READS/32)`; so word `slot/32`, bit `slot % 32`, and §15.34's `VIEW_READS/32` word offset is
  correct as written — now anchored in the constant definitions rather than inferred.
* Clearing: `take_reads` clears only slots in `forgotten`; `reads_since` takes the words outright. A read placed
  at the top of `take_reads` therefore sees the marks of the submission just run, before any clearing.
* Mode in this run: `VICTORY_READ_MARKS` was unset, and `marks.rs:63-69` maps that to `ReadMarks::Gpu`, so
  shaders did write the bits themselves.
What is still missing for a bit read is only the placement: the composite's slot at the moment of *its*
submission, which is what the frame-900 trace now names.

### I. Runtime observations
* One session, 73 s (03:42:59.6 → 03:44:12.7 UTC), reaching frame 1024, exit status 5 from wine; no device
  removal, no panic, no error line. The last second carries one `still waiting for the host GPU seconds=1` and
  one `slow host submission ms=1388` (03:44:11), 1.3 s before the log ends.
* 23 capture files. 21 are byte-identical to the known all-zero image (`5f58f896c300f3002eeddf7acf9de5da`),
  including the presented frame and every 4K target; the capture code itself names those `-black`. The other
  two are the same 33×33 `f10` compute target saved twice, and its own statistics line is
  `target values format=10 low=0.0 high=1.0 p50=0.25 p99=1.0 nonzero=1.0 not_finite=0` — a non-zero GPU result,
  so the device is producing values somewhere while the 4K chain stays black.
* The composite's own descriptor state differs between the two windows (null at frame 2, made at frame 900),
  which is consistent with materialisation being driven by a mark harvested after the submission that first
  read the slot. It is not evidence either way about the mark itself.

### J. Source changes (diagnostics only)
`crates/victory-gpu/src/descriptor.rs`, under `#[cfg(all(windows, feature = "diagnostics"))]`:
* `Heap::extent(&self) -> (u32, u32)` next to `made_host`, returning `(self.desc.count, self.desc.kind)`;
* `Heap::owner_of(handle) -> Option<(usize, u64, u32, u32)>` before `make_read`, which walks `SHADER_HEAPS`,
  takes `heap_at`, and returns `(heap pointer, start, count, index)`. Reads only; the same registry and the same
  arithmetic the heap sync uses.
`crates/victory-gpu/src/draw.rs`, inside the `#[cfg(feature = "diagnostics")]` `reads`: the `RootType::Table`
arm now binds the draw's `heaps[0]` heap, computes `i = handle.checked_sub(h.start)? / 32`, and appends
` at {handle:#x} heap {heaps[0]:#x} kind {kind} {start:#x}+{count} index {h.index(handle)} registry {owner_of}`.
No other line changed; the state strings, the harness path and every release behaviour are untouched.

### K. Build and disk
`cargo build --profile diag -p victory --features diagnostics --target x86_64-pc-windows-gnullvm` →
`Finished diag profile in 38.37s`. Diag `victory.exe` 101457408 B, Dec 5 09:11 (was 101227520 B, Dec 5 08:30).
Release `victory.exe` 97428992 B, Dec 4 22:44 — unchanged. Two pre-existing warnings only (`unused variable:
listed` at `draw.rs:1987`, `static STUB_DEVICE_QUERY is never used` at `device.rs:282`). Disk: 10 GiB free.

### L. Logs and captures
* `/tmp/td35.log` — 4714486 B, 19456 lines; `draw trace: frame 900 selected (first 24 draws)` at line 16827.
* `/tmp/cap35/` — 23 PNGs (frame 1..1024 series, the frame-900 target set, and its `s3599` repeat).
* `/tmp/vreg35/` — 83 files, the registry/descriptor dumps of this run.
* `/tmp/run-td35.sh` (this run's script), `/tmp/an35.py`, `/tmp/an35b.py` (the two parsers), and this section
  as `/tmp/sec1535.md`.

### M. Preservation audit
Untouched: `~/Documents/Data`, `/tmp/gta-root` and its symlinks, Napoleon, `victory-device.rs.orig`,
`pipeline.rs.bak2`, `Scripts/toolcheck.sh`, the release binary; no git command was run; no earlier log, capture,
registry dump, backup or research section was deleted or rewritten. §15.34 and every section before it stand as
written, with the three corrections above stated here rather than edited into them.

### N. This section
/tmp/sec1535.md, appended to RESEARCH.md as §15.35, lines 4293-4507 (215 lines after §15.34's 4292).

### O. Recommended next step
Read **one** bit: slot 507176 of the read-mark bitmap, at the top of `shadow::take_reads`, for the submission
that carried the frame-900 composite group — through the same `bitmap(b)` + `from_raw_parts` slice the harvest
already builds, logging the word, the mask and the two neighbour words, plus whether `crate::marks` is `Gpu`.
Set → materialisation is one submission late and the frame-900 `made` is explained; clear → the shader's mark
never reached the bitmap for this slot. Add `(index, generation)` of the record at the handle in the same line,
so the bitmap bit and the view identity are tied together once and for all.

## 15.36 — Composite descriptor GPU read-bit observation

Baseline: no git; release 97428992 B Dec 4 22:44 untouched; diag 101426688 B Dec 5 10:06 (built for this
section); 9.1 GiB free; every earlier log, capture, registry dump, script and research section retained. Four
diagnostics-only source additions, one diag build, one run. No release-path change, no descriptor-semantics
change, no forced materialisation, no forced bitmap bit, no `VICTORY_READ_MARKS` mode change, no scheduling
change, no new lock held across a GPU submission, no write to the bitmap.

Mission: at the harvest of the submission that carried the composite draw, did the GPU-written `VIEW_READS`
bitmap hold the read bit of that draw's exact physical descriptor slot?

### 1. Executive summary
**The bit was clear — and for this descriptor it is clear by construction.**

At the harvest of the submission that carried the frame-900 composite draw, the `VIEW_READS` bit of the exact
physical slot the draw reads was read before anything cleared the bitmap: slot **507176** (list 12, handle
`0x11e1a500`, record index 902, generation 1) and slot **511272** (list 10, handle `0x11e3a500`, same
record). In both, and in both bitmaps, the word was `0x00000000`, the mask `0x00000100`, `set false`, both
neighbours zero, `seen false`, `forgotten false`; `take_reads` returned **no slot at all** (`reads 0`) and
`make_read` was never called for those submissions.

That is not evidence of a GPU failure. The composite's `s0+8` descriptor is **entry 1 of a root descriptor
table** (root type `Table`). The emitter marks a read only when the shader takes the view **from the resource
heap itself** (`RootType::ResourceHeap`): `Lower::handle_access` notes an index for the read mark only
`if self.is_heap_direct(src)` (`lower.rs:6109-6112`), `is_heap_direct` requires root type `ResourceHeap`
(`lower.rs:6351-6362`), and its own comment says "A view read through a table needs none: the host makes the
slot for the draw" (`lower.rs:6091-6095`). The module notes say the same (`emit/mod.rs:227-233`). A table
slot therefore has **no writer** for this bit.

So the answer to the mission's question is: no bit was set, the observation was valid and complete, and it
carries no information about the composite draw — the read-mark mechanism does not cover table descriptors.
Classification **C** with that qualification (§9). No root-cause claim is made here.

### 2. Current source and submission architecture
**Where the harvest runs.** `Host::finish_reads` (`host.rs:2746`) is called only from `finish_land`
(`host.rs:2808`) and from `hand_landing`/`relay_look` (`host/unwaited.rs:1268`, `:1579`), after the
submission's fence has completed and while the submission lock is held, so the marks it reads are that
submission's alone. It publishes the lists the submission ran and then calls `take_reads`; `make_read` runs
only if the harvest returned slots.

**Whether submissions overlap.** In this run, no: no flight or relay line appears in the log, so the harvest came
from `finish_land` with the submission lock still held (`Holding::enter()`, `host.rs:1981`, released only after
`self.finish(...)`, `host.rs:2512`) — one submission's harvest at a time. Frames overlap in the weaker sense:
one frame's draws are recorded in several lists and submitted separately (§4), which is why the probe keyed on
the list and not on the frame.

**What identifies a submission.** Nothing exposes a submission number to the read-mark path, and a frame is not
a submission: the frame-900 window's composite references were recorded in **two** different lists (12 and 10),
harvested 3.5 s apart (§4). The probe therefore keyed each traced descriptor on its **list id** (`HostList::id`,
`host.rs:3893`; ids from a process-wide counter, `host.rs:1735`, never reused) and matched it against the lists
the submission actually ran, which `finish_reads` passes in (`runs`, `host.rs:2748-2751`). List identity plus
the fence-completed harvest point is exact; no timestamp is used for association.

**What `take_reads` reads and when.** `shadow.rs`: `words = HEAP_VIEWS/32` (65536), `first =
VIEW_READS/32` (word 131072), `maps` built from `[false, true]` over `bitmap(memory)`; then
`marks::take_for_reads()`; then the verify read if `read_marks() == Verify`; then the `READS` lock, the
`forgotten` clear (`maps[w] &= !bit`, `seen[w] &= !bit`), the fold into `new` through `seen`, then the host
slots. The new probe sits **after `maps` is built and before the `maps.is_empty()` early return**
(`shadow.rs:2360`), i.e. before any clear; the result probe runs after the fold (`shadow.rs:2411`).

**Who can clear a bit between the GPU and the probe.** Two paths clear bits: the `forgotten` drain inside
`take_reads` (after the probe) and `shadow::reads_since` (`shadow.rs:2420`), which is called only from
eviction (`resource.rs:1967`, `:2274`), i.e. at the **start of the next submission** (`host.rs:2037`), never
between a submission's fence and its harvest. A watched slot that had been forgotten would print
`forgotten true`; none did (§6).

**How a table slot is made instead.** The draw's table entries are made by `Draw::tables` (`draw.rs:1849`),
called at `draw.rs:975` while the list is prepared, **before** the draw is recorded and before `trace`
describes the slot (`draw.rs:2317`). So `state made` in the trace is the host shadow's state after the table
make, and `state null` means the table make left it null.

### 3. Live composite descriptor identity
Frame 900 gave the same descriptor in two submissions, each resolved live (nothing hard-coded):

| list | harvested (UTC) | handle | heap | slot | record (index, generation) | state | word | mask |
| 12 | 04:38:22.863 | `0x11e1a500` | `0x4a17b20` `0x10ea0000+1245184` | 507176 | (902, 1) | made | 15849 | `0x00000100` |
| 10 | 04:38:26.363 | `0x11e3a500` | `0x4a17b20` `0x10ea0000+1245184` | 511272 | (902, 1) | made | 15977 | `0x00000100` |

Cross-check from the draw trace of the same draw (04:38:22.844, 18 ms before the first probe):
`a78d088fa55aa495 Srv s0+8: 3840x2160 f28 flags 0x1 mem 0x74d2fa0000 words [28, 4, 5768, 0, 0, 1, 0, 0, 0,
0] slot made at 0x11e1a500 heap 0x4a17b20 kind 0 0x10ea0000+1245184 index 507176 registry 0x4a17b20
0x10ea0000+1245184 index 507176`.

Three independent computations agree on 507176: the draw's bound heap (`self.heaps[0]`), the global
`SHADER_HEAPS` registry, and `(handle - start)/32 = (0x11e1a500 - 0x10ea0000)/32`. The record key
`4294977542 = 0x1_0000_0386` is generation 1, index 902; the ten view words are the title's own and describe the
3840x2160 `f28` (`R8G8B8A8_UNORM`) image at `0x74d2fa0000`.

The same record moved to a new slot each frame: at frame 2 the handle `0x119fdec0` resolved to slot
**372470**, key `4294967396` (index 4, generation 1), `state null`; at frame 3 the same key appeared at slot
**376566**, `state made`. This confirms §15.35's warning inside one run: `slot` and `state` are per slot and
per moment, the destination slot changes between frames, and the frame-2 `null` is not repaired by a later
frame's `made` (different physical slot).

### 4. Submission association
Each traced descriptor carried its recording list's id; `finish_reads` published the submission's list ids
immediately before `take_reads`; the probe drained only watches whose id was in that set. Evidence from the two
frame-900 harvests:

* list 12 probed with `lists [631, 633, 7, 12, 6]`, mark at `04:38:22.862740`, harvest at `04:38:22.863440`;
* list 10 probed with `lists [631, 628, 11, 10, 9]`, mark at `04:38:26.362367`, harvest at `04:38:26.363891`.

Different list sets and 3.5 s apart: two submissions, each probed against its own list set. `now` was 900 for
the first and 901 for the second because `crate::queue::presented()` had advanced between the two recordings —
which is why the frame is recorded for context and never used for association. Watches for lists that are never
submitted stay pending, so the queue is capped at 512 and nothing is guessed.

### 5. Bitmap allocation and lifetime
`Bitmap { _buffer, data, gpu }` and `BITMAPS: [OnceLock<Option<Bitmap>>; 2]` (`shadow.rs`): each bitmap is
built once per process from `host().shared_buffer(VIEW_WRITES_BYTES)`, zeroed, given its GPU virtual address,
and never freed — the `ID3D12Resource` is held by the static, so the allocation outlives every submission and
the probe cannot read a released allocation. It reads through the same slices `take_reads` built, so it cannot
see a different buffer either.

Observed: all 113 probes report `bitmaps 2` and the same two allocations — other `data 0x7366b88000 gpu
0x15018c0000`, memory `data 0x7366ccc000 gpu 0x1501a08000` — across 23 `(list, frame)` groups, so neither was
reallocated and both variants exist.

### 6. Raw VIEW_READS observation
113 probes, 111 distinct slots, 23 `(list, frame)` groups; every one: `set false`, `before Some(0)`,
`after Some(0)`, `seen false`, `forgotten false`, and the word itself `0x00000000` (113 of 113). Slots were
spread across the region (`word[11639]`, `word[15849]`, `word[15977]`, …), so this is not one corner of the
bitmap. No watched slot appeared in the vector the harvest returned (`in_reads false`, 113 of 113; §8). The
word index in the line is relative to the slice, whose first absolute word is 131072; slot 507176's
absolute word is therefore 146921, inside the 65,536-word read region and clear of the write-mark region before
it.

The traced descriptors themselves cover `state` made 26, null 81, stale 6 (stage: pixel 57, vertex 56; the
frame-900 window: 23 made + 6 stale; the 21 early-window groups: 81 null + 3 made). A null host slot and a clear
mark are independent facts: the mark is a GPU bit, the state is the host shadow's description of a slot.

### 7. Verification bitmap observation
`VICTORY_READ_MARKS` was unset, so `read_marks()` is `Gpu` and the verification copy is not active: every
line says `mode Gpu` and `verify None`, and the probe did not read the `VIEW_READS_VERIFY` region. There is
no second, independent bit in this run, so no cross-check and no conflict can arise (§9, not F).

### 8. Harvest and materialisation result
113 harvest lines, all `in_reads false`, `reads 0`, `bit still set [false, false]`. `new` is the whole
bitmap filtered by `seen`, so `reads 0` means no slot anywhere in these submissions was newly marked; and
since `finish_reads` calls `make_read` only for a non-empty harvest, **no materialisation attempt was made
from the read-mark path for any of these submissions**. For the frame-900 composite the host slot was already
`made` at trace time, by the table path, not by `make_read`. `forgotten false` for all 113 also shows no slot
of these draws had been nulled by the "made later" rule.

For the frame-2 null case the same line reads `… slot 372470 key Some(4294967396) state null … word[11639]
0x00000000 mask 0x00400000 set false …` and its harvest `… slot 372470 … in_reads false reads 0 …`: the null
slot was not made through the marks then either.

### 9. Classification
**C**, with one qualification that changes what C means here.

The bitmap was valid and complete, the descriptor identity and generation were proven, the probe was inside the
harvest of the exact submission, and the bit was clear (113 of 113, including both frame-900 composite
references). Following C's instruction to investigate the GPU-side read-marking path gives a **structural**
answer rather than a fault: the path deliberately excludes table reads. `lower.rs:6091-6095` states it,
`lower.rs:6109-6112` implements it, `lower.rs:6351-6362` decides it (`ResourceHeap` only), and
`draw.rs:2229-2230` shows that every reference this instrumentation can list is a `RootType::Table` entry —
the only arm `reads()` has.

So: **C, "clear by construction"**. Not B (there was nothing to harvest), not D (identity and submission are
resolved), not E (the observation was safe and was made), not F (nothing to conflict with; the verify copy was
off). It is also **not** evidence that the GPU did not run the draw or did not sample the texture, and it is
**not** a root cause for the black frame.

### 10. Source changes
Four diagnostics-only additions; no release-path change, no descriptor semantics, no forced mark or
materialisation, no scheduling change, no lock held across a GPU submission.

1. `shadow.rs:2168-2329`: `Watched`, `WATCH`, `LAST_WATCHED`, `WATCH_LISTS`, `watch()`,
   `watch_lists()`, `watch_probe()`, `watch_harvested()` — read-only over the harvest's own slices; nothing
   writes the bitmap.
2. `shadow.rs:2360` `watch_probe(&maps)` (after the slices are built, before the clear) and
   `shadow.rs:2411` `watch_harvested(&maps, &new)` (after the fold).
3. `draw.rs`: `reads(&self, compute, watch)` (`:2221`) records the descriptor at the `Table` arm
   (`:2255-2287`) with list id, frame, pipeline, stage, shader, `sN+M`, handle, heap, `start+count`, slot,
   `(index, generation)`, state and the view text; `trace(&self, list, …)` (`:1980`) passes the list at its
   three call sites (`:1748`, `:2317`, `:2424`); `op_text` passes `None` (`:1734`) and only runs under
   `dred_on()`.
4. `host.rs:2746` `finish_reads(&self, runs: &[&HostList])` publishes the list ids (`:2748-2751`),
   `HostList::id()` (`:3891-3895`), call site `:2808`; `host/unwaited.rs:1268`, `:1579` pass `&runs`.

### 11. Build and disk status
`cargo build --profile diag -p victory --features diagnostics --target x86_64-pc-windows-gnullvm` →
`Finished diag profile in 42.19s`. Diag `victory.exe` 101426688 B, Dec 5 10:06 (was 101457408 B, Dec 5
09:11). Release `victory.exe` 97428992 B, Dec 4 22:44 — unchanged. Warnings: the two pre-existing
`victory-gpu` ones (`unused variable: listed` at `draw.rs:1987`, `static STUB_DEVICE_QUERY is never used` at
`device.rs:282`) and one pre-existing `victory-loader` one (`unused variable: cap` at `crash.rs:2332`).
Disk: 9.1 GiB free (63% used).

### 12. Logs and captures
* `/tmp/td36.log` — 5305606 B, 21102 lines; `draw trace: frame 900 selected (first 24 draws)` at line 16577;
  first line 04:37:10.564, last 04:39:08.972 (118.4 s); exit 5; reached frame 1024; no device removal.
* `/tmp/cap36/` — 23 PNGs: 21 all-zero 4K (`5f58f896c300f3002eeddf7acf9de5da`, the frame-900 target set
  `…-3840x2160-f28-black` among them) and 2 identical 33×33 `f10` compute targets
  (`16169a663a27decbd84421bbcdf2ab2b`) — the same profile as td35.
* `/tmp/vreg36/` — this run's registry and descriptor dumps.
* `/tmp/run-td36.sh`, and this section as `/tmp/sec1536.md`.

### 13. Preservation audit
Untouched: `~/Documents/Data`, `/tmp/gta-root` and its symlinks, Napoleon, `victory-device.rs.orig`,
`pipeline.rs.bak2`, `Scripts/toolcheck.sh`, the release binary; no git command was run; no earlier log,
capture, registry dump, backup or research section was deleted or rewritten. One GTA session, no CrossOver.

### 14. This section
/tmp/sec1536.md, appended to RESEARCH.md as §15.36, lines 4509-4725.

### 15. Recommended next step
Do not probe this bitmap for this descriptor again: the bit has no writer for a table entry, so further samples
cannot distinguish anything. The open question is the **host table path**: why a table slot the draw reads can be
left `null` (81 of the 113 references probed here, and the frame-2 composite at slot 372470), given that the
make runs before the draw is recorded.

One read-only observation, in `Draw::tables` (`draw.rs:1849`), for the traced table entries only: entry
`sN+M`, the source handle the title's table word holds, the destination slot, and which branch the make took
(`made` from a view, `make_null`, or not made because the source is not a view), plus the record key. That
ties a null destination to the branch that left it null; the bitmap cannot, and neither can another run of this
probe.

## 15.37 — Host descriptor-table construction and the null/made transition

Baseline: no git; release `97428992` B Dec 4 22:44 untouched; diag `101810176` B Dec 5 11:16 (built for this
section); 9.2 GiB free; every earlier log (`/tmp/td36.log`), capture (`/tmp/cap36`), registry dump and research
section retained; `VICTORY_TABLE_MEMO` unset, so the table memo never skipped an entry. Three diagnostics-only
source additions, one diag build, one run (240 s watchdog). No release-path change, no descriptor-semantics
change, no forced materialisation or forced null, no descriptor write made for an experiment, no
submission-order or sync change, no artificial delay, no read-mark or bitmap change, no lock that alters
descriptor-table timing, no dereference of a stale record. Sections 15.24-15.36 are unchanged.

Mission: when the composite draw references its 4K texture through `s0+8`, how does the host resolve the source
descriptor and populate the destination descriptor-table slot, and why do earlier observations report `null`
while later observations report `made`?

### 1. Executive summary
**The host never reads the title's descriptor. It decodes the 3-dword view record the title left in the table
slot, resolves that record to a host `View`, and makes the host descriptor in the host heap at the same slot
index. `null` and `made` are the same construction seen before and after an earlier mirror of the same record.**

Two live chains, per-run addresses:

- frame 3, list 629, pipeline `0x10347900`: root parameter 0 (`Root::Table(0x11a7dea0)`) -> root constant
  `0xB7DEA0` (= table - title heap start) -> the shader computes `(0xB7DEA0 + 32) >> 5` = **slot 376566** ->
  the title slot at `0x11a7dec0` holds record `(index 100, generation 1)` = key `4294967396` -> the view
  `Shader(0x103dfce0, [28, 4, 5768, 0, 0, 1, 0, 0, 0, 0])` (a 3840x2160 `f28` target) -> the host slot 376566
  was `(made 0, kept false, ready 0)` before the entry and `(made key, kept true, ready key)` after it; branch
  `made now: prepare and make`. The draw's own table entry made it.
- frame 900, list 7, same pipeline: table `0x11e9a4e0`, entry `0x11e9a500`, slot **511272**, record `(10524, 1)`
  = key `4294977820`, `Shader(0x57d01800, [28, 4, 5768, 0, 0, 1, 0, 0, 0, 0])` (the same words; the title
  resource is one of the captured 3840x2160 `f28` targets) -> before *and* after
  `(made key, kept true, ready key)`; branch `ready: made already`. The slot had already been made from
  this record before the draw read it.

Both destination slots are in the host heap's persistent block (slot < 1245184 = the title heap's count), not in
a dynamic block. The identity of the source slot and the destination slot is by construction, not by
coincidence: `bind_heaps` binds the *host* view heap, the translated shader indexes it with the title-relative
byte offset the host passes as a root constant, and the host heap keeps the title heap's order (`host.rs:1-6`,
`draw.rs:1329-1359`, `draw.rs:640-676`, `lower.rs:6377-6387`). The log verifies the arithmetic on every entry:
`handle == title_start + 32 * slot`.

The `null` -> `made` difference is therefore not a different descriptor, and not a failure: it is the timing of
the first `mirror` of that record relative to the snapshot the trace takes. A trace taken before any mirror
prints `state null` (the draw then makes it); a trace taken after one prints `state made`. Classification **A**
with the residual named in section 9.

### 2. Source additions, run and artifacts
Three read-only additions, all behind `#[cfg(feature = "diagnostics")]`:

1. `crates/victory-gpu/src/tablewatch.rs` (new, 137 lines; `lib.rs:146`): `VICTORY_TABLE_TRACE_FRAMES` parser and
   banner, and one line per watched `s0+8` Srv table entry. It reads `descriptor::view`, `view_and_key`,
   `HostHeap::slot_state` and `describe_slot`; it makes, clears and writes nothing.
2. `draw.rs:976-979`: the stage loop tells `tablewatch` which stage's tables are being made.
3. `draw.rs:1835-1862`: in `table_entry`, before/after `host.mirror(index, handle, true)` for watched entries,
   the record, the view, the slot state and `describe_slot`. `descriptor/host.rs:1639-1651`: `slot_state`.

Run: `/tmp/run-td37.sh`, `VICTORY_DRAW_TRACE=900`, `VICTORY_CAPTURE=/tmp/cap37`,
`VICTORY_TABLE_TRACE_FRAMES=1,2,3,4,5,6,900,901`, `VICTORY_LOG=victory_gpu::draw=debug,victory_gpu=info`, the
same key script and package root as §15.36. The banner appears once, with
`frames=[1, 2, 3, 4, 5, 6, 900, 901]`. The run ended by its 240 s watchdog (exit 5).

| artifact | path | notes |
| --- | --- | --- |
| log | `/tmp/td37.log` | 4,698,933 B, 19,414 lines, 10 entries, 96 marks (23 of them `s0+8`) |
| captures | `/tmp/cap37/` | 22 PNGs; every one black (4K dumps 6121 B, the 33x33 LUT 471 B) |
| registry dump | `/tmp/vreg37/` | as §15.36 |
| analysis | `/tmp/an37.py` | re-derives the tables below from the log |
| diag binary | `target/x86_64-pc-windows-gnullvm/diag/victory.exe` | 101,810,176 B, Dec 5 11:16 |
| release binary | `target/x86_64-pc-windows-gnullvm/release/victory.exe` | 97,428,992 B, Dec 4 22:44, untouched |

### 3. The source: root parameter, table and index
**What the title sets.** The replay layer records `SetGraphicsRootDescriptorTable(param, handle)`
(`replay/record.rs:2599-2608`) as `Root::Table(handle)` in the draw's root state (`draw.rs:1819`).

**What the host passes to the shader.** For every user-data dword the translated shader reads, `prepare` fills a
root constant from `user_value` (`draw.rs:1063`); for a table root the value is `(handle - heap.start) as u32`
(`draw.rs:654-663`), i.e. the table's **byte offset inside the title heap**, not an address. It is set with
`SetGraphicsRoot32BitConstants` (`draw.rs:1081-1084`).

**What the shader computes.** For a descriptor at a fixed entry address, `Lower::entry_heap_index` takes that
root constant, adds the entry's byte offset and the dword offset, and shifts right by 5 (`lower.rs:6377-6387`;
the per-lane form does the same from the address, `lower.rs:6490-6527`). The result is the heap index. The heap
bound at position 0 is the **host** heap (`bind_heaps`, `draw.rs:1329-1359`, `SetDescriptorHeaps` at `:1355`).
So the shader reads host slot `(table - title_start)/32 + offset_dwords/8`.

Numbers for the frame-3 entry: table `0x11a7dea0` - `0x10f00000` = `0xB7DEA0` = 12,050,080; `0xB7DEA0 >> 5` =
376,565; `+ 8` dwords (`0x20` bytes) -> **376,566**. `0x10f00000 + 376566 * 32 = 0x11a7dec0`, the logged source
handle. All ten entries satisfy `handle == start + 32 * slot` (section 4), so the arithmetic is live, not
assumed.

**Why the destination is the same index.** The header of the host heap module states the design: translated
shaders index the heaps directly at the title's descriptor positions, so each host heap keeps the title heap's
order and slot `i` is made from what the title wrote at slot `i` (`descriptor/host.rs:1-6`). `HostHeap::new_as`
uses the title's slot count (`host.rs:383`); the log prints that count: `1245184`.

### 4. The source record and the destination slot, entry by entry
`record` is the `view_and_key` decoding of the 3 dwords at the source handle (`[tag, index, generation]`,
key = `generation << 32 | index`); `before`/`after` are `slot_state` = `(made, kept, ready)` read under only the
diagnostics shard lock and without writing anything; `desc` is `describe_slot` (used as corroboration only).

| frame | list | pipeline | source handle | title heap (object, start+count) | slot | record | before | after | branch |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 3 | 629 | `0x10347900` | `0x11a7dec0` | `0x4a15190` `0x10f00000+1245184` | 376566 | (100, 1) | 0, false, 0 | 4294967396, true, 4294967396 | made now: prepare and make |
| 4 | 630 | `0x10347900` | `0x11a9dec0` | same | 380662 | (100, 1) | 0, false, 0 | 4294967396, true, 4294967396 | made now |
| 5 | 586 | `0x10347900` | `0x11abdec0` | same | 384758 | (100, 1) | 0, false, 0 | 4294967396, true, 4294967396 | made now |
| 6 | 628 | `0x10347900` | `0x11addec0` | same | 388854 | (100, 1) | 0, false, 0 | 4294967396, true, 4294967396 | made now |
| 900 | 7 | `0x1037a730` | `0x11e9ca80` | same | 511572 | (11460, 1) | key, true, key | unchanged | ready: made already |
| 900 | 7 | `0x1036dc10` | `0x11e9b7c0` | same | 511422 | (11490, 1) | key, true, key | unchanged | ready |
| 900 | 7 | `0x10347900` | `0x11e9a500` | same | 511272 | (10524, 1) | key, true, key | unchanged | ready |
| 901 | 6 | `0x1037a730` | `0x11ebca80` | same | 515668 | (11454, 1) | key, true, key | unchanged | ready |
| 901 | 6 | `0x1036dc10` | `0x11ebb7c0` | same | 515518 | (11490, 1) | key, true, key | unchanged | ready |
| 901 | 6 | `0x10347900` | `0x11eba500` | same | 515368 | (10524, 1) | key, true, key | unchanged | ready |

`key` above is the entry's own record key (`4294978756`, `4294978786`, `4294977820`, `4294978750`, `4294978786`,
`4294977820`). The `901` labels are `presented() + 1` at record time, not an association: the label
records the recording window, never which presented frame the draw belongs to (§15.36 section 4). The two
non-composite rows at frame 900 and 901 are the other `s0+8` table entries of the same window; they are
controls, not the composite.

The composite's own view words are the same at every observation: `[28, 4, 5768, 0, 0, 1, 0, 0, 0, 0]`
(format 28 = `R8G8B8A8_UNORM`, dimension 4 = `TEXTURE2D`), and `describe` resolves both resources to a host
texture `3840x2160 f28 flags 0x1`. At frame 900 the source resource `0x57d01800` is one of the captured 4K
targets (`/tmp/cap37/frame-900-01-0x57d01800-3840x2160-f28-black.png`); at frame 3 the source resource is
`0x103dfce0`, not captured in this run. The log prints the view's resource pointer in decimal (`272497888`,
`1473255424`); they are `0x103dfce0` and `0x57d01800`, used as hex here. The `f900` entry's `desc` after is
`Shader(1473255424, ...)`, i.e. `0x57d01800`.

The 21 composite marks of the §15.36 probe (same draw, same slot arithmetic) say the same thing from the other
side: frames 3-22 print `state null` at slots 376566 + 4096*k (handles `0x11a7dec0` + `0x20000*k`, record
`(100, 1)` throughout), and frame 900 prints `state made` at slot 511272 (record `(10524, 1)`). A `state null`
mark and a `made now` entry are the same moment: the probe snapshots at trace time, before `Draw::prepare`
(`draw.rs:2349` before `:2353`), and the make happens inside `prepare` (which calls `tables`, `draw.rs:979`).
The marks print at harvest, so their timestamps are later than the trace; the stored `state` is the trace-time
one.

### 5. The destination: allocation, slot and state
**Destination allocation.** The host heap mirrors the title heap slot for slot, so the destination is the host
heap's persistent block at slot 376566 (or 511272), not a dynamic block: `tables()`'s pre-pass computes
`end = table + offset_dwords*4`, then `heap.index(end)` and `index >= host.count()`; here `index` is 376566 and
`host.count()` is 1245184, so the entry is not fresh (`draw.rs:1887-1909`) and goes through `table_entry`.
Dynamic slots start at `count + first` (`HostHeap::dynamic`); no entry in this run used one.

**Destination handles.** `HostHeap::cpu(index)` is `self.cpu + index * step` and `gpu(index)` is
`heap.GetGPUDescriptorHandleForHeapStart().ptr + index * step`, step 32 (`host.rs:1075-1087`). The destination
GPU handle is therefore the bound host view heap's GPU start plus `376566 * 32`; its absolute value is not in
the log, and the slot's identity is established by the index (which the shader computes) and by the title
arithmetic, not by a numeric GPU address.

**Destination state.** `slot_state` reports `(made, kept, ready)`: the record key the slot was last made from,
whether it holds a resource, and the ready key a later read compares. `describe_slot` prints `null` for a slot
never made, made null, or left null by a failed make (`host.rs:1653-1672`); it is textual and is used here only
as corroboration, never as proof that the destination holds what the source view says. The proof of content is
`made == key` (the slot was made from *this* record) plus `kept == true` (the make returned a held resource,
`make_marked`, `host.rs:2435-2439`) plus the code that writes the descriptor from the decoded view
(`host.rs:1523`).

### 6. The make: which branches, in which order
`table_entry` (`draw.rs:1818-1870`): resolve the table root (`1819`), `handle = table + offset*4` (`1822`),
`heap_of(handle)` (`1823`), `heap.host()` and `heap.index(handle)` (`1826`), memo (`1830`), then
`host.mirror(index, handle, true)` (`1846`), then `readable` for the view (`1863-1865`) and `defer_slot` for a
non-sampler heap (`1866-1868`). `mirror` (`host.rs:1395-1554`) then does one of:

1. `index >= self.count` -> `None`, warning `title slot past the host heap`, no make (`1396-1408`).
2. **Fast path** (`1419-1425`): `tag == VIEW_TAG`, `ready[index] == key`, the record decodes to a view, and not
   (for a draw, a placed texture) -> return the existing view; no make, no state change. This is the `ready:`
   branch. The logged `before` has `ready == key` and the composite's view is a `Shader` (not placed), so the
   fast path returns before the `made == key` test at `1449` can be reached: the frame-900/901 rows are this
   path, not the later one. The trace distinguishes them; it is not an inference from `before == after`.
3. **Record gone** (`1432-1442`): not a `VIEW_TAG` record, or `view_at(index, generation)` is `None` -> if the
   slot had been made (`made != 0`), clear `ready`, clear `made`, `make_null(index)` (`1439`) and
   `note_address(None)`; return `None`. This is one of the two `make_null` call sites.
4. **Already made from this record** (`1449-1451`): `made == key` and `!needs_remake()` -> return it.
5. **Placed-texture deferral** (`1463-1478`): `later` (a sync pass, a placed texture, and the at-once
   policy) -> push the slot on `left`, return the view, make nothing. Only for `View::Placed`; the composite's
   view is `Shader`, so `later` is false here.
6. **Make** (`1479-1543`): drop the slot lock, `prepare(&view)` (`1484`), re-lock, and if the title rewrote the
   record meanwhile, recurse (`1489-1492`). Then `ready = 0` (`1506`), `set_stride`, `note_address`,
   `made.set(key)` (`1518`), `make_marked(&view, self.cpu(index))` (`1523`), `null_for` if the make kept
   nothing and the view is not a sampler (`1528-1530`), `viewed.set` (`1532`), `keep` (`1540`), and
   `ready = key` for a kept texture (`1536`), stored at `1542`.

`make_marked` (`2435-2439`) calls `make` (`2578`) and writes the mark; `make` refuses views the host cannot make
(`fits`, `2450`: typed depth, denied SRV, unstoreable typed UAV), and `mirror` then calls `null_for` (`2809`, from
`1528-1530`) to write a null descriptor, leaving `made` at the key with `kept == None` and `ready == 0`, so the
next draw retries it. The frame-3 rows show the success side: `after kept true`.

The second `make_null` call site is the fresh path: `tables()` allocates `host.dynamic(n)` (`1960`), and for
each of the `n` entries with no view at `table + k*32` calls `host.make_null(index)` (`1986`); a fresh block
that cannot be allocated sets `table_failed` and drops the draw (`1966`). The fresh path also caches by
`(table, hash of the first n record words)` (`1934-1943`, `1944`, `1969`) and replaces the root offset with
`first * 32` (`1993`). None of this ran for the composite slots: they are in the persistent block.

**Who can make a slot the title copied as bytes.** The title does not call `CopyDescriptorsSimple` for these
tables; the module says it copies descriptors into its heap as bytes, so only a change of its memory shows them,
and the sync is called before each submission (`descriptor.rs:253-259`). The call-based copies do mirror
immediately (`copy_simple`, `descriptor.rs:1409-1423`, and `copy`, `:1428`), so a title call would have made the
slot at copy time; the byte copies are seen only by `sync_heaps` (`descriptor.rs:261` -> `sync`, `330`) which
mirrors the written pages with `for_draw = false` (`sync_slots` `:1100`, `mirror(..., false)` `:1277`;
`sync_wide` `:1343`; `sync_left` `:1384`), from the submission path (`host.rs:2058-2067`, comment: descriptors
the title copied into its heaps itself). The other makers of a slot are the call-based copies
(`copy_simple`/`copy` -> `descriptor.rs:247`), view creation (`record` -> `mirror`, `descriptor.rs:1092-1113`),
the read-mark make (`descriptor.rs:621`, `:677`), `publish` (`host.rs:1559-1570`) and `remake_unordered`
(`host.rs:1731-1738`). View creation cannot be the maker of these table slots: `record` gives every created view
its own record index, and the four slots hold one index (100), so they are copies of a view created elsewhere.

The log shows these entries are copies, not views created in place: one record `(100, 1)` sits at four
different slots (frames 3-6), and one record `(10524, 1)` at two (frames 900, 901). A view created in place
would have its own index at one slot only. The read-mark makers are excluded for these slots: every harvest
prints `in_reads false reads 0` for them (section 7).

### 7. The early `null` and the later `made` compared

| | early null: td37 frame 3 | late made: td37 frame 900 | td36 frame 2 | td36 frame 3 |
| --- | --- | --- | --- | --- |
| source handle | `0x11a7dec0` | `0x11e9a500` | `0x119fdec0` | `0x11a1dec0` |
| source heap / index | `0x4a15190` `0x10f00000`, 376566 | same heap, 511272 | `0x4a17b20` `0x10ea0000`, 372470 | same heap, 376566 |
| record key (index, gen) | 4294967396 (100, 1) | 4294977820 (10524, 1) | 4294967396 (100, 1) | 4294967396 (100, 1) |
| view metadata | `Shader(0x103dfce0, [28,4,5768,...])`, host `3840x2160 f28` | `Shader(0x57d01800, same words)`, host `3840x2160 f28` | words `[28,4,5768,...]`, host `3840x2160 f28` | same |
| destination slot | 376566 | 511272 | 372470 | 376566 |
| destination state at trace | 0, false, 0 (`desc null`) | key, true, key (`desc Shader`) | `state null` | `state made` |
| branch | made now: prepare and make | ready: made already (fast path) | not logged (no §15.37 in that run) | not logged |
| did the composite draw use it | yes, this entry is its table | yes | yes | yes |
| cache / reuse | persistent slot, no memo, no fresh block | same | same | same |

**The difference.** In the early observation the record was already in the slot (the title had byte-copied it)
but no `mirror` had run since: `ready` was 0 and `made` was 0, so the fast path could not apply and the draw's
own `table_entry` made the slot (state goes from (0, false, 0) to (key, true, key) in the same call). In the
late observation a `mirror` of the same record had already run before the draw's trace (section 6: only a sync
or a draw sees a byte copy), so the fast path returned the existing view and the entry changed nothing. The same
two states appear in td36 at frames 2 and 3 for the *same* record (100, 1) at slots 372470 and 376566: the
frame-2 slot had been copied and not yet mirrored; the frame-3 slot had been mirrored before the trace.

**Why the timing differs between runs and frames.** The title copies its per-frame table into a new block and
the host synchronises heaps before submissions, so whether a slot is made at trace time is decided by the order
of two events the title controls: its byte copy and the last pre-submission sync. td37 frames 3-6 copied after
the last sync (null at trace); its frames 900/901 (and td36's frame 3) copied before one (made at trace). The
first composite draw of the run appears at frame 3 in td37 and at frame 2 in td36, which is per-run boot timing,
not a mismatch; it only shifts which frame is the first observed.

**Cross-check that the make is from this record.** The frame 900 -> 901 control `0x1037a730` changes record
(11460, 1) -> (11454, 1) while its destination moves to a new slot (511572 -> 515668) and is still `ready` at
901: the slot was made from the *new* record, not left over from an older one (a stale make would have made
`mirror` rewrite it, and the branch would read `made now`). `0x1036dc10` keeps record (11490, 1) at both, and
`0x10347900` keeps (10524, 1) at both.

### 8. The fourteen questions
Each answer says whether it was **observed** in this run or is **static** (source only, not exercised).

1. **Root parameter.** **Observed**: `s0+8` = root parameter 0, `Root::Table`, dword offset 8 (32 B), kind
   `Srv`; the line prints the stage (`pixel`, shader hash `a78d088fa55aa495`) and the pipeline. The same code
   path serves compute (`compute` selects the root arrays and `SetComputeRoot32BitConstants`).
2. **Destination GPU handle.** **Observed** as the slot index: 376566 (frames 3-6) and 511272 (frame 900).
   **Static** for the numeric handle: `HostHeap::gpu(index)` = the bound host heap's GPU start +
   `index * 32` (`host.rs:1075-1081`). The heap's GPU start is not logged.
3. **Source handle.** **Observed**: `0x11a7dec0` (frame 3), `0x11a9dec0`, `0x11abdec0`, `0x11addec0` (frames
   4-6), `0x11e9a500` (frame 900), `0x11eba500` (frame 901). These are title CPU descriptor addresses; the
   table base is the handle minus 32 (`0x11a7dea0` for the first).
4. **Source heap and index.** **Observed**: title heap object `0x4a15190`, start `0x10f00000`, count
   1245184; index = `(handle - start)/32` = 376566, 380662, 384758, 388854, 511272, 515368. Verified for all
   ten entries (`handle == start + 32*slot`). The host heap that receives the descriptor is the heap the same
   title heap object's `host()` returns, bound at position 0 by `bind_heaps`.
5. **Source record.** **Observed**: `[VIEW_TAG, 100, 1]` (frames 3-6) and `[VIEW_TAG, 10524, 1]` (frames 900,
   901), with view words `[28, 4, 5768, 0, 0, 1, 0, 0, 0, 0]`; `View::Shader(0x103dfce0, ...)` and
   `View::Shader(0x57d01800, ...)`. A correction to §15.36 section 3: it decoded the key `4294967396` as
   index 4, generation 1; the index is **100** (`0x1_0000_0064`), and the 4 is the view's dimension word.
   §15.36's slot, address and bitmap findings did not use the index and stand.
6. **Destination allocation.** **Observed**: the host heap's persistent block, slot 376566 / 511272 of
   1245184 (the entry prints `count 1245184`, which is `host.count()`); **static** for the block identity
   (`HostHeap::new_as` uses the title count; dynamic slots start at `count`).
7. **Persistent or dynamic.** **Observed/static**: persistent. `tables()`'s fresh pre-pass finds
   `heap.index(end)` = 376566 (or 511272) and `index < host.count()`, so the slot is not in `fresh`, and
   `table_entry` runs instead of the dynamic make (`draw.rs:1901-1910`).
8. **Which branch makes from a valid view.** **Observed** by the state transition, **static** by the code:
   the `mirror` slow path, `prepare` -> `made.set(key)` -> `make_marked(&view, cpu(index))` -> `keep` ->
   `ready = key` (`host.rs:1479-1543`). The fast path (`1419-1425`) instead returned the existing view at
   frames 900/901 (no state change).
9. **Which calls `make_null`.** **Static**: `mirror` when the record is not a view and the slot had been made
   (`host.rs:1432-1442`, `make_null` at `1439`), and the fresh-block path when an entry has no view
   (`draw.rs:1978-1990`, `make_null` at `1986`). A failed `make_marked` does not call `make_null`; it calls
   `null_for` with `made` already set and `ready = 0` (`host.rs:1523-1530`). `evict` also uses `null_for`, not
   `make_null` (`host.rs:1687-1713`).
10. **Any branch that leaves a slot unmade.** **Static** (and **observed** as the `before` state): the
    placed-texture deferral (`later`, `host.rs:1463-1478`, ready 0 and no make, slot pushed on `left`);
    `index >= self.count` (`1408`); an entry whose handle is outside every bound heap or past the title count
    (`draw.rs:1823-1828`; skipped, no make, no null); `table_failed` for a fresh block (`1966`, the draw is
    dropped); a no-view record on a slot never made (`made == 0`, `1432-1442`: nothing is written). The frames
    3-6 `before (0, false, 0)` are the ordinary case of this list: the record is there, the slot is not yet
    made, and the draw's own entry makes it.
11. **Out-of-range or invalid source: null or error.** **Static**: a handle outside the bound heaps, or past
    the title count, is skipped silently (`heap_of` `None`, `heap.index` `None`), no null is written and no
    error is raised; the shader would read whatever the slot holds. A record that is not a view (bad tag, or a
    released view) gives `None` and, if the slot had been made, a null descriptor. Only a table root outside
    the bound heaps is warned about (`user_value`, `draw.rs:654-663`: `once!` and root constant 0, so the
    shader would index slot 0); that case did not occur.
12. **Generation mismatch or stale records.** **Static** (and **observed** on the control): the key includes
    the generation, so a slot rewritten with a new generation fails `ready == key` and is remade;
    `view_at(index, generation)` returns `None` for a released view, and the slot is nulled if it had been
    made. No stale view is dereferenced: the record words are re-read under the slot lock (`1429`) and a
    change during
    `prepare` recurses (`1489-1492`). The `0x1037a730` 900 -> 901 change ((11460, 1) -> (11454, 1), new slot,
    still ready) was made from the new record (ready == key), so it is not a stale copy of the old one.
13. **Once per table, per draw, or cached.** **Observed/static**: per draw, each `Table` used-resource entry
    goes through `table_entry` and `mirror`; the fast path is the only dedup when the memo is off
    (`VICTORY_TABLE_MEMO` unset, so `memo` never skips). The persistent slot is the cache across draws, lists
    and frames. The fresh path is cached by `(table, hash of the first n record words)` (`fresh_tables`).
    Frames 3-6 each have a different slot and a different list, so no cross-frame reuse decided those makes.
14. **Reuse after the source changes.** **Static** (and **observed** on the control): the record key changes
    -> the fast path fails -> the slow path remakes the same slot from the new view; for a fresh block the
    table hash changes -> a new dynamic block. A slot whose record is unchanged keeps its descriptor (that is
    what `ready` means at frames 900/901), and the sync then does no work for it.

### 9. What this establishes, and what it does not
**Established.** (a) The source: the title's root table handle, the root constant, the shader index and the
3-dword record, resolved live. (b) The destination: the same index in the host heap's persistent block, with
the state before and after the make. (c) The branch for the early observation: the draw's own `table_entry` ->
`mirror` slow path -> `make_marked` -> `keep` -> `ready = key`. (d) The branch for the late observation: the
`mirror` fast path, requiring an earlier make of the same record. (e) The difference: whether a mirror of that
record ran before the trace (a pre-submission heap sync, the only caller that sees a byte copy, or any earlier
mirror of the same record) or not. Nothing in the descriptor's content, the destination slot's identity or the
view differs between the two.

**Classification A**, with one residual: the log proves the *branch* each observation took and the record each
slot holds, but no line names the caller that made the frame-900/901 slots before the draw. The source says
that for a record the title copied as bytes the only maker is `mirror`, called either by the pre-submission
`sync_heaps` (`for_draw = false`) or by a draw's table entry (`for_draw = true`). The read-mark makers are
excluded for these slots by the clear bit and `reads 0`; no `s0+8` entry in those frames names the slot earlier,
but a draw reading the same slot through another root parameter would not be logged, so a draw is not excluded
that way. The residual is therefore between a recent sync, an older make of the same record that survived in the
persistent slot, and an unlogged draw that read the same slot earlier; all three call the same `mirror`, the
destination content is identical, and the classification of the *construction* does not depend on which. What is
not proven: the absolute GPU handle of the destination, and that the descriptor read by the shader after the
submission is the one logged here (the log stops at the make; the capture records the frame's targets black).

**Not a cause of the black output.** Every observation shows a valid, held descriptor at the destination in
both states (the frame-3 make keeps a resource, `desc Shader(...)`; the frame-900 slot was kept from the same
record), and the captured targets are black whether the slot was made at trace time or earlier. Nothing here
links table construction to the sampled resource or to the rendered output, and no claim is made that it does.

### 10. Changes, reproduction and artifacts
Files changed: `crates/victory-gpu/src/tablewatch.rs` (new), `crates/victory-gpu/src/lib.rs` (one `mod`),
`crates/victory-gpu/src/draw.rs` (stage hook and the watch block, diagnostics only),
`crates/victory-gpu/src/descriptor/host.rs` (`slot_state`, diagnostics only). Build:
`cargo build --profile diag -p victory --features diagnostics --target x86_64-pc-windows-gnullvm`. Run:
`sh /tmp/run-td37.sh`; analysis: `python3 /tmp/an37.py /tmp/td37.log`. The released binary was not rebuilt,
the package root and its symlinks were not modified, and no earlier artifact was deleted or overwritten. The
two earlier lessons hold: build the sources as arrays of lines, and `slot` and `key` must be read live per run
(td36's heap `0x4a17b20`/`0x10ea0000`, td37's `0x4a15190`/`0x10f00000`; td36 frame 900's record index 902, td37's
10524).

## 15.38 — The first missing pixels: content traced through the movie path to three no-op pipelines

Baseline: no git; release `97428992` B Dec 4 22:44 untouched; diag `101676544` B Dec 5 12:58 (built for this
section); 9.2 GiB free; every earlier log, capture, registry dump and research section retained. Three
diagnostics-only source additions, one diag build, one run under the 240 s watchdog. No descriptor-semantics,
content, synchronization, submission-order or rendering change; no forced materialisation or injected pixels;
no int3 or single-stepping; no hot-path logging; the capture window was frames 512 and 900 only. Sections
15.24-15.36 are unchanged (4507-line md5 `e3c423a887ada1c88a7cd7c24c18d876`, 4725-line md5
`0f5b9c7fc55b1f7425e7f7ecc2bff424`); §15.37 is unchanged; this section is appended after line 5073 of the
5073-line `RESEARCH.md`.

Mission: find the first point where the title's pixels should exist and do not, and decide whether they are
(1) never produced, (2) produced but not uploaded or copied, (3) lost in resource or view translation, (4)
present but not read by the shader, (5) read but not written to the render target, or (6) written but lost in
resolve, present or capture. Explain the all-zero 3840x2160 output with evidence, not a speculative fix.

### 1. Executive summary
**The title produces the image and it reaches the host texture byte for byte. The loss is at pipeline
execution: the three graphics pipelines that carry the movie frame to the screen are D3DMetal no-op PSOs.
Their draws bind the right resources, record normally and write nothing. The first absent pixels are the YUV
pass's 3840x2160 `f29`; the blit and the composite downstream are the same condition.**

The chain, per-run addresses (frames 512 and 900):

- The title's three movie planes `0x58612900` (1920x1080 `f61` luma), `0x58612830` (3840x2160 `f61`) and
  `0x586129d0` (1920x1080 `f61` chroma) contain real data. At frame 512: 2,073,600 of 2,211,840 bytes nonzero
  (max 207), 8,294,400 of 8,294,400 (max 255) and 2,073,600 (max 170), with hashes `969a321f2dd5c902`,
  `efd587f14763272f`, `53fc8c4b8cb57ae1`. The host copies dumped after submission 2047 have the **same three
  hashes and maxima** (section 4): the upload is byte-exact. At frame 900 the same title resources have new
  hashes and maxima, so the title is still writing frames.
- The YUV pass (PS `3bfe730f7e24ee1a`, VS `f7f331c8c5b3a0d8`, pipeline `0x10300100`) samples those three
  planes through `s0+8/16/24` and renders to the 3840x2160 `f29` `0x58612d10`. After its submission the `f29`
  dump is **all 8,294,400 texels `[0,0,0,0]`** (frame 512 `s2047-03`, frame 900 `s3613-03`).
- The blit (PS `f9bf13c6c099ccec`, VS `80cb958cde505e15`, pipeline `0x104706b0`) samples that `f29` through
  `s0+8`; it and the composite (PS `a78d088fa55aa495`, VS `0602c2384acbb3b2`, pipeline `0x53996a0`, sampling
  the first-noted `f28` through `s0+8`) target a 3840x2160 `f28`. The `f28` dumps are all zero, as are both
  swapchain buffers (`0x49e24e0`, `0x49e2410`).
- Those three PS/VS pairs are the three native PSOs dumped at 07:29:56.365904/373143/376373; their host
  pipelines were built at 07:29:56.384742/384783/384903 (`ms=14/6/3`). At 07:29:56.3846 D3DMetal printed the
  only six error lines in the run: `Failed to compile stage in function` and `marking PSO(54/55/56) as no-op`.
  Victory logged the host pipelines as created because `CreateGraphicsPipelineState` returned success. The
  draws are recorded and counted (`drawn`), the descriptors print the right resources, and the GPU writes
  nothing: the no-op PSO is the first missing step.
- The 33x33 `f10` compute target is nonzero in the same frames, so the readback path is not what turns the
  image black (section 5).

Classification: **(5) at the frame level** — the shader's inputs are present and bound, the draw is issued, the
target is not written — with the loss one level below the descriptor: the pipeline is marked no-op. Categories
(1), (2), (3) and (6) are ruled out for this chain; (4) is not the failure mode (the shader never runs). The
Metal rejection reason and the release-build behaviour are unresolved (section 10).

### 2. Additions, build, run and artifacts

Three read-only additions, all diagnostics-only:

1. `crates/victory-gpu/src/host.rs:7008` `pub(crate) fn title_content() -> bool`: true iff
   `VICTORY_TITLE_CONTENT` is set (a `OnceLock`), so the title-memory probe is opt-in.
2. `crates/victory-gpu/src/draw.rs:2894` (free function `probe_title`), called from `probe_reads`
   (`draw.rs:2128`): for the shader named by `VICTORY_TRACE_READS`, if `title_content()` and the format is
   60..=65, it reads the title resource's CPU memory (`resource::title_texture`, `resource::texture_kind`,
   `host::read_into`), counts nonzero bytes, the maximum and an FNV-1a hash, and logs `title content ...` at
   `victory_gpu::trace`. It dedupes per frame/texture; it does not write, synchronize or change a view.
3. `crates/victory-gpu/src/capture.rs:612` `dump_one`: for `by` starting with `read ` and formats 60..=65, a
   fast path over the mapped rows that logs `read texture ... nonzero/max/hash` and skips the slow `to_rgba`
   path. It reads the host copy, the texture the shader actually samples, and does not modify it.

Build: `cargo build --profile diag -p victory --features diagnostics --target x86_64-pc-windows-gnullvm`,
37.1 s, warnings pre-existing (`crash.rs:2332 unused cap`, `draw.rs:2019 unused listed`, `device.rs:282
STUB_DEVICE_QUERY`). Diag binary `target/x86_64-pc-windows-gnullvm/diag/victory.exe`, 101,676,544 B, Dec 5
12:58. Release binary `.../release/victory.exe`, 97,428,992 B, Dec 4 22:44, untouched.

One run: `sh /tmp/run-td38.sh` (same harness as td37; `VICTORY_CAPTURE=/tmp/cap38`,
`VICTORY_CAPTURE_FRAMES=512,900`, `VICTORY_DUMP_TARGETS=1`, `VICTORY_TITLE_CONTENT=1`,
`VICTORY_TRACE_READS=3bfe730f7e24ee1a`, `VICTORY_SHADER_SOURCES=/tmp/shaders-rpf/sources`,
`VICTORY_DRAW_TRACE=900`, `VICTORY_LOG=victory_gpu::draw=debug,victory_gpu=info`, `VICTORY_KEYS=20:Enter,
30:Enter,40:Enter`, 1280x720 window, 240 s watchdog). The log is `/tmp/td38.log`, 5,130,199 B, 20,529 lines,
07:29:43.534738 to 07:31:14.159684. The last present is frame 1024 at 07:31:01.887; the remaining 12 s are
title asset reads with no present (a session-length caveat, not the black frame). Artifacts: `/tmp/cap38`
(248 KiB, 33 PNGs), the run script, `/tmp/an38.py`, and `/tmp/hb3` (a BLAKE3 helper, section 7).

`RESEARCH.md` was 5073 lines, md5 `3a4c6e64441f8960061870429d2c2fe4` before this section; the first 4507 lines
and the 4725-line prefix are the two hashes above after it.

### 3. The chain, backwards

| # | consumer | binding as recorded | producer / resource | content at the boundary | label |
|---|----------|---------------------|---------------------|--------------------------|-------|
| 1 | composite PS `a78d`, `s0+8` (Sampler `s2+0`) | 3840x2160 `f28`, `words [28,4,5768,0,0,1,0,0,0,0]`, `flags 0x1`, `mem 0x74d0780000` | the `f28` noted first (`0x5808d820`, the blit's target) | target all zero | binding observed; source inferred (blit -> composite order); target `0x49e24e0` observed as the last first-noted `f28` |
| 2 | blit PS `f9bf`, `s0+8` (Sampler `s7+0`) | 3840x2160 `f29`, `words [29,4,5768,0,0,1,0,0,0,0]`, `flags 0x1`, `mem 0xd22350000` | YUV pass's target `f29` `0x58612d10` | all zero | observed |
| 3 | YUV PS `3bfe`, `s0+8/16/24` (Sampler `s0+0`) | 1920x1080/3840x2160/1920x1080 `f61`, `words [61,4,5768,0,0,1,0,0,0,0]`, `slot stale`, `mem 0xd17b50000/0xd18350000/0xd16f50000` | title movie planes `0x58612900/0x58612830/0x586129d0` | 2,073,600 / 8,294,400 / 2,073,600 nonzero; host copies byte-equal | observed (sections 4 and 6) |
| 4 | title decode (CPU) | `f61`, `Dimension 3`, one mip, sample count 1 | the title writes these resources itself | nonzero and advancing | observed |
| 5 | the three passes | pipelines `0x53996a0`, `0x10300100`, `0x104706b0`; PS/VS pairs as above | native dumps .365-.376; host pipelines .3847 | PSO 54/55/56 marked no-op | errors observed; pass-to-number mapping inferred from order/window |

The backwards trace reaches a real, nonzero producer in four steps and stops there. The forward trace below
shows where the value stops.

### 4. The title's pixels exist and are uploaded byte for byte

`VICTORY_TRACE_READS=3bfe730f7e24ee1a` probes every title texture the YUV pixel shader names. The probe reads
the *title* memory (`title_texture`), not the host copy; the `read texture` dump reads the *host copy*. Same
hash in both means the upload delivered the same bytes.

| slot | title resource | desc | title memory at frame 512 | host copy after `s2047` |
|------|----------------|------|---------------------------|--------------------------|
| `s0+8` | `0x58612900` at `0xd17b50000` | 1920x1080 `f61` | 2,073,600 / 2,211,840 nonzero, max 207, hash `969a321f2dd5c902` | `frame-512-s2047-04`: 2,073,600 / 2,211,840, max 207, hash `969a321f2dd5c902` |
| `s0+16` | `0x58612830` at `0xd18350000` | 3840x2160 `f61` | 8,294,400 / 8,294,400, max 255, hash `efd587f14763272f` | `...-05`: 8,294,400 / 8,294,400, max 255, hash `efd587f14763272f` |
| `s0+24` | `0x586129d0` at `0xd16f50000` | 1920x1080 `f61` | 2,073,600 / 2,211,840, max 170, hash `53fc8c4b8cb57ae1` | `...-06`: 2,073,600 / 2,211,840, max 170, hash `53fc8c4b8cb57ae1` |

Lines `14961-14965` (title content), `15003-15005` (host copies), `14999-15021` (targets). A second plane set
(`0x58612b70`, `0x58612aa0`, `0x58612c40`; `mem 0xd16b50000`, `0xd17350000`, `0xd16750000`) is also probed at
frame 512 with nonzero hashes `c76531a9cb7c8f19`, `2dcb2856245c3f26`, `5b90ef239d72a2ff`; it was not the set
dumped to host copies in that submission. The `title content` lines for frame 900 (`17157-17161`):

```
0x58612900 1920x1080 f61 at 0xd17b50000 2211840 bytes readable true: 2073600 nonzero, max 130, hash 356963f82aef18f3
0x58612830 3840x2160 f61 at 0xd18350000 8294400 bytes readable true: 8294400 nonzero, max 255, hash 95ccc61c62f8011d
0x586129d0 1920x1080 f61 at 0xd16f50000 2211840 bytes readable true: 2073600 nonzero, max 136, hash d7b763706cadf6c7
```

These are different hashes from frame 512: the title is writing new frames into the same resources. The
frame-900 host copies were not in that submission's dump list (the probes fired, the `read texture` dumps did
not), so the frame-512 equality is the byte-exact upload proof; at frame 900 the host texture is at worst the
frame-512 content, which is still nonzero. The upload path is `draw.rs:2861 crate::texture::upload(...)` when
the title has written the resource (`title_written()`), and `texture.rs:525` uploads once per list; the
equality above is the observed result of that path.

### 5. Every GPU target in the chain is zero

| frame | dump | resource | desc | content |
|-------|------|----------|------|---------|
| 512 | `s2047-03` | `0x58612d10` | 3840x2160 `f29` | `format=29 low=[0,0,0,0] high=[0,0,0,0] zero=[8294400,...] texels=8294400` |
| 512 | `s2047-01` | `0x5808d820` | 3840x2160 `f28` | same, all four channels zero |
| 512 | `s2047-02` | `0x5808d8f0` | 3840x2160 `f19` | `format=39 low=0.0 high=0.0 p50=0.0 p99=0.0 nonzero=0.0` |
| 512 | `s2047-07` / present `05` | `0x49e24e0` / `0x49e2410` | presented `f28` | all zero |
| 512 | `s2047-00` / present `04` | `0x25f7f800` | 33x33 `f10` compute | `low=0.0 high=1.0 p50=0.25 p99=1.0 nonzero=1.0` |
| 900 | `s3613-03` / `-04` and present `03`/`04` | `0x58612d10` / `0x49e24e0` / `0x49e2410` | `f29` / presented `f28` | all zero |
| 900 | `s3613-00` | `0x25f7f800` | 33x33 `f10` compute | nonzero (p50 0.25) |

All 29 of the 4K target PNGs are the same 6,121-byte black image (md5 `5f58f896c300f3002eeddf7acf9de5da` for
`frame-900.png`, the `f29` dump and the presented `f28`), while the 33x33 compute dump is a 471-byte nonzero
image. The presented frame-1 line already says `draws=0 drawn=0` (`10462`) and the black detector reports
`a black frame after a frame that was not frame=1 resource=0x49e2410 ... black_frames=1 levels=[0]` (`10467`).

These dumps are not a read-too-early artifact: `capture.rs:459 dump_submission` runs "after submission `sub`
has run" and `capture.rs:449` notes "Every submission has run"; the present-time `dump_targets` runs after
`settle_late` (`queue.rs:858-861`), and `save_read_back` maps only because "the copy finished (every
submission is waited for)" (`capture.rs:214`). No target has `SampleDesc.Count > 1` (the dumps would skip it),
so there is no MSAA resolve in this path. The 33x33 compute dump proves the readback machinery returns nonzero
data when the GPU wrote some.

### 6. What the composite pass actually has bound

The frame-900 trace (`17143-17166`) lists every draw of the frame (six here, under the 24-draw cap), with
root-table slot indices, view words, the exact sampler and the viewport/scissor. The three movie passes,
verbatim fields shortened:

```
draw draw 4 pipeline 0x10300100 targets ["3840x2160 f29"] topology 5 view 3840x2160 at 0,0 depth 0-1 scissor 0,0..3840,2160
  reads f7f3 Srv s0+0 placed 128x1 f0 at 0x11e7c9e0; Cbv s0+40 [1.0,0,0,0]; Cbv s0+48 [1.402,-0.71414,0,0]
  3bfe Sampler s0+0 ImmediateSampler; Srv s0+8 1920x1080 f61 mem 0xd17b50000 slot stale;
  Srv s0+16 3840x2160 f61 mem 0xd18350000 slot stale; Srv s0+24 1920x1080 f61 mem 0xd16f50000 slot stale;
  Srv s0+32 placed 1x1 f28 at 0xf21e60000; Cbv s0+48 [1.402,-0.71414,0,0]
draw draw 4 pipeline 0x104706b0 targets ["3840x2160 f28"] topology 5 view 3840x2160 at 0,0 depth 0-1 scissor 0,0..3840,2160
  reads 80cb Srv s0+0 placed 128x1 f0; Cbv s0+16 [1.0,0,0,0]; f9bf Sampler s7+0 ImmediateSampler;
  Srv s0+8 3840x2160 f29 flags 0x1 mem 0xd22350000
draw draw 3 pipeline 0x53996a0 targets ["3840x2160 f28"] topology 17 view 3840x2160 at 0,0 depth 0-1 scissor 0,0..3840,2160
  reads 0602 Srv s0+0 placed 128x1 f0; Cbv s0+16 [1.0,0,0,0]; a78d Sampler s2+0 ImmediateSampler;
  Srv s0+8 3840x2160 f28 flags 0x1 mem 0x74d0780000
```

The trace prints up to three vertices per draw: the YUV draw's are `[0,1,0] [0,0,0] [1,1,0]` (`vb
0x11e7cb50+4080` stride 24), the blit's `[0,0,0] [0,2160,0] [3840,0,0]`, the composite's `[0,0,0] [0,2160,0]
[3840,2160,0]`. The other three draws of the frame are the `dfaf` pipeline
`0x4b47000` (target `f28`, reads a `Descriptor` that the resolver printed without a resource), the `edc1`
pipeline `0x25c6eda0` (target `f28`, CBV `[0.0,0.0,0.0,0.0]`, 3 vertices), and the indexed draw `0x7345150`
with `reads ["no host pipeline"]` (60 indices from 39592, garbage vertices, dropped). None of them writes
nonzero content into either `f28`.

The slot indices are real table consumption, not just descriptor existence: `s0+8/16/24` are the root-table
indices the shader uses, and the trace prints the resource/format/words behind each. §15.37's host table
construction is what makes those indices resolve; this section's probes read the same resources' content.
The three plane slots print `slot stale` (not `made`); the view behind each is still the right title
resource, and the content dumps below show the host copies are nonzero. `stale` is a host slot-state label,
not a missing or wrong texture.

The composite's source and target are both 3840x2160 `f28`. The target list is a `Vec` in first-note order
(`host.rs:3932-3938` pushes only a resource not already present; `queue.rs:2536-2544` dumps in that order),
so at frame 900 the order `0x5808d820` (01), `f19` (02), `f29` (03), `0x49e24e0` (04) means the composite
(the last draw) was the first to note `0x49e24e0`; the earlier draws noted `0x5808d820` and the depth. The
composite's target is therefore `0x49e24e0` (a swapchain buffer) and its source `0x5808d820` (the blit's
target) (target observed from the first-note order; source inferred from the pass order). The presented
buffer at the frame is `0x49e2410` (present dump `04`); both are all zero, so the classification does not
depend on which swapchain buffer the present picked.

### 7. Why nothing is written: three PSOs are no-ops

Timeline (all lines from `/tmp/td38.log`, one run):

| time | line | event |
|------|------|-------|
| 07:29:55.493 | 168 | `host pipelines all made made=11 loaded=42 started_early=0 screen_passes=0` |
| 07:29:55.534 | 172 | `host pipeline shaders=[vertex dfafaf385b2f94e8, pixel 06295fb1d1aefb78] ms=5` (a library load; no native dump precedes it) |
| 07:29:56.365904 | 181 | native PSO `ps=b2e813c0805d55cf8c1656ea3e1a1f52 vs=04cf10b425938ecca5b19f2ae14592ab ps_found=true vs_found=true` (composite) |
| 07:29:56.368-370 | — | `shader translated` 0602, a78d |
| 07:29:56.373143 | 196 | native PSO `ps=de0f683b503d32eef4c753b926ca3b3a vs=f6f59643ed9329441adc8cf5565bd4b9 ...` (YUV) |
| 07:29:56.375-377 | — | `shader translated` f7f3, 3bfe |
| 07:29:56.376373 | 204 | native PSO `ps=5e9d9dbb4736554c13f6d6e9a6e8444c vs=a89eea3aedbd64bb196b084b0c452779 ...` (blit) |
| 07:29:56.378-380 | — | `shader translated` 80cb, f9bf |
| 07:29:56.3846 | 223-228 | three `[CompileGraphicsPipelineStages:972][ERROR] Failed to compile stage in function` + `[D3DMGraphicsPipelineState:378][ERROR] ... marking PSO(54/55/56) as no-op` |
| 07:29:56.384742/384783/384903 | 229-231 | `host pipeline shaders=[pixel a78d..., vertex 0602...] ms=14`, `[pixel 3bfe..., vertex f7f3...] ms=6`, `[pixel f9bf..., vertex 80cb...] ms=3` |
| 07:30:00.362 | 10485 | `first bind pipeline=0x53996a0 frame=2 stage="pixel" ...` (composite) |
| 07:30:26.041 | 14534 | `first bind pipeline=0x10300100 frame=447 ...` (YUV) |
| 07:30:26.100 | 14540 | `first bind pipeline=0x104706b0 frame=447 ...` (blit) |

The three native dumps are the composite, YUV and blit pairs; the three host-pipeline logs at .3847 are the
same three pairs in the same order, and they are the only host pipelines created in that window. The three
errors fall after the last native dump and before those three successes. D3DMetal's PSO numbers are 54/55/56;
the run has exactly three compile failures and exactly three movie pipelines in that window, so the failure
set is the movie set (observed); which number belongs to which pass is inferred from the order. A count of
host pipelines alone does not reproduce the numbers: the run also loads cached pipelines (`dfaf` at .534758,
several at 07:29:59) and builds compute pipelines, neither of which is a new graphics PSO numbered here.

The error does not reach Victory's error path: `pipeline/host.rs:1152-1158` logs `host pipeline refused` only
when `CreateGraphicsPipelineState` returns `Err`; here it returned `Ok`, so the `host pipeline` line at
`host.rs:1160-1166` is the success log. The source already documents the behaviour:
`pipeline.rs:313` — "D3DMetal makes such a pipeline and marks it a no-op: its draws are dropped without an
error (#132)". The draws are therefore recorded and counted (`frame=512 draws=2690 drawn=902`), and no pixels
are written.

The three failing shaders are a shader-specific failure, not a general failure of the diagnostics source
path: the run logs 58 `ps_found=true` native dumps (with repeats) and only three compile errors, all in this
window; other source-DXBC pipelines (the `dfaf` pair, the clear, the 33x33 compute) compiled and ran. All
three failing PSs use an `ImmediateSampler` (frame-900 trace: `3bfe s0+0`, `f9bf s7+0`, `a78d s2+0`), which
is the most visible common property, but whether D3DMetal's Metal compiler rejects the static-sampler
lowering is **unresolved** — the log prints no stage or function name.

Mapping the runtime 16-hex hashes to the source containers (BLAKE3 of the file, first 8 bytes; `/tmp/hb3` over
`/tmp/shaders-rpf/sources/*.dxbc`):

| pass | VS hash -> source | PS hash -> source |
|------|-------------------|-------------------|
| YUV | `f7f331c8c5b3a0d8` -> `f6f59643ed9329441adc8cf5565bd4b9.dxbc` | `3bfe730f7e24ee1a` -> `de0f683b503d32eef4c753b926ca3b3a.dxbc` |
| blit | `80cb958cde505e15` -> `a89eea3aedbd64bb196b084b0c452779.dxbc` | `f9bf13c6c099ccec` -> `5e9d9dbb4736554c13f6d6e9a6e8444c.dxbc` |
| composite | `0602c2384acbb3b2` -> `04cf10b425938ecca5b19f2ae14592ab.dxbc` | `a78d088fa55aa495` -> `b2e813c0805d55cf8c1656ea3e1a1f52.dxbc` |

The same PS/VS pairs are dumped again after the errors (`5e9d.../a89e...` at .389696 and .394997, `9a38.../
a89e...` at .381505 etc.) without new `host pipeline` lines or errors; that is consistent with the failed host
pipeline being reused, but the diagnostics does not prove which title PSO object each later dump belongs to.

### 8. Submission, synchronization and the capture boundary

- The three passes are recorded within frame 900 (YUV `.979981`, blit `.017633`, composite `.017835`; the log
  does not print submission numbers per draw). Their targets are dumped after submission `s3613`: `f29` at
  `.096`, the `f28` `0x49e24e0` at `.829`. The `title content` reads are in the same window (`17157-17161`).
- `dump_submission` is the post-submission boundary (`capture.rs:459-487`: "After submission `sub` has run"),
  and `capture.rs:449` repeats "Every submission has run"; the present dump runs after
  `present_ahead::settle_late(S_CAPTURE)` (`queue.rs:858-861`). `save_read_back` maps after the copy finished
  because "every submission is waited for" (`capture.rs:214`).
- No target in the chain is multisampled (`SampleDesc.Count` 1; `dump_targets` skips count > 1 at
  `capture.rs:446`), so no resolve is involved. The presented `f28` is captured by `CopyTextureRegion` into a
  readback buffer (`capture.rs:127-195`), the same mechanism that returns the nonzero 33x33 compute data.
- The only draw in the trace that targets `f29` is the YUV draw; no later draw targets it. A host
  `ClearRenderTargetView` is not logged by this build (`list.rs:1274` forwards it without a log), so the log
  cannot positively exclude a clear, but a clear before the YUV draw is harmless, and the `f29` dump after
  the YUV submission is already zero.

### 9. What is ruled out

1. **Never produced by the title** — ruled out. The title's own memory holds the movie image, nonzero and
   advancing (section 4).
2. **Produced but not uploaded or copied** — ruled out. The host copies after `s2047` have the same nonzero
   counts, maxima and FNV hashes as the title memory (section 4); the upload path is the same one the 33x33
   compute and the other f61 uploads use.
3. **Lost in resource or view translation** — ruled out for the descriptors on this chain. The trace resolves
   `s0+8/16/24` to the same `mem` addresses as the title resources, with the right format (`f61`), dimensions,
   `words` and slot indices; the composite's `s0+8` is the 3840x2160 `f28` the blit targets, and the blit's
   `s0+8` is the `f29` the YUV pass targets. The plane slots print `stale` rather than `made`, but the printed
   resource is the right one and its host copy is nonzero, so the label is not a lost view. (The source/target
   identity of the two `f28`s is inferred from the pass and first-note order, not printed by the trace.)
4. **Present but not read by the shader** — not the failure mode. The shader is bound, the table slots resolve,
   the draw is recorded (`drawn`), the viewport/scissor cover the target, and the sampler is bound; the shader
   never executes because the PSO is a no-op. This is not a wrong coordinate or missing view.
5. **Read but not written to the render target** — **the observed category**, with the mechanism at pipeline
   compilation rather than at the read. The YUV target `f29` is zero immediately after its submission; the
   blit and composite targets are zero for the same reason.
6. **Written but lost in resolve, present or capture** — ruled out. The presented `f28` itself is zero, not a
   black copy of a written buffer; there is no MSAA resolve; the readback path is known-good (the 33x33
   target and the f61 host copies are nonzero); the presented PNG is the same black image as the target dumps.

### 10. Unresolved

- **Why Metal rejects these three modules.** D3DMetal prints only `Failed to compile stage in function` and
  `marking PSO(54/55/56) as no-op`; it does not name the stage, the function or the diagnostic. The three PSs
  share an `ImmediateSampler`, but the other source-DXBC pipelines also went through the same root-signature
  path without this error, so "static sampler" is a candidate, not a finding. The translated DXIL was not
  disassembled; the shader cache holds translated output but no per-stage compile log.
- **The release build.** The source-DXBC path used here is diagnostics-only and is opted in by
  `VICTORY_SHADER_SOURCES`. Without it, `create_graphics_slot_1c8` falls through to
  `create_graphics(null, native_desc)`, which reads the 0x68-byte native record as a PC `GraphicsHead`; its
  stage blobs are not DXBC containers (the two vertex shaders that do not translate, `7f99...` line 901 and
  `6586...` line 2630, are that fallback path; inferred). Those draws would likely be dropped for lack of a host pipeline rather than no-op'd. The release
  binary was not run (it is preserved), so the release mechanism is **inferred, not observed**; whether the
  release build reaches the same three PSOs at all is unresolved.
- **The 33x33 `f10` compute target.** It is nonzero (`p50=0.25`, `p99=1.0`) at both sampled frames, proving
  host compute writes and readback work, but no connection to the movie path, the `f29`/`f28` chain or the
  composite was found. The YUV PS reads a separate 1x1 `f28` (`s0+32`), not this 33x33 target.
- **The frame-900 host dumps of the planes.** The `title content` probes fired at frame 900, but the planes
  were not in submission 3613's dump list, so no frame-900 `read texture` hashes exist. The frame-512 equality
  is the upload proof; the frame-900 host texture is at worst the frame-512 content (nonzero), so this does not
  weaken the classification.
- **The exact composite source/target mapping.** The composite's target is observed as `0x49e24e0` from the
  first-note order; its source `0x5808d820` is inferred from the blit -> composite order. The presented buffer
  is the other swapchain `f28` (`0x49e2410`); both are zero. The trace prints only `f28`, so the source
  identity remains inferred.
- **Other draws of the frame.** The trace lists six draws (cap 24); the movie passes are all present. Other
  draws outside the traced window are not characterized; the indexed draw is dropped for lack of a host
  pipeline, and the `dfaf`/clear outputs are zero, so the black frame is not solely a movie-overlay failure.

### 11. Classification

**Category (5): the data is present and read, but the render target is not written.** The first absent pixels
are the 3840x2160 `f29` after the YUV pass; the write is absent because the pipeline is a D3DMetal no-op PSO.
At the frame level the presented buffer is never written by the composite, so the screen is black even before
the movie path is reached.

| claim | label |
|-------|-------|
| title planes nonzero and advancing | observed |
| host copies byte-equal to title memory at frame 512 | observed |
| three planes are the ones the YUV PS binds | observed |
| `f29`/`f28`/presented targets all zero after their submissions | observed |
| 33x33 compute target nonzero | observed |
| three PSOs 54/55/56 marked no-op | observed |
| the composite is the only draw that first-noted a swapchain `f28` | observed (first-note order) |
| the three failed PSOs are the movie pipelines | inferred from time/count/shaders (the PSO number mapping is inferred from creation order) |
| D3DMetal returns success for a no-op and Victory logs it as created | statically established (`host.rs:1152-1166`, `pipeline.rs:313`) |
| upload path copies title memory | statically established (`draw.rs:2861`, `texture.rs:525`) |
| dumps are post-completion | statically established (`capture.rs:214`, `capture.rs:449-459`, `queue.rs:858-861`) |
| composite source is the blit's `f28` | inferred (pass/note order) |
| release-build behaviour | unresolved (inferred from the fall-through; not run) |
| Metal rejection cause | unresolved |

### 12. Reproduction

```
sh /tmp/run-td38.sh                  # one game session, 240 s watchdog; log /tmp/td38.log
python3 /tmp/an38.py                 # counts and the lines quoted here (hardcodes /tmp/td38.log)
/tmp/hb3/target/release/hb3 /tmp/shaders-rpf/sources/*.dxbc | grep -E '^(a78d088f|3bfe730f|f9bf13c6|0602c238|f7f331c8|80cb958c)'
md5 -q RESEARCH.md; wc -l RESEARCH.md
```

The release binary, the package root and its symlinks, and every earlier log, capture and research section
were left untouched; no Git command was run. The 5073-line preceding text was not edited.

### 13. Next experiment

No further experiment is required for the classification: the content chain is proven up to the host textures
and the loss is pinned to the no-op PSOs. If the question becomes *why* Metal rejects them, the next bounded
step is to capture D3DMetal's per-stage compiler output for one of the three modules (the current log has only
the two generic lines) or to disassemble the translated DXIL; that is a new question, not a missing observation
for this one.

## 15.39 Why D3DMetal rejects the movie-pass shaders: stripped native DXIL, the vertex stage-in, Wine Mono, and the 14:44 reset

This section answers the question left open by 15.38: why the three movie graphics pipelines become D3DMetal
no-op PSOs even though CreateGraphicsPipelineState returns success. It continues the investigation at the point
where the 14:44 machine reset interrupted it. The game was not launched again. Everything below is static
analysis, cache/database extraction, or standalone MetalIRConverter probes; the one new shader compile is a
local HLSL file, also standalone.

It also records the Wine Mono popup and the 14:44 reset, because both were raised as possible explanations for
the black screen. Neither is: the popup is an optional .NET/Mono prompt from a stray Wine prefix, and the reset
was a user-forced power reset. The direct blocker remains the movie-pass pixels, and 15.38's zero host outputs
are untouched by this section.

### 15.39.1 What was recovered and what was already true

The 15.38 facts used here without re-deriving them:

- The title produces nonzero, advancing YUV planes; the host copy is byte-equal; the YUV target f29, the
  blit/composite target f28, and the swapchain buffers are zero.
- The three movie source pairs are unique and are the only new graphics pipelines with vertex inputs in the
  run:

  | pass | vertex source | pixel source |
  |------|---------------|--------------|
  | YUV | f6f59643ed9329441adc8cf5565bd4b9.dxbc | de0f683b503d32eef4c753b926ca3b3a.dxbc |
  | blit | a89eea3aedbd64bb196b084b0c452779.dxbc | 5e9d9dbb4736554c13f6d6e9a6e8444c.dxbc |
  | composite | 04cf10b425938ecca5b19f2ae14592ab.dxbc | b2e813c0805d55cf8c1656ea3e1a1f52.dxbc |

- The runtime 16-hex hashes are BLAKE3 of the source container, first 8 bytes: YUV VS f7f331c8c5b3a0d8,
  YUV PS 3bfe730f7e24ee1a; blit VS 80cb958cde505e15, blit PS f9bf13c6c099ccec; composite VS 0602c2384acbb3b2,
  composite PS a78d088fa55aa495.
- The three source pairs, the three native PSO dumps, the six generic D3DMetal stderr lines, and the three
  host-pipeline successes form one window: native dumps at .365904, .373143, .376373; errors at .3846; host
  pipelines at .384742 (ms=14), .384783 (ms=6), .384903 (ms=3). D3DMetal's PSO numbers are 54/55/56; the
  per-number mapping follows the native creation order, not a printed number-to-source label.
- The three failing pixel shaders each use an ImmediateSampler (frame-900 trace: 3bfe s0+0, f9bf s7+0,
  a78d s2+0). 15.38 left open whether D3DMetal rejects the static-sampler lowering. It does not, as shown
  below; the sampler is not the failing stage.

The earlier native-PSO dump directory did not survive the reset: the state.bin and pipeline.bin files from the
07:29 run are no longer on disk, so the exact D3D12 input-layout subobject and the exact root-signature blob
could not be re-read from that run. The source and translated containers, the pack records, and the cache
HostShader fields survived and carry the evidence below.

### 15.39.2 The native source containers are stripped: a valid DXIL program header with a NOBC payload

The six movie source files from shaders.rpf entry 2 (the small SGD5 database, 3,086,891 B, 500 VS / 1,157 PS)
are native GFX10 containers. Their DXIL part has the normal Shader Model 6.6 program header but no LLVM
bitcode:

| source | stage | container | DXIL part | bitcode offset | bitcode size | bytes at payload |
|--------|-------|-----------|-----------|----------------|--------------|------------------|
| f6f59643... VS_Bink | VS | 1,452 B | 652 | 640 | 4 | 4e 4f 42 43 (NOBC) |
| de0f683b... PS_BinkNoAlpha | PS | 1,592 B | 848 | 836 | 4 | NOBC |
| a89eea3a... default_vs | VS | 1,580 B | 680 | 668 | 4 | NOBC |
| 5e9d9dbb... ps_srgb_write | PS | 1,596 B | 824 | 812 | 4 | NOBC |
| 04cf10b4... sga_dr_vs | VS | 1,712 B | 732 | 720 | 4 | NOBC |
| b2e813c0... default_ps_tex | PS | 1,588 B | 752 | 740 | 4 | NOBC |

The header fields are otherwise ordinary: program version 0x00060001 (kind 1 VS or kind 0 PS, SM 6.6), DXIL
magic at 0x08, DXIL version at 0x0C, bitcode offset at 0x10, bitcode size 4 at 0x14. The DXIL part is the
whole part (652-848 B). The native GFX10 program is in the container's XDAT/FSSM/zlib prefix, not in this
part; the same containers are what victory-shader reads to produce the host translation.

The four control sources extracted for comparison are stripped in exactly the same way:

| control source | stage | DXIL part | bitcode size | payload |
|----------------|-------|-----------|--------------|---------|
| 27e7873917... VS_TransformUnlit | VS | 516 | 4 | NOBC |
| 853a689c7c... VS_Bink | VS | 656 | 4 | NOBC |
| 9a3834561b... ps_linear_write | PS | 724 | 4 | NOBC |
| dfa41dd2aa... VS_Blit | VS | 740 | 4 | NOBC |

So stripped is not a movie-only property; it is the console database's normal form. The movie shaders are
distinguished by being the only new graphics PSOs with vertex inputs in this run, not by a different container
encoding. The working VS_TransformUnlit / VS_Blit / ps_linear_write pipelines were loaded from the host
pipeline cache (dfaf at .534758 and the later cached loads), so they do not exercise a fresh D3DMetal stage-in
in that window. The clear has no vertex input layout; the 33x33 work is a compute pipeline. The movie set is
therefore the run's only fresh graphics-with-inputs test, which is why three failures and three movie pipelines
coincide.

### 15.39.3 The translated DXIL in the shader cache is complete and valid

The host path does not use the stripped source as DXIL. shader_cache::host_shader translates the container and
stores the result in a VSH2 entry: VSH2, u32 stage, u32 DXIL length, the full translated DXBC container, then
the encoded HostShader fields. The full DXIL part inside that container is LLVM bitcode, starting 42 43 c0 de
(BC C0 DE), not NOBC. The two movie vertex translations used by the probes are:

| cache entry | stage | DXBC container | DXIL part | bitcode offset/size | signature |
|-------------|-------|----------------|-----------|---------------------|-----------|
| 38/d746b046... (duplicate bc/6937f30c...) | VS | 2,735 B | 2,100 | 16 / 2,076 | ISG POSITION 0x7, COLOR 0xf, TEXCOORD 0x3; OSG SV_Position, COLOR, TEXCOORD |
| dd/560b6074... | VS | 5,309 B | 4,492 | 16 / 4,468 | ISG POSITION 0x3, TEXCOORD 0xf, COLOR 0xf, SV_VertexID, SV_InstanceID; OSG SV_Position, COLOR, TEXCOORD |

38 is the blit/composite vertex translation (the two passes share it); dd is the YUV vertex translation. The
pixel translations in the same cache include 31/3b15... (no sampler), 63/78af... (one sampler), bb/c91a...
(one sampler, TEXCOORD 0xf plus TEXCOORD1/2), fb/d0b6... (no sampler), and e6/908ad0... (compute, not a movie
PS). The cache folder is 9ec49a57546e5d13; the other folder 4cdb9c452ce6c91e has no matching graphics
signatures. The cache key is BLAKE3(translation build + container), first 16 hex, not the source digest; the
32-hex filenames are stage digests, so matching a runtime 16-hex hash to a filename is not valid. The cache
entry was located by its DXBC signature and stage, not by name.

The VSH2 payload also gives the root-resource fields used by the host root signature. For the two movie vertex
translations the encoded fields are empty: 38 and dd have no root_cbvs, no root_srvs, no root_uavs, no
static_samplers, and only one user-data entry (index 8, slot 0, root type 2 = table, dword 0). The vertex
shaders do not declare a root CBV/SRV/UAV or an immediate sampler in the host form. The pixel translations
63/bb each carry one immediate sampler; 31/fb carry none. ImmediateSampler is therefore a pixel-shader
property in these translations, not a vertex property.

### 15.39.4 Standalone MetalIRConverter stage-in probes: the full translations pass every root-signature variant

The public MetalIRConverter API was driven from a small C probe linked against D3DMetal's bundled
libmetalirconverter.dylib (the framework's Resources directory, not Versions/A). The probe creates a compiler,
creates an IRObject from the DXBC container, compiles and links, takes the reflection, and calls
IRMetalLibSynthesizeStageInFunction. The stage-in input layout is the pack's movie layout: POSITION index 0,
format 6 (R32G32B32_FLOAT), slot 0, offset 0; COLOR index 0, format 28 (R8G8B8A8_UNORM), slot 0, offset 12;
TEXCOORD index 0, format 16 (R32G32_FLOAT), slot 0, offset 16; stride 24, per-instance false. This is exactly
the layout in the three pack records (15.39.6). pc_format maps 6, 28, and 16 to themselves, so the host's
format mapping does not change it.

Results on the complete translated containers:

| probe | root signature | synthesize(public) | result |
|-------|----------------|--------------------|--------|
| stagein cache_38.dxbc | no root signature | 1 | success |
| stagein cache_dd.dxbc | no root signature | 1 | success |
| stagein_json cache_38.dxbc sampler | one 32-bit constant b0, one static sampler s0, visibility All | 1 | success |
| stagein_json cache_dd.dxbc sampler | same | 1 | success |
| stagein_json_cbv cache_38.dxbc cbv | root CBV b0 + 32-bit constant b0 + static sampler s0 | 1 | success |
| stagein_json_dt cache_38.dxbc dt | descriptor table (SRV t0) + 32-bit constant b0 + static sampler s0 | 1 | success |
| stagein_json_sreg cache_38.dxbc s2 | static sampler s2, visibility Pixel, plus constant b0 | 1 | success |
| stagein_json_sreg cache_38.dxbc s7 | static sampler s7, visibility Pixel, plus constant b0 | 1 | success |
| stagein_json_sreg cache_dd.dxbc s2 / s7 | as above | 1 | success |
| stagein_cmb cache_38.dxbc cmb | CBV b0 + constant b0 + static sampler s0, flags 0x301 | 1 | success |
| stagein_cmb cache_dd.dxbc cmb | same | 1 | success |

The 0x301 flags are the host's three flags: ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT (1) |
CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED (0x100) | SAMPLER_HEAP_DIRECTLY_INDEXED (0x200). The public JSON descriptor
creator crashes when more than one of those flags is present in the JSON (each flag alone works; any pair or
all three segfaults). The probe therefore creates the descriptor with one flag and sets the descriptor's flags
word (offset 0x28, dword 10) to 0x301 before IRRootSignatureCreateFromDescriptor. That path succeeds, so the
combination itself is accepted by the root-signature object; the JSON parser's multi-flag crash is a
standalone-parser limitation, not the pipeline failure. ImmediateSampler at s0, s2, and s7, with pixel or all
visibility, and the heap-indexed flags are all compatible with stage-in synthesis on the full movie vertex
translations.

A valid no-input vertex shader was also compiled with dxc (noinput.dxil, a VS with SV_VertexID and a
SV_Position output, no input elements) and run through the same stage-in probe with the movie layout. It
synthesized successfully. A valid module whose inputs do not match the layout is therefore tolerated: the
stage-in compiler ignores unmatched layout elements. That rules out "the layout has elements the shader does
not declare" as a sufficient cause and leaves the validity of the shader module itself as the distinguishing
property.

The stripped source containers do not compile in the same probe. Passing the whole source container produces a
segmentation fault (exit 139) in IRObjectCreateFromDXIL/compile; passing the 4-byte NOBC payload or the raw
extracted full bitcode produces IRErrorGetCode = 14 with IRErrorGetPayload = "Unrecognized DXIL program
header". The public probe requires a complete DXBC container; the NOBC 4-byte payload is not a module. The
exact D3DMetal runtime IRError was not captured, because the game's os_log path that prints
IRErrorGetCode/IRErrorGetPayload is compiled out; the public code 14 is the closest compiler diagnostic
available for the stripped form. The public failure mode is at IRObjectCreateFromDXIL, before a reflection or a
stage-in function exists. D3DMetal's internal path has the same input and the same absent bitcode; its generic
line 972 message is consistent with that state.

### 15.39.5 The static failure path is the vertex stage-in (line 972)

Disassembly of D3DMetal's CompileGraphicsPipelineStages gives the message sites:

| stage | line | address / path |
|-------|------|----------------|
| fragment | 885 (0x375) | pixel compile failure message |
| mesh | 897 | mesh compile failure message |
| object | 907 | object compile failure message |
| hull | 918 | hull compile failure message |
| domain | 927 | domain compile failure message |
| vertex | 961 | vertex compile failure message |
| generic stage-in | 972 (0x3CC) | Failed to compile stage in function |
| stream-out | 984 | stream-out failure message |

The observed movie path reaches line 972, not 961: D3DMStageCache::CompileVertex (0x98bbd) returns a non-null
result, then D3DMStageCache::CompileStageIn(IRShaderReflection const&, D3DMInputLayoutDesc const&) (0x98bed)
returns null and the conditional jump at 0x98bed goes to 0x98d10, the line-972 block. The failing object is the
stage-in function, not the vertex body and not the fragment body. CompileAndLinkStage (0x972be) calls
IRObjectCreateFromDXIL, IRRootSignatureCreateFromABLayout, and IRCompilerAllocCompileAndLink(..., &IRError) at
0x97338; when the result is null, the generic stderr line is printed and the IRError is destroyed. With the
os_log path enabled the code would print IRErrorGetCode/IRErrorGetPayload; the shipped path is disabled, so
the run has only the generic line.

The code has a separate fragment message at line 885. The run's six generic stderr lines are consistent with
both messages for each of the three pipelines (fragment and stage-in), but the log does not label which is
which. What is proven is the stage-in path above; the fragment failure is the expected companion for the
stripped pixel containers and is the reason the line-885 message is included in the table. The stage-in
failure alone is enough to make the PSO a no-op.

### 15.39.6 PSO mapping: the three native PSOs, the three host pipelines, and the pack records

The three movie pairs, the native dumps, the errors, and the host pipelines line up as follows. Times are
seconds past 07:29; the native dump times are from 15.38, the host times from the same run.

| pass | native PSO dump | source VS/PS | host pipeline | D3DMetal PSO | pack record | pack key / shader / pipeline |
|------|-----------------|--------------|---------------|--------------|-------------|-------------------------------|
| composite | .365904 | 04cf / b2e8 | .384742, ms=14 | 54 | rec 8894 | 50112ddf15c24986 / dfdef2ca175645d2 / 0a8391dbc460a9c5 |
| YUV | .373143 | f6f5 / de0f | .384783, ms=6 | 55 | rec 8896 | 5d25bc7ba87af728 / d81f7b63d7cc994e / 65207ba44f603efb |
| blit | .376373 | a89e / 5e9d | .384903, ms=3 | 56 | rec 8900 | 757ae080115167ab / 5622cd44e59138d0 / a5789751e1705f67 |

The pack records are identical in input layout: POSITION index 0 format 6 slot 0 offset 0 class 0 step 0;
COLOR index 0 format 28 slot 0 offset 12; TEXCOORD index 0 format 16 slot 0 offset 16; stride 24. Their targets
are [28,0,...]; depth/topology are (0,1,19) for composite, (0,1,3) for YUV, and (20,1,3) for blit. The mapping
of D3DMetal PSO numbers to passes is by the unique source pair and creation order: there are exactly three
failing movie pipelines, exactly three native dumps, and exactly three host successes in the window, and each
pair appears once. The number-to-pass assignment was not printed by D3DMetal; it is an inference from order,
and should be treated as such if a future capture can print the PSO number next to the source hash.

The runtime has two paths. The native PSO/source path is built from the game's SGD5 containers and is the path
whose source is stripped. The host path builds a PSO from the translated DXIL in the cache (host.rs's
code_of("vertex")/code_of("pixel") and the root signature from the HostShader fields). The host pipelines at
.3847 are the translated path; their creation logs are the host pipeline success lines at host.rs:1160-1166.
The three generic errors are at .3846, after the native dumps and before those host successes. The native path
is therefore the failing path on this timeline reading, and the translated path is the successful one. This also explains why the source
database can be stripped and the host can still translate: the host reads the native GFX10 code in the
container's prefix, not the NOBC DXIL part. It does not prove that every draw uses the host PSO; that is 15.38's
binding/count evidence, not this section's. The important distinction is that a failure in the native path is
not by itself a failure of the host translated path.

The ImmediateSampler evidence now has a stage: the three failing pixel shaders use it, but the failing function
is the vertex stage-in. The vertex shaders' HostShader fields have no immediate samplers and no root
parameters; the full translated vertex shaders synthesize stage-in successfully with static samplers at s0,
s2, and s7, with pixel visibility, with a descriptor table, with a root CBV, and with the host's heap flags.
The pixel stage is compiled before the vertex stage-in; if the pixel ImmediateSampler lowering were the reported
line-972 failure, the failure would have been at line 885, not line 972. ImmediateSampler is therefore not
responsible for the observed line-972 rejection. It may still matter to a separate pixel failure, but the
stripped pixel containers are the more direct explanation for a line-885 failure.

### 15.39.7 YUV, blit, and composite share the stripped-source cause

All three passes share the same defect: every source container in the pair is a native GFX10 container whose
DXIL part is a header plus NOBC. The vertex side fails at stage-in because there is no valid DXIL module to
reflect; the pixel side has the same absent bitcode. The three pixel/vertex pairs differ in signatures and
sampler registers, but not in the property that matters here. The full translated vertex shaders for the shared
blit/composite VS (38) and the YUV VS (dd) pass the same stage-in probe; the shared source pairs are the only
unique thing the three native PSOs have in common. The YUV pipeline is not special: it is the first of the
three, and its source pair f6f5/de0f is stripped like the other two.

The three host pipelines are not the same object as the three native PSOs. The host pipelines use the full
translations and succeed; the native PSOs use the stripped sources and fail. The zero f29/f28/swapchain
outputs are still a host-path pixel question, not a consequence of the native no-op alone. 15.38's direct
blocker (the movie pixels are never written) is unchanged; this section explains the parallel native-path
rejection, not the host-path zero.

### 15.39.8 Wine Mono: a stray prefix's optional prompt, not a VIctory or game dependency

The popup was investigated without installing Mono, deleting a prefix, or changing a runtime setting.

What is on disk:

| location | evidence |
|----------|----------|
| ~/.wine | created Dec 5 14:35; drive_c/windows/system32/mscoree.dll 1,450,009 B, also 14:35; no drive_c/windows/mono directory |
| target/wineprefix-play (game prefix) | drive_c/windows/system32/mscoree.dll 1,450,009 B, Dec 2 14:56; no mono directory |
| target/wine-cx | no *mono* path found |
| run scripts | tools/macos/victory.sh:52 and replay.sh:62 set WINEDLLOVERRIDES="mscoree,mshtml=;winedbg.exe=d;d3d12,d3d12core,dxgi=b"; f16-host-probe.sh:44, mesh-probe.sh:36, test-wine.sh:38 do the same for their probes |
| play-main-mac.sh | sets the play switches and execs victory.sh run ..., so the game run inherits the mscoree disable |
| game executable | 115 MB PE32+ x86-64; no mscoree/mscorlib imports |
| diagnostic victory.exe | no mscoree import; only a Rust mono_target symbol name |
| game prefix Mono runtime | none installed; only Wine's builtin mscoree.dll |

mscoree.dll at 1,450,009 B is Wine's builtin stub, not a Mono runtime. A Wine Mono install would add a
drive_c/windows/mono tree and a real mscoree.dll; neither prefix has one. The popup is the standard Wine Mono
installer prompt: an optional .NET/Mono support package for applications that import mscoree. The game's
executable and the diagnostic helper do not import it, and the game run disables mscoree through
WINEDLLOVERRIDES. VIctory's own binaries do not need Mono; the only mono string in the helper is a Rust symbol,
not a PE import.

The ~/.wine prefix was created at 14:35 by the earlier stray wine cmd/wineboot that ran with an unset
WINEPREFIX. That is the only prefix with a fresh mscoree.dll timestamp matching the popup window, and it is not
the game prefix. The popup therefore belongs to a stray Wine invocation, not to the 07:29 GTA VI session. The
07:29 session predates the 14:35 prefix by about seven hours; the popup cannot have affected the
movie-pipeline compilation or the session's initialization. If the prompt reappears, the useful next step is to
identify the Wine process and its WINEPREFIX (for example with ps and the process environment), not to install
Mono. No installation, prefix deletion, or popup suppression was done.

### 15.39.9 The 14:44 reset: a forced power reset, not a kernel panic

/Library/Logs/DiagnosticReports/ResetCounter-2026-12-05-144447.diag records:

    Reset count: 0
    Boot failure count: 1
    Boot faults: btn_rst,finger_reset force_off
    Boot stage: 0x40

There is no .panic report for the window. btn_rst and finger_reset force_off describe a user-forced power
reset; Boot stage: 0x40 is the boot stage at the next start. This is not a kernel panic and not a GPU-driver
panic record. The reset happened during the 14:44 standalone constructor-probe run, but the diagnostic does not
attribute it to a process, and the probe's user-space crash would not by itself produce this record. The
honest statement is: the reset was forced, the cause of the hang that prompted it is not in the log, and the
Mono popup (a separate stray prefix at 14:35) is not implicated. No game relaunch is recommended until the
machine is stable and the probe is rerun under a controlled, low-memory diagnostic harness.

### 15.39.10 What is proven, what is inferred, and the next step

Proven by static analysis or standalone probes:

1. The six movie source containers are valid DXBC containers with a DXIL part that contains a 4-byte NOBC
   payload, not LLVM bitcode. The same is true of the four control sources; the movie set is distinguished by
   being the run's only fresh graphics pipeline with vertex inputs.
2. The translated DXIL in the cache is complete LLVM bitcode and compiles. The full translated YUV and shared
   blit/composite vertex shaders synthesize a stage-in function with the pack's exact layout and with every
   root-signature shape tested: no root signature, static sampler s0/s2/s7, pixel/all visibility, root CBV,
   descriptor table, and the host's three root-signature flags. A valid no-input vertex shader also
   synthesizes, so a layout/shader input mismatch alone is not the failure.
3. The D3DMetal static path reaches line 972 because CompileVertex succeeds and CompileStageIn returns null.
   The failing object is the vertex stage-in function, not the vertex body and not the fragment body. The
   fragment message is line 885; the stage-in message is line 972.
4. ImmediateSampler is not the cause of the line-972 failure. The failing stage is the vertex stage-in; the
   movie vertex translations carry no immediate samplers or root parameters; the pixel stage is compiled
   earlier; and the full vertex translations pass with static samplers at the three traced registers. The
   pixel ImmediateSampler may be relevant to a separate pixel-compile failure, but it is not the reported
   stage-in rejection.
5. The three movie passes share the stripped-source property. YUV is not special; the blit/composite pair
   shares the 38 vertex translation, and YUV's dd translation passes the same probes.
6. The Wine Mono popup is an optional installer prompt from the stray ~/.wine prefix created at 14:35, not
   from the game prefix. Neither VIctory nor the game imports mscoree; the game run disables it; no Mono
   runtime is installed. The popup did not affect the 07:29 session.
7. The 14:44 reset was a forced power reset (btn_rst,finger_reset force_off), with no kernel panic. It cannot
   be attributed to the Mono popup, and the D3DMetal failure is not a crash cause.

Inferred, not proven by a runtime capture:

- The native PSO/source path is the one whose three compilations produced the six generic lines; the host
  translated path is the one that succeeded at .3847. The evidence is the timeline, the source stripping, the
  host success logs, and the full-translation probes. The exact pointer handed to D3DMetal was not captured,
  and the native-PSO state.bin dumps from the run are gone.
- The line-972 IRError code/payload at runtime. The static path and the public code-14 result identify the
  stripped module as the input that cannot compile; the shipped D3DMetal path destroys the IRError without
  printing it.
- The exact six-line grouping (fragment + stage-in per pipeline). The code has both messages; the log text is
  identical and unlabeled.
- The exact D3D12 input-layout subobject and root-signature blob from the native PSO. The pack layout and the
  cache HostShader fields are the best surviving equivalents; the pack layout is the one used by the host path
  and is the one the probes exercise.
- The three host pipelines are not the native no-op PSOs. The timeline and the two-path construction say so; a
  runtime PSO-number-to-source label would settle it.

The next bounded step, if the exact answer is still required, is a diagnostics-only capture of
D3DMStageCache::CompileStageIn's inputs and of IRErrorGetCode/IRErrorGetPayload, not another broad game run. The
least invasive version is a standalone reconstruction of the exact host root signature and input layout from
the surviving pack/cache fields, using the public MetalIRConverter with the descriptor's flags word patched to
0x301 (the parser's multi-flag crash is avoided that way). If that still synthesizes, the remaining difference
is the exact D3DMetal ABLayout conversion or the exact native input layout, and the targeted hook is justified.
Do not install Mono, change a prefix, or suppress the popup to pursue this; none of those is on the shader path.
Do not relaunch the game until the machine is stable and the probe is run under the controlled harness.

### 15.39.11 Commands, artifacts, and environment

The standalone probe was built and run as follows (paths are the mission's absolute paths):

    cd /tmp/d3dm39
    arch -x86_64 ./stagein cache_38.dxbc
    arch -x86_64 ./stagein_json cache_38.dxbc sampler
    arch -x86_64 ./stagein_json_cbv cache_38.dxbc cbv
    arch -x86_64 ./stagein_json_dt cache_38.dxbc dt
    arch -x86_64 ./stagein_json_sreg cache_38.dxbc s2
    arch -x86_64 ./stagein_json_sreg cache_38.dxbc s7
    arch -x86_64 ./stagein_cmb cache_38.dxbc cmb
    arch -x86_64 ./stagein_json cache_dd.dxbc sampler
    python3 dxilinfo.py sources/f6f59643ed9329441adc8cf5565bd4b9.dxbc
    python3 /tmp/d3dm39/parse_hostshader.py

The compile of the no-input control:

    DXC_LIB=/Users/apple/Documents/VIctory-macOS-halfwave50-main-mac/target/wine-cx/lib/external/D3DMetal.framework/Versions/A/Resources/libdxcompiler.dylib
    arch -x86_64 /Users/apple/Documents/VIctory-macOS-halfwave50-main-mac/target/dxc-d3dmetal -T vs_6_6 -E main -Fo /tmp/d3dm39/noinput.dxil /tmp/d3dm39/noinput.hlsl

Artifacts under /tmp/d3dm39 (diagnostics only; none are release inputs):

- sources/*.dxbc: the six stripped movie containers; control_sources/*.dxbc: the four controls.
- cache_38.dxbc (2,735 B), cache_dd.dxbc (5,309 B): the full translated vertex containers extracted from the
  VSH2 entries.
- trivial.dxil (3,468 B), noinput.dxil (2,696 B): local valid controls.
- stagein, stagein_json, stagein_json_cbv, stagein_json_dt, stagein_json_sreg, stagein_cmb, stagein_json_f1..f3,
  stagein_json_f12/f13/f23, stagein_desc: the probes.
- stagein_json.c, stagein_json_cbv.c, stagein_json_dt.c, stagein_json_sreg.c, stagein_cmb.c: probe sources;
  parse_hostshader.py: the cache HostShader field parser.
- pipeline.pack (275,540,780 B), tables.bin (20,480 B), keys.bin (95,480 B): the RPF9 pipeline pack and its
  tables/keys.
- /Users/apple/Documents/VIctory-macOS-halfwave50-main-mac/target/wineprefix-play/drive_c/users/crossover/AppData/Local/victory/cache/shaders/9ec49a57546e5d13/38/d746b046...
  and .../dd/560b6074...: the source cache entries.

RESEARCH.md was 5,435 lines with md5 30b24efaab415fdf673a1910ab083cfd before this append. The prefixes retain
their hashes: 4,507 lines e3c423a887ada1c88a7cd7c24c18d876; 4,725 lines 0f5b9c7fc55b1f7425e7f7ecc2bff424;
5,073 lines 3a4c6e64441f8960061870429d2c2fe4. The append changes only the file's tail. The release binary, the
package root and its symlinks, ~/Documents/Data, /tmp/gta-root, the Napoleon checkout, Scripts/toolcheck.sh,
victory-device.rs.orig, and pipeline.rs.bak2 were not edited; no prefix or Mono change was made; no capture, log,
backup, or build artifact was deleted; no Git command was run. The only new files are the diagnostics under
/tmp/d3dm39 and the probes' generated sources. The game was not relaunched.

### 15.40 Capture the actual Stage-In failure

#### 15.40.1 Audit, scope, and machine state

The audit was run at 2026-12-05 16:32 IST (2026-12-05T11:02:22Z). The host had been up 1:48;
load averages were 4.47 / 2.76 / 2.25; `/` had 20 GiB available of 460 GiB; `vm_stat` reported
182,711 free 16 KiB pages. RESEARCH.md was 5,830 lines and md5 `8c2a257d9bfbb9727788283a4c215a5e`
before this append. The three preserved prefix hashes were rechecked, not assumed: lines 1-4,507 md5
`e3c423a887ada1c88a7cd7c24c18d876`; lines 1-4,725 md5 `0f5b9c7fc55b1f7425e7f7ecc2bff424`; lines
1-5,073 md5 `3a4c6e64441f8960061870429d2c2fe4`. There was no `15.40` heading and no text after 15.39.

The original D3DMetal dylib was not modified. Its SHA-256 is
`1793762142986252eaefe154f333542e3577155a5c156456322ebf220072f203`. The game was not launched, no
Wine prefix or Mono component was changed, no shader or game executable was modified, and no Git
command was run. All new artifacts are diagnostics under `/tmp/d3dm39`; none is a release input.

Two probes from the error-capture attempts are still in the kernel's uninterruptible `U` state at
the time of this writing:

| pid | state | elapsed | command |
|---|---|---|---|
| 20373 | U | 09:31 | `./stagein_capture cache_38.dxbc p12 empty` |
| 20526 | U | 03:49 | `./stagein_trap cache_38.dxbc p12 noinput` |

`kill -9` has no effect on either process. They are not game processes and they are not writing to
RESEARCH.md or the prefix. I did not reboot the host and did not run more MetalIRConverter or GPU
probes after they appeared. The high load average and these two `U` processes are a machine-stability
blocker; the next GPU experiment should wait until they clear or the host is rebooted. The absence of
a kernel panic is not evidence that the probes are safe to repeat.

#### 15.40.2 The call path that 15.39 described incorrectly

15.39 treated the failing object as a separate native/source path and the successful object as a
separate host/translated path. That is not the code path. The title's native graphics-PSO creation
is intercepted at `crates/victory-gpu/src/pipeline.rs:1467`, `create_graphics_slot_1c8`:

```rust
let _ = dump_native_pso(desc.cast());
if let Some((shaders, state)) = native_pso_shaders(desc.cast()) {
    return hand_out(shaders, Some(Box::new(state)), &[], iid, out);
}
```

`native_pso_shaders` (`pipeline.rs:1247`) reads the title's six blobs and returns the source containers
plus `host::GraphicsState::native(&state_a, &state_b)` (`pipeline.rs:1305-1309`). `hand_out`
(`pipeline.rs:1008`) wraps that state in `make::Pending` (`pipeline.rs:1030`); `Pending::make`
(`pipeline/make.rs:94-98`) calls `HostPipeline::new(&self.shaders, self.graphics.as_deref())`.
`HostPipeline::new` calls `s.translated()?` for every stage (`pipeline/host.rs:696-698`), and
`Shader::translated()` performs the translation (`pipeline.rs:247-...`). D3DMetal therefore receives
the full translated DXIL, not the `NOBC` source container. The source strip matters to the translator,
which succeeds; it is not a valid explanation for the stage-in failure.

The invalid 15.39 inferences are:

- 15.39.3: the stripped source containers do not compile, therefore there is no module to reflect.
  The container is translated first; the failing D3DMetal call is made with the translated object.
- 15.39.7: the native path fails and the host translated path succeeds as different objects. The
  title's native creation is handed out as a host pipeline; the dumped native description and the
  host pipeline are the same intercepted creation, and the state blob is carried into `HostPipeline`.
- 15.39.6's timeline reading: the .3846 generic errors and the .3847 host-pipeline lines are not
  evidence of two independent paths. The input-layout defect below explains the stage-in rejection
  without assigning it to a native/source path.

This section does not revise 15.39's text. It records the correction here.

#### 15.40.3 The input-layout parser reads the 188-byte state blob as zero inputs

`GraphicsState::native` is at `pipeline/host.rs:162`. Its input-layout branch is:

```rust
let Some(count) = word(0x4c).filter(|n| *n <= 32) else { return state; };
let mut at = 0x50;
for _ in 0..count {
    let Some(len) = word(at).filter(|n| *n > 0 && *n <= 256) else { break; };
    let len = len as usize;
    let Some(name) = state_b.get(at + 4..at + 3 + len) else { break; };
    ...
    at += 4 + len.div_ceil(4) * 4;
    let (Some(format), Some(slot), Some(offset), Some(class), Some(step)) =
        (word(at), word(at + 4), word(at + 8), word(at + 12), word(at + 16)) else { break; };
    if crate::resource::element(format).is_none() || slot > 15 || offset > 0x1000 || class > 1 || step > 1 {
        break;
    }
    at += 20;
    state.inputs.push(D3D12_INPUT_ELEMENT_DESC {
        SemanticName: PCSTR(name.as_ptr().cast()),
        SemanticIndex: 0,
        ...
    });
}
```

This parser expects the semantic name to be padded to a four-byte boundary (`at += 4 +
len.div_ceil(4) * 4`), then five `u32`s: format, input slot, aligned byte offset, input-slot class,
and step rate. It hardcodes `SemanticIndex: 0` (`host.rs:330`).

The pack's own parser is different (`crates/victory-game/src/shaderpack.rs:158-181`):

```rust
let end = 0x4c + u32_at(m, 0x38)? as usize;
let count = u32_at(m, 0x4c)?;
let mut at = 0x50;
for _ in 0..count {
    let len = u32_at(m, at)? as usize;
    let name = m.get(at + 4..at + 4 + len)?;
    at += 4 + len;
    let f = |i: usize| u32_at(m, at + 4 * i);
    out.push(InputElement {
        semantic: text(name),
        index: f(0)?,
        format: f(1)?,
        slot: f(2)?,
        offset: f(3)?,
        class: f(4)?,
        step_rate: f(5)?,
    });
    at += 24;
}
(at == end && end <= m.len()).then_some(out)
```

The pack encoding is unpadded and has six `u32`s per element, including the semantic index. The
host encoding is padded and has five, with the semantic index hardcoded to zero. The two parsers
cannot both be right about the same bytes.

The three movie pack records 8894, 8896, and 8900 each contain a 388-byte `packet` blob and a 188-byte
`metadata` blob. The metadata blob is the `state_b` shape: `native_pso_shaders` reads `state_b` from
desc+0x18 with its size at desc+0x20 (`pipeline.rs:1306`), and the pack record's `metadata` is 188
bytes. The bytes at 0x4c are identical in all three records:

```
0x4c: 03 00 00 00              count = 3
0x50: 09 00 00 00              name length = 9
0x54: 50 4f 53 49 54 49 4f 4e 00   POSITION NUL
0x5d: 00 00 00 00              semantic index = 0
0x61: 06 00 00 00              format = 6
0x65: 00 00 00 00              input slot = 0
0x69: 00 00 00 00              aligned byte offset = 0
0x6d: 00 00 00 00              input-slot class = 0
0x71: 00 00 00 00              step rate = 0
0x75: 09 00 00 00              next name length = 9
```

The pack parser obtains exactly:

```
('POSITION', index 0, format 6,  slot 0, offset 0,  class 0, step 0)
('COLOR',    index 0, format 28, slot 0, offset 12, class 0, step 0)
('TEXCOORD', index 0, format 16, slot 0, offset 16, class 0, step 0)
at = 0xbc, end = 0xbc, metadata length = 188
```

The host parser reaches `at = 0x50 + 4 + ceil(9/4)*4 = 0x60`. At 0x60 it reads the word
`00 06 00 00` = `0x600` (1536) and calls `crate::resource::element(0x600)`. That function handles
the accepted DXGI ranges (`1..=4`, `5..=8`, `9..=22`, etc.) but not 1536, so it returns `None` at
`host.rs:318-324`. The parser breaks before `state.inputs.push`; `state.inputs` remains empty.
The failure is not a partially filled layout: it is exactly zero input elements.

`/tmp/d3dm39/native_layout_check.py` reproduces both parsers on the pack without a graphics device.
Its output for all three records is in `/tmp/d3dm39/native_layout_check.txt`; the pack parser reports
three elements and end 0xbc, while the host parser's first candidate is at 0x60 with words
`[1536, 0, 0, 0, 0]` and is rejected. The same bytes occur in all three records, so the defect is
not specific to YUV, blit, or composite.

#### 15.40.4 Where the empty layout is consumed

`HostPipeline::new` builds the D3D12 input-layout descriptor at `pipeline/host.rs:1107-1110`:

```rust
InputLayout: D3D12_INPUT_LAYOUT_DESC {
    pInputElementDescs: g.inputs.as_ptr(),
    NumElements: g.inputs.len() as u32,
},
```

With `g.inputs.len() == 0`, this is a zero-element input layout. The descriptor is passed to
`CreateGraphicsPipelineState` (`host.rs:1149`); the D3DMetal graphics-PSO path calls
`D3DMStageCache::CompileStageIn(IRShaderReflection const&, D3DMInputLayoutDesc const&)`. The
observed conditional at D3DMetal `0x98bed` returns null and jumps to the line-972 block
(`Failed to compile stage in function`) after `CompileVertex` at `0x98bbd` succeeded. Internally
`CompileStageIn` is at `0x9c380`; its lambda at `0x9dafc` calls `IRCreateStageInFunction` at
libmetalirconverter `0x9309d0`, which calls `DXIL2AIR::createStageInFunction` at `0xa309a0`.

Nothing in this chain depends on the source container being stripped. The translated shader is
already present at `HostPipeline::new`; the only changed input in the standalone reconstruction below
is the number of input elements.

#### 15.40.5 Standalone reconstruction: an empty layout is sufficient to fail

The public probe `stagein_exact` uses the full translated vertex containers from the cache,
`cache_38.dxbc` (2,735 B; blit/composite VS) and `cache_dd.dxbc` (5,309 B; YUV VS). It creates the
compiler, sets stage-in generation mode 1, installs a root signature, compiles and links the DXBC
container, obtains the reflection, creates a versioned `D3DMInputLayoutDesc`, and calls
`IRMetalLibSynthesizeStageInFunction`. The root-signature modes are the host-shaped ones from 15.39:
`p12` is a pixel-visible 12-dword 32-bit-constants parameter plus the pixel static sampler s0;
`v12p12` adds the matching vertex-visible 12-dword parameter. The flags dword is set to `0x301` after
JSON creation, as in the earlier probes.

The only variable changed here is the layout: `empty` sets `version = 1` and returns without filling
any element, so `numElements = 0`; `full` fills the three pack elements above.

| container | root signature | layout | synthesize(public) | exit |
|---|---|---|---|---|
| cache_38.dxbc | p12 | empty | 0 | 1 |
| cache_38.dxbc | p12 | full (3 elements) | 1 | 0 |
| cache_dd.dxbc | v12p12 | empty | 0 | 1 |
| cache_dd.dxbc | v12p12 | full (3 elements) | 1 | 0 |

Commands:

```
cd /tmp/d3dm39
arch -x86_64 ./stagein_exact cache_38.dxbc p12 empty
arch -x86_64 ./stagein_exact cache_38.dxbc p12 full
arch -x86_64 ./stagein_exact cache_dd.dxbc v12p12 empty
arch -x86_64 ./stagein_exact cache_dd.dxbc v12p12 full
```

This is a reproducible reconstruction of the failure condition: the same translated DXIL and the
same root signatures pass with three elements and fail with zero. It does not identify the text of
the internal `IRError`; it identifies the input that makes `CompileStageIn` return null. The
three-element layout is the pack layout; the zero-element layout is what the host parser produces
from the 188-byte metadata.

The earlier no-input control in 15.39.4 is not a counterexample. It was a valid VS that declares no
inputs, run with the full movie layout; stage-in ignored the unmatched layout elements and passed.
The present case is the opposite: a VS that declares inputs is run with no layout elements. The
public probe does not establish that every empty layout fails for every shader; it establishes that
empty layout fails for these two movie VS translations, which are the failing shaders.

#### 15.40.6 Why the actual IRError was not captured

The internal path destroys the error before any public accessor sees it. `IRCreateStageInFunction`
constructs a `std::unique_ptr<IRError>` on the stack and, on the error branch at
`0x930b58`-`0x930b68`, does:

```
930b58  mov 0x8(%rsp),%rbx
930b5d  test %rbx,%rbx
930b60  je 0x930b6b
930b62  mov (%rbx),%rax
930b65  mov %rbx,%rdi
930b68  call *0x8(%rax)
930b6b  test %rbx,%rbx
```

The virtual call is the deleting destructor of `IRErrorWithMessage`; the object is then gone. The
public `IRErrorGetCode` (`0x92fd50`), `IRErrorGetPayload` (`0x92fd60`), and `IRErrorDestroy`
(`0x92fd70`) are not on this path. No exported `ZTV18IRErrorWithMessage` was found by `nm`, so a
symbolic vtable interpose was not available.

Four capture routes were attempted:

1. Calling `DXIL2AIR::createStageInFunction` directly. The function is a member; its first argument
   is `this`, not the compiler settings. Passing `(char*)comp + 0x28` as the first argument made the
   settings look like `this` and produced `Fatal: Unsupported target OS` then `SIGABRT`. The probe
   was corrected to the public API and this route was not repeated.
2. An lldb batch breakpoint on `IRCreateStageInFunction`. lldb reported `Breakpoint 1: no locations
   (pending)` because the symbol lives in a dlopened dylib; the process stopped under the debugger
   and the batch did not return. It was killed. No `IRError` code or payload was printed.
3. A runtime patch of the error call site. A probe `mprotect`ed the dylib page and replaced the
   nine bytes at `0x930b62` with `mov %rbx,%rdi; call logger; nop`, intending to read the error and
   then let the original null test return. The process entered `U` before printing `patched`; it is
   pid 20373 and `kill -9` does not remove it. No payload.
4. A file-copy patch with a SIGTRAP handler. `/tmp/d3dm39/libcap.dylib` is a copy of the original
   (SHA-256 `a7ad9f515c853b8d421c6a7973314fa979299c2139542f3ed3e78bbcbea4bebc`); the first byte
   of `D0Ev` at file offset `0x92f470` was changed from `0x48` to `0xcc` (`int3`), and the copy was
   ad-hoc signed. The probe installs a `SIGTRAP` handler that reads `uc_mcontext->__ss.__rdi`, calls
   `IRErrorGetCode`/`IRErrorGetPayload`, and exits. The process entered `U` before any trap output;
   it is pid 20526 and `kill -9` does not remove it. No payload.

The precise missing information is therefore:

- the `IRErrorGetCode` value and `IRErrorGetPayload` string for the zero-element stage-in failure;
- a live dump of the title's desc+0x18 `state_b` (size and bytes) proving that it is byte-for-byte
  the pack record's 188-byte `metadata`, rather than a different 188-byte blob with the same count;
- the D3DMetal PSO number printed next to the failing creation, if a future capture can log it.

The pack identity is strongly supported but not proven by a live dump. The 188-byte metadata is the
only pipeline-shaped blob in the record; its 0x4c/0x50 layout, 0x38 end value, target/depth/topology
fields, and exact 188-byte length match the state_b the host parser consumes. A future run with
`VICTORY_DUMP_NATIVE_PSO` can compare `state_b.bin` to this metadata and close that gap without
guessing. No such dump exists for this run: the earlier dump directory did not survive the reset.

#### 15.40.7 Conclusion, confidence, and the next experiment

Completion status:

- A, actual failure captured with verified compiler error: not achieved. The internal error is
  destroyed before access, and all four capture routes failed without a payload.
- B, standalone reconstruction establishes the exact failure condition reproducibly: achieved. The
  full translated VS containers pass stage-in with the three-element layout and fail with zero
  elements; the host parser produces zero elements from the 188-byte metadata; `HostPipeline::new`
  passes zero elements to D3D12/D3DMetal.

The supported root-cause chain is:

1. The title's native graphics-PSO creation is intercepted and handed to a host pipeline with the
   native state (`create_graphics_slot_1c8` -> `native_pso_shaders` -> `hand_out` -> `Pending`).
2. `GraphicsState::native` parses the 188-byte `state_b` input layout with a padded five-word parser.
3. The pack encoding is unpadded six-word with a semantic index. The first record's name is 9 bytes;
   the parser lands at 0x60, reads 0x600 as the format, rejects it, and leaves `state.inputs` empty.
4. `HostPipeline::new` builds a zero-element `D3D12_INPUT_LAYOUT_DESC`.
5. D3DMetal `CompileStageIn` returns null; line 972 prints the generic stage-in failure. The
   translated vertex DXIL is valid, as the same containers pass with the three-element layout.

Confidence: high for steps 2-4 and for the standalone condition; medium-high for step 1's
byte-for-byte state identity because the live `state_b` dump is missing; the stage-in error text is
unknown and must not be invented.

The next experiment, not performed here, is a parser fix with a regression test, not another broad
probe matrix:

- Change the `GraphicsState::native` input-layout branch to consume the pack encoding: read the name
  length, read `len` bytes with no padding, read six `u32`s (semantic index, format, slot, offset,
  class, step), advance `4 + len + 24`, and stop at the declared end `0x4c + u32(0x38)`. Preserve
  `SemanticIndex` in the `D3D12_INPUT_ELEMENT_DESC` instead of hardcoding 0.
- Add a unit test from the 188-byte record 8896 metadata: assert three elements, names POSITION /
  COLOR / TEXCOORD, indices 0, formats 6 / 28 / 16, offsets 0 / 12 / 16, and `inputs.len() == 3`.
- Build and run the three movie pipelines only after the two `U` processes clear or the host is
  rebooted. Verify the host pipeline logs a non-empty input layout and no line-972 stage-in error.
- Capture `VICTORY_DUMP_NATIVE_PSO` in the same run and compare `state_b.bin` with the pack metadata.
- Keep the pixel-output investigation separate. A successfully created PSO does not prove the
  f29/f28/swapchain pixels are written; the zero-output trace remains its own experiment.

I am stopping at this point rather than guessing the `IRError` text or applying the parser fix without
a rebuild/test cycle.

#### 15.40.8 Evidence inventory and preservation

New diagnostics under `/tmp/d3dm39` (none is a release input):

- `stagein_capture.c` / `stagein_capture` (18,424 B): the `mprotect` call-site probe; pid 20373.
- `stagein_exact.c` / `stagein_trap` (22,864 B): the public-API probe with the SIGTRAP handler;
  pid 20526. `stagein_exact` was the original public probe; the source was edited for the trap
  build, so the old `stagein_exact` binary is the one that produced the empty/full table.
- `libcap.dylib`: the ad-hoc-signed copy with `int3` at `0x92f470`; SHA-256
  `a7ad9f515c853b8d421c6a7973314fa979299c2139542f3ed3e78bbcbea4bebc`.
- `native_layout_check.py` / `native_layout_check.txt`: the simulator and its output.
- `cache_38.dxbc` (2,735 B), `cache_dd.dxbc` (5,309 B), `pipeline.pack` (275,540,780 B), and the
  earlier probes and source containers listed in 15.39.

The original `libmetalirconverter.dylib` was not edited; only the `/tmp/d3dm39/libcap.dylib` copy
was patched. The prefix was not modified. No capture, log, backup, or build artifact was deleted.
RESEARCH.md was appended only; the prefix hashes above were rechecked after the append.
#### 15.40.9 Capture-attempt wording correction

Because a timed-out tool call discards its output, the two `U`-state paragraphs in 15.40.6 cannot
claim the processes entered `U` "before printing `patched`" or "before any trap output". The
accurate statement is: the calls timed out and returned no captured output; both processes were then
observed in `U`. The absence of a captured `IRError` payload is unchanged. This note is append-only
and does not alter 15.40.6's conclusion.
### 15.41 Repair the native input-layout parser

#### 15.41.1 Scope and result

The §15.40 stage-in reconstruction left one host-side defect: a movie pipeline whose native metadata contains a
valid three-element layout reached the host with an empty input layout, because the host parser assumed a
four-byte-padded semantic name, read five words instead of six, hard-coded `SemanticIndex: 0`, and silently
returned an empty layout on error. This section repairs that parser and validates it against the retail pack.

The parser is now a portable decoder, `crates/victory-gpu/src/pipeline/native_input.rs`, with explicit errors for
malformed data. `GraphicsState::native` publishes every decoded field into `D3D12_INPUT_ELEMENT_DESC`, and
`create_graphics_slot_1c8` turns a rejected layout into `E_INVALIDARG` instead of falling back to a pipeline with
no stage-in inputs. The movie layout now decodes as `POSITION` (format 6, slot 0, offset 0), `COLOR` (format 28,
slot 0, offset 12), and `TEXCOORD` (format 16, slot 0, offset 16), all with semantic index 0.

This establishes the parser fix and its tests. It does **not** establish that the movie renders, that pixel output
is nonzero, or that the main menu is reached in a new run. The machine was not stable enough for a controlled
game/GPU run, and none was attempted.

#### 15.41.2 The encoding and the old failure

The authoritative encoding is the one already documented by `crates/victory-game/src/shaderpack.rs`:

- an unpadded NUL-terminated semantic name;
- exactly six little-endian `u32` words: semantic index, DXGI format, input slot, byte offset, slot class, and
  instance step rate.

The layout header has its element count at `+0x4c`; the first element begins at `+0x50`; the declared layout
length at `+0x38` gives `end = 0x4c + u32_at(metadata, 0x38)`. The movie record's metadata is 188 bytes, declares
`0x70`, has count 3, and ends at `0xbc`. The old host parser aligned `POSITION\0` (9 bytes) to `0x60`, read
format `0x600`, rejected it, and returned `inputs = []`. That was not a valid empty layout; it was a malformed
read that silently became no vertex input.

A genuinely empty layout is distinct: count 0, declared size 4, end `0x50`, total length 80. The new decoder
accepts that exact shape and rejects a nonempty declared end with no elements.

#### 15.41.3 Implementation

`native_input.rs` (new, 524 lines, 18,348 bytes, SHA-256
`0b3bad6996cffb0373099b010fec7f75b27276588b41091fbf6e388287d16c1a`) is gated by
`#[cfg(any(all(windows, feature = "diagnostics"), test))]`. It defines `Element` with `semantic`, `index`,
`format`, `slot`, `offset`, `class`, and `step_rate`, and an `Error` enum with these rejection classes:
`TooShort`, `DeclaredEnd`, `TooManyElements`, `Truncated`, `SemanticEmpty`, `SemanticTooLong`,
`SemanticMissingNul`, `SemanticNotAscii`, `SemanticInteriorNul`, `InvalidFormat`, `SlotOutOfRange`,
`OffsetOutOfRange`, `ClassOutOfRange`, `StepRateOutOfRange`, and `TrailingBytes`.

The decoder checks the following before returning any element:

1. The blob is at least `0x50` bytes and the declared end is inside the blob and at least `0x50`.
2. The element count is at most 32 (D3D12's input-element limit).
3. Each semantic name is 1..=256 bytes, ASCII, terminated by NUL, has no interior NUL, and consumes exactly its
   unpadded length.
4. Each element has exactly six words inside the declared end.
5. The DXGI format is one the host knows (`resource::element(format)`).
6. Slot is at most 31, offset at most `0x1000`, class is 0 or 1, a per-vertex element has step rate 0, and a
   per-instance element may carry a nonzero step rate.
7. The final element ends exactly at the declared end; trailing bytes are rejected.

`GraphicsState::native` now returns `Result<Self, native_input::Error>`. It calls `decode(state_b)` first and
then fills `D3D12_INPUT_ELEMENT_DESC` with `SemanticIndex`, `Format`, `InputSlot`, `AlignedByteOffset`,
`InputSlotClass`, and `InstanceDataStepRate` from the decoded element. The graph is no longer the old
name-padding/five-word path.

One additional silent-zero path was fixed while reviewing the conversion: a missing or out-of-range render-target
count at `state_b[0x25]` used to `return Ok(state)` **after** decoding the layout but **before** copying its
inputs. It now keeps D3D12 defaults for the target state and still publishes the decoded inputs. A regression
test sets that byte to 9 and expects one input.

In `pipeline.rs`, `native_pso_shaders` returns `Option<(Vec<Arc<Shader>>, Result<host::GraphicsState,
native_input::Error>)>`. In `create_graphics_slot_1c8`, a recognized native metadata block with a rejected
layout logs `native pipeline input layout rejected`, returns `E_INVALIDARG`, and does not call the
null-state fallback. An empty-but-valid layout remains valid and creates a pipeline with zero input elements.

The declaration is `pub(crate) mod native_input` under
`#[cfg(any(all(windows, feature = "diagnostics"), test))]`. `committed` in `pipeline.rs` and `draw::State::trace`
are now diagnostics-only; all their call sites were already diagnostics-gated. These gates keep default release
builds free of the diagnostics-only parser and trace code.

Final line references: `native_input.rs` module declaration at `pipeline.rs:1668`; `GraphicsState::native` at
`host.rs:165`; `native_pso_shaders` at `pipeline.rs:1247`; rejected-layout return at `pipeline.rs:1486`; the
diagnostics-only `draw::State::trace` at `draw.rs:2013`.

#### 15.41.4 Tests and pack survey

The decoder has 14 tests: movie shape, unpadded-name alignment, nonzero semantic index, class/step preservation,
valid empty layout, malformed nonempty empty layout, invalid `0x600` format, slot/offset/class/step ranges,
truncation at every field, trailing bytes, malformed names, more than 32 elements, a real metadata blob, and a
whole-pack walk.

The optional evidence tests read only paths supplied through the environment; no retail bytes are embedded:

- `VICTORY_NATIVE_LAYOUT_BLOB=/tmp/d3dm39/movie_metadata_8896.bin` (188 bytes, SHA-256
  `466247ff7098957b4eba2f59cd3358d5f0320db7706e7c0a5add78253e63e649`).
- `VICTORY_NATIVE_PACK=/tmp/d3dm39/pipeline.pack` (275,540,780 bytes, SHA-256
  `cb596e0ef2e11eb972d2d41f0041ae9629d2cd4c019ff9ed619469a2f332772a`).

Results:

| command / environment | result |
|---|---|
| `cargo test -p victory-gpu --lib native_input` (native) | 14 passed, 0 failed |
| same with real blob and pack env | 14 passed, `decoded 25471 graphics layouts` |
| `tools/macos/test-wine.sh ... native_input` | 14 passed, same 25,471 count |
| `tools/macos/test-wine.sh ... native_layout_keeps_every_word_in_the_pc_description` | 1 passed |
| `cargo test --workspace --exclude xtask` | exit 0; GPU target 442 passed, 3 ignored |

The Windows host test is the direct `D3D12_INPUT_ELEMENT_DESC` mapping check: it builds a layout with semantic
index 2, format 16, slot 3, offset 24, class 1, and step rate 2, and asserts all of them reach the descriptor.
It also exercises the bad-target-count path. It ran under Wine without creating a GPU device.

The whole-pack walk is strong coverage of the encoding in practice: all 25,471 retail graphics layouts in this
pack decode exactly, including formats 16/28/30/6/10/2/24/41/17, slots 0/1/2/3/4/6/8, semantic indices 0/1/2,
and the names `COLOR`, `POSITION`, `TEXCOORD`, `NORMAL`, `TANGENT`, `BLENDWEIGHT`, and `BLENDINDICES`.

`cargo test --workspace` still fails only the pre-existing `xtask` asset-policy test, on six `.DS_Store` files:
`tools/.DS_Store`, `crates/.DS_Store`, and the repository-root `.DS_Store`, each reported once for file type and
once for NUL bytes. No source test failed. `cargo test --workspace --exclude xtask` passed.

#### 15.41.5 Consumers audited

- `crates/victory-game/src/shaderpack.rs` `Graphics::input_layout()` is the authoritative unpadded/six-word
  reader; it already matches the new decoder. It was not changed.
- `crates/victory-game/src/pipelines.rs` `stream()` writes the six fields into 32-byte descriptors and has no
  parser defect; it was not changed.
- `crates/victory-gpu/src/replay/pso.rs` handles the standard D3D12 stream input layout (kind 12), not the
  pack encoding; it was not changed.
- `crates/victory-shader/src/emit/host.rs` builds PC descriptors separately; it was not changed.
- `GraphicsState::read(kind = 12)` still preserves every standard D3D12 field; only the native metadata path
  changed.

No other pack or native-layout consumer required a change.

#### 15.41.6 Builds, integration, and limits

Final Windows builds (release, `x86_64-pc-windows-gnullvm`):

| build | size | SHA-256 |
|---|---|---|
| default | 97,418,752 B | `310f999c8b1f7be0b1ff5a272f157313648091c12f5dc8e7e12f36eba21bb8ae` |
| diagnostics | 101,955,072 B | `6381f0f0874851e2c65c177bb6f03644ffa038455365b858a5ddff770cb0f889` |

Both `cargo check --target x86_64-pc-windows-gnullvm -p victory-gpu` and the same check with
`--features diagnostics` exited 0. The diagnostics build has two pre-existing warnings (`crash.rs` /
`draw.rs` unused values and `STUB_DEVICE_QUERY`); the default build's final check was clean. Native and Windows
diagnostics Clippy runs exited 0 with only pre-existing warnings.

The current `target/x86_64-pc-windows-gnullvm/release/victory.exe` is the diagnostics build with SHA-256
`6381...`. The default build is preserved at `/tmp/d3dm39/victory-default-final.exe`; the diagnostics build is
also preserved at `/tmp/d3dm39/victory-diag-final.exe`.

The native parser is compiled only with `VICTORY_DIAGNOSTICS=1`. `tools/macos/victory.sh` builds the default
release unless that variable is set, so a default launch does not exercise this parser at all. This is a feature
boundary, not a parser behavior.

Napoleon was pointing at the older checkout `/Users/apple/Documents/VIctory-macOS-main`. The authoritative
checkout is `/Users/apple/Documents/VIctory-macOS-halfwave50-main-mac`; the old value was saved to
`/tmp/d3dm39/napoleon_path_before.txt` and the setting was changed to the newer path. The newer checkout's
`.victory-root`, `tools/macos/victory.sh`, `target/wine-cx/bin/wine`, D3DMetal framework, and `victory.exe` all
exist. Napoleon was not running when this was done, and no Napoleon process was launched afterward. Even with the
corrected path, Napoleon's launcher environment still needs `VICTORY_DIAGNOSTICS=1` for the new parser to be
present; the app does not set that variable itself. Making that automatic, or compiling this parser into the
default binary, is a separate integration decision and was not done here.

Source hashes after the final edits:

- `native_input.rs` `0b3bad6996cffb0373099b010fec7f75b27276588b41091fbf6e388287d16c1a`
- `host.rs` `f567c4691a371c010df8f809e472dd71bfb4c1728325934a9aac82b997e5601d` (63,070 B, 1,505 lines)
- `pipeline.rs` `7768da1ff20b27bb287484aa94452068cc3786207c46dc1df94309c0b6564934` (79,187 B)
- `draw.rs` `c88a88991f6e5fa02dfd7653f6786388f782b93636b68c180036816452b7acbd` (266,836 B)

The new `native_input.rs` passes a targeted `rustfmt --check` (exit 0). The edited `host.rs` was deliberately
kept in its existing style rather than format-rewritten. The repository-wide `cargo fmt --all -- --check` still
reports pre-existing formatting differences in unrelated files; it was not used to rewrite the tree.

#### 15.41.7 Machine state and what was not done

At 2026-12-05 17:52 IST (12:22 UTC) the host was at load averages `21.32 16.10 14.04`, uptime `3:07`,
`ReportCrash` PID 740 was at ~95% CPU for over three hours, `mds` and `mdworker_shared` were busy, free disk
was about 14 GiB, and no GPU/game/MetalIRConverter/D3DMetal process was launched. No `U`-state process was
observed in the final check.

Therefore:

- No new game run was made.
- No new movie capture, stage-in probe, or GPU pipeline creation was made.
- The old `/tmp/d3dm39` pack, metadata, shader sources, and binaries were left in place.
- The original D3DMetal dylib was not modified; only the existing `/tmp/d3dm39/libcap.dylib` copy remains
  patched.
- No game assets, executables, shaders, dumps, screenshots, or keys were added to the repository.

The parser conclusion therefore rests on the retail layout survey, the direct descriptor test under Wine, the
default/diagnostics builds, and the workspace regression suite, not on a new rendered frame.

#### 15.41.8 Next controlled experiment

Run only after the host is quiet (load below 5, `ReportCrash` and its crash loop gone, enough free disk, no `U`
processes). Use the diagnostics path and the preserved movie sources:

```sh
cd /Users/apple/Documents/VIctory-macOS-halfwave50-main-mac
VICTORY_DIAGNOSTICS=1 \
VICTORY_SHADER_SOURCES=/tmp/d3dm39/sources \
VICTORY_DUMP_NATIVE_PSO=/tmp/d3dm39/native-after \
VICTORY_LOG=victory_gpu=info \
tools/macos/victory.sh run --execute /Users/apple/Documents/Data/game_scarlett_master.exe
```

After the run, inspect the native dump for the movie PSO's `state_b.bin`: it should be the 188-byte metadata
blob with SHA-256 `466247ff7098957b4eba2f59cd3358d5f0320db7706e7c0a5add78253e63e649` (or a byte-identical
copy), the host creation should log no `native pipeline input layout rejected`, and the host layout should have
three elements with format 6/28/16 and offsets 0/12/16.

Only if the game creates and draws the movie pipeline without the old stage-in failure should the next question
be pixel output. The independent zero-pixel investigation in §15.40 remains separate; a successful PSO is not a
rendered movie, and nothing here should be described as reaching the main menu unless the actual menu is seen.

RESEARCH.md was 6,181 lines, md5 `b75934784e1724671d2931f6452ab62c`, immediately before this append; the
4507-line prefix was `e3c423a887ada1c88a7cd7c24c18d876`, the 4725-line prefix
`0f5b9c7fc55b1f7425e7f7ecc2bff424`, and the 5073-line prefix `3a4c6e64441f8960061870429d2c2fe4`. This section
is append-only and does not rewrite §15.39 or §15.40.

### 15.42 Put the native input-layout fix on the production path

#### 15.42.1 Scope and result

§15.41 repaired the native input-layout decoder but left it behind a diagnostics-only compilation gate. This section moves
that decoder and its caller into the ordinary Windows release, keeps the diagnostic dumps and verbose native logging
conditional, and then checks the result with both a diagnostics run (which can dump the metadata) and a production run
(which cannot). The production binary is no longer merely the diagnostics binary with logging switched off: the
corrected decoder is compiled into the default `x86_64-pc-windows-gnullvm` release, and `native_pso_shaders` calls it
before any title pointer is read.

The production run reached the movie-pipeline window and created graphics host pipelines there without
`native pipeline input layout rejected` and without any `Failed to compile stage in`/`CompileStageIn` failure. The
diagnostics run produced the same movie host-pipeline hashes, dumped the retail 188-byte movie metadata, and its
`pipeline.bin` for the catalogued 8896 movie record is byte-identical to
`/tmp/d3dm39/movie_metadata_8896.bin` (`466247ff7098957b4eba2f59cd3358d5f0320db7706e7c0a5add78253e63e649`).

This does **not** establish nonzero pixels, movie rendering, or the main menu. The diagnostics run still reports the
black frame (`frame=7 levels=[0,0,0,0,0,0,0]`), and the production run has no frame-capture output. Nothing in this
section should be read as a rendering or menu success.

#### 15.42.2 Production integration

The following changes are in the authoritative checkout
`/Users/apple/Documents/VIctory-macOS-halfwave50-main-mac`:

- `crates/victory-gpu/src/pipeline/native_input.rs` (524 lines, SHA-256
  `0b3bad6996cffb0373099b010fec7f75b27276588b41091fbf6e388287d16c1a`) remains the single decoder. Its module
  gate is now `#[cfg(any(windows, test))]` in `pipeline.rs`, not a diagnostics-only gate.
- `crates/victory-gpu/src/pipeline.rs` (2,106 lines, SHA-256
  `1df52a158e52f9d8f1073640047950b553ddce924c81fc9fad96627c35ad7766`):
  - `native_pso_shaders` is `#[cfg(windows)]` and is compiled in the default release; the `native graphics pipeline`
    log line and `dump_native_pso` remain `#[cfg(feature = "diagnostics")]`.
  - The source-directory lookup is performed before any title description pointer is dereferenced: without
    `VICTORY_SHADER_SOURCES`, `native_pso_shaders` returns `None` and the pre-existing fallback is used.
  - The production path validates `committed(desc, 0x68)`, the 388-byte state blob and each source pointer before
    reading them. A malformed layout is logged as `native pipeline input layout rejected` and returned as
    `E_INVALIDARG`; it is never converted into an empty input layout.
  - The native graphics branch is `#[cfg(windows)]`, not feature-gated, and the standard `read(kind=12)` input-layout
    path is untouched.
- `crates/victory-gpu/src/pipeline/host.rs` (1,539 lines, SHA-256
  `4d5223cfb6519c21ac58af0ac9968e131e9415269429fc70575acf8b658055bf`): `GraphicsState::native` is ungated
  production code. The Windows test `native_movie_layout_reaches_all_three_pc_descriptors` asserts that the real
  metadata becomes three `D3D12_INPUT_ELEMENT_DESC` records: `POSITION 0 6 0 0 0 0`, `COLOR 0 28 0 12 0 0`, and
  `TEXCOORD 0 16 0 16 0 0`.
- `crates/victory-gpu/src/pipeline/make.rs` is unchanged (SHA-256
  `51d655dcd99ba45b17266cbf7fb2444c52779158ea5876b9dabef4930b2fd424`).

The encoding is still the one documented by `crates/victory-game/src/shaderpack.rs`: an unpadded NUL-terminated
semantic name followed by six little-endian `u32` words (semantic index, DXGI format, slot, byte offset, class,
instance step rate). The count is at `+0x4c`; the first element is at `+0x50`; the declared length at `+0x38` gives
the end. The movie description declares `0x70`, has three elements, and ends at `0xbc`. The semantic at format 28 is
`COLOR` in the retail bytes; the earlier hand-written table that called it `TEXCOORD` was wrong.

#### 15.42.3 Tests and builds

The targeted Windows tests were run in both configurations and both passed:

- default: `16 passed; 0 failed`, `decoded 25471 graphics layouts`;
- diagnostics: `16 passed; 0 failed`, `decoded 25471 graphics layouts`.

The suite includes malformed-name/truncation/trailing-byte rejection, semantic index preservation, class and step-rate
preservation, the exact empty-layout shape, the retail metadata blob, every graphics layout in the pack, and the
three-descriptor host test. The two configurations therefore use the same decoder and produce the same three-element
layout; the diagnostics feature changes logging and dump behaviour, not the bytes handed to D3DMetal.

`cargo test --workspace --exclude xtask` completed successfully; the six excluded `xtask` failures are the known
`.DS_Store` asset-policy checks and do not involve these files. `cargo fmt --all -- --check` still reports many
pre-existing formatting differences; the changed native files were kept in their existing style, and the native
multiline state check was adjusted to the rustfmt-preferred single-line form. No whole-file reformat was performed.

Production release:

- `1fc24030ef2e2b797b83f802e9b15a6a4fae4b7beb19f9cb1651f6a5a95b0b75`, 97,069,568 bytes
  (`/tmp/d3dm42/victory-production-15.42-final.exe`);
- the later `victory.sh` launch relinked the same source to
  `ab5c8be52bdb245a6285ad406e4ab1312c24a583d603fcbca5d0081d8a623b1d`, also 97,069,568 bytes
  (`/tmp/d3dm42/victory-production-15.42-runtime.exe`, and the current target binary). The two production
  executables differ at the PE timestamp/debug level, not in the reviewed source; the production run used `ab5c`.

Diagnostics release:

- `f7d5cafa30cf4709f4bd87fbca35d878f0340c9f721e6222a133abb7f4dfa298`, 102,024,704 bytes
  (`/tmp/d3dm42/victory-diagnostics-15.42-final.exe`).

Guard strings in the production binary include `native pipeline input layout rejected`, `VICTORY_SHADER_SOURCES`, and
the native-state comment, and do **not** include `VICTORY_DUMP_NATIVE_PSO` or `native graphics pipeline description
dumped`. The diagnostics binary contains those diagnostic-only strings. The §15.41 binaries remain preserved at
`/tmp/d3dm39/victory-default-final.exe` (`310f999c...`, 97,418,752 bytes) and
`/tmp/d3dm39/victory-diag-final.exe` (`6381f0f8...`, 101,955,072 bytes).

#### 15.42.4 Diagnostics runtime: decoder proof and movie handoff

Fresh evidence directory: `/tmp/d3dm42/td42-diag-182449` (not an overwrite of the earlier run). The launch supplied
`VICTORY_SHADER_SOURCES=/tmp/d3dm39/sources`, `VICTORY_DIAGNOSTICS=1`, and the `gta-root` overlay; it ran from
12:55:16 to 18:27:30 local wall time and was stopped by a process-group SIGTERM after the harness parent timed out.
No game, Wine, or watchdog process remained after the stop.

The log contains 13,404 `native graphics pipeline` lines: 13,359 `ps_found=false`/`vs_found=false` and five
`ps_found=true`/`vs_found=true`. The five true calls are three unique movie pairs:

- composite: `ps=b2e813c0805d55cf8c1656ea3e1a1f52`, `vs=04cf10b425938ecca5b19f2ae14592ab`;
- YUV: `ps=de0f683b503d32eef4c753b926ca3b3a`, `vs=f6f59643ed9329441adc8cf5565bd4b9`;
- blit: `ps=5e9d9dbb4736554c13f6d6e9a6e8444c`, `vs=a89eea3aedbd64bb196b084b0c452779`, called three times.

All five calls returned sources, so none of the movie calls took the missing-source fallback. The source path was the
host path `/tmp/d3dm39/sources`; under this Wine invocation it resolved correctly, so a `Z:`-style rewrite was not
needed for this run.

The `native/pso-025/pipeline.bin` dump is the 188-byte retail metadata record with SHA-256
`466247ff7098957b4eba2f59cd3358d5f0320db7706e7c0a5add78253e63e649`. Its bytes at `0x4c` are count 3 and its
three descriptors are:

| semantic | semantic index | DXGI format | slot | offset | class | step |
|---|---:|---:|---:|---:|---:|---:|
| POSITION | 0 | 6 | 0 | 0 | 0 | 0 |
| COLOR | 0 | 28 | 0 | 12 | 0 | 0 |
| TEXCOORD | 0 | 16 | 0 | 16 | 0 | 0 |

There are 40 `native/pso-*` dump directories. `pso-025` is an exact metadata match; the decoded layout is also
independently covered by the host test. The movie window then produced successful graphics host pipelines
(for example `bbc8a9d9207f6dcf/82ba5eae46a856a4`, `6719e1bc1f82443a/a1f23b1756077215`,
`a59924ecd59ce5dd/a820d0c3bdb59905`, `5b78f46254d0a0f7/013b71326830b11b`, and
`b736c8ce7e508394/59488c88b69f7bc5`). The run has zero `native pipeline input layout rejected` lines and zero
`Failed to compile stage in` or `CompileStageIn` lines.

The three unique pairs all resolved and none was refused. The movie window has eight graphics host-pipeline success
lines, and every movie-pair handoff visible in the diagnostics log precedes the successes. A one-to-one D3DMetal PSO
number to source-pair mapping was not printed; the three-of-eight attribution is therefore an inference from the
source pairs and creation order, not a captured PSO-number map. What is directly observed is: all three pairs found
their sources, the metadata is the three-element retail layout, and no movie pipeline was rejected or failed stage-in.

The run did present frames (frame 1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048), but the only black-frame report
is `frame=7 levels=[0, 0, 0, 0, 0, 0, 0]`. No frame capture or pixel readback was performed after that report. The
persistent release-pipeline failures are separate: two startup vertex shaders fail to translate as `not a DXBC
container len=396 magic=1074124808`, and two compute shaders fail with `len=28 magic=1074122496`. These are not the
three movie pairs and do not change the PSO/layout result; they remain draw-drop candidates for the later pixel
investigation.

#### 15.42.5 Production runtime: the same path without diagnostics

Fresh evidence directory: `/tmp/d3dm42/td42-prod-1840`. The controlled command was:

```
env VICTORY_SHADER_SOURCES=/tmp/d3dm39/sources VICTORY_LOG=info \
  python3 /tmp/d3dm42/run_with_timeout.py /tmp/d3dm42/td42-prod-1840/run.log 90 \
  /bin/sh tools/macos/victory.sh run --execute /tmp/d3dm42/gta-root/game_scarlett_master.exe
```

`VICTORY_DIAGNOSTICS` was not set. `victory.sh` took its default production build, and the target binary has the
`ab5c8be5...` hash and no diagnostic dump strings. The watchdog stopped the process group after 90 seconds; all game,
Wine and watchdog processes were gone afterwards. A preliminary 75-second attempt
`/tmp/d3dm42/td42-prod-1839` spent most of its budget rebuilding and reached only the first device/pipeline startup;
it is retained but is not used as the production evidence.

The production log has 11 `frame presented` lines, through `frame=1024`, 10 graphics host-pipeline successes, and 55
host pipelines total. The movie window is the same set of graphics hashes as the diagnostics run:

```
13:09:36.820  bbc8a9d9207f6dcf / 82ba5eae46a856a4
13:09:36.822  6719e1bc1f82443a / a1f23b1756077215
13:09:36.825  a59924ecd59ce5dd / a820d0c3bdb59905
13:09:36.851  5b78f46254d0a0f7 / 013b71326830b11b
13:09:36.905  b736c8ce7e508394 / 59488c88b69f7bc5
13:09:36.952  6719e1bc1f82443a / a1f23b1756077215
13:09:36.957  571fe570756bc393 / 02c6cf86ca283ce1
13:09:36.994  dfafaf385b2f94e8 / 06295fb1d1aefb78
```

The production log has zero `native pipeline input layout rejected` lines and zero `Failed to compile stage in`/
`CompileStageIn` lines. It reached frame 512 with `draws=2659 drawn=768`, then frame 1024, and the 30 fps statistics
are from ongoing frame work. It stopped before any menu observation. Because the production binary has no black-frame
report or native dump, its frames must not be described as nonzero pixels; the production evidence establishes the
pipeline/layout outcome, not the image.

#### 15.42.6 Architectural limitation: the source-backed path still needs an environment input

The corrected parser is compiled into production, but the native source-backed path still begins with:

```
let sources = std::env::var_os("VICTORY_SHADER_SOURCES").map(std::path::PathBuf::from)?;
```

Without that variable, `native_pso_shaders` returns `None`, and the caller deliberately uses the pre-existing
fallback. The native path needs the six source DXBC containers because the GFX10 stage blobs do not carry signatures;
the repository has no automatic pack-to-source discovery or embedded source set. The ordinary launch paths do not set
the variable: `tools/macos/victory.sh` only chooses the diagnostics feature from `VICTORY_DIAGNOSTICS`,
`tools/macos/play-main-mac.sh` does not set it, and Napoleon's `XboxGDKBackend` invokes `victory.sh` without it.

Therefore the parser is no longer diagnostics-gated, but a plain Napoleon launch still takes the fallback branch. The
controlled production run in §15.42.5 exercises the production decoder only because it supplies the source directory.
Setting `/tmp/d3dm39/sources` in the launcher would be an ephemeral, machine-specific workaround, not a durable
production integration; auto-discovering the containers from the title data would be a separate pack-parsing change.
This limitation is the next architectural blocker, not a reason to put the decoder back behind diagnostics.

#### 15.42.7 Static audit and machine state

Napoleon's configured `napoleon.victoryPath` is the authoritative new checkout
`/Users/apple/Documents/VIctory-macOS-halfwave50-main-mac`. Its `XboxGDKBackend` invokes
`/bin/sh <root>/tools/macos/victory.sh run --execute <exe>` and does not set `VICTORY_DIAGNOSTICS` or
`VICTORY_SHADER_SOURCES`. The old checkout `/Users/apple/Documents/VIctory-macOS-main` still exists but is not
configured and was not used; its old binary has hash `876014efb14f2ae1e1b6cd936ac8b4cde9beefe772fad0352f4191d0ab002cc2`.
The authoritative target is now `ab5c8be5...`. No Napoleon process was running before or after these runs.

Before the GPU runs the machine had no uninterruptible game/Wine process and no new crash report, but Spotlight
`mds`/`mdworker_shared` were consuming most of the load (load average about 16). The diagnostics and production runs
both completed without a kernel/GPU panic or orphaned game process. After cleanup the load average was 2.64. The root
volume is 99% used with about 7.0 GiB free; this was observed but not changed, and no restart or prefix change was
made. The diagnostics run was stopped with one process-group SIGTERM, not a kill loop.

#### 15.42.8 Milestone and next experiment

The furthest verified milestone is now: **the production release compiles the corrected native decoder and the
controlled production run reaches movie-pipeline creation with the three-element source metadata, no layout rejection,
and no stage-in failure.** This is stronger than §15.41's compile/test result and stronger than a diagnostics-only
parser proof. It is still short of a rendered movie or the main menu: the diagnostics black-frame report remains, and
the production run has no pixel evidence.

The next experiment should first make the source directory discoverable without a temporary `/tmp` path, or have the
launcher set it only after proving the sources are present. Then rerun with `VICTORY_PIPELINE_LOG` in a diagnostics
build to map each movie `created`/`used` key to its host pipeline and to check whether the three movie draws are the
ones reaching the screen. Only after that should the independent black-frame/pixel path be investigated. A successful
PSO is not a rendered movie, and the actual GTA V main menu has not been observed.

#### 15.42.9 Evidence

- diagnostics run: `/tmp/d3dm42/td42-diag-182449/run.log` (5,204,127 bytes; 40 native dumps);
- production run: `/tmp/d3dm42/td42-prod-1840/run.log` (118,724 bytes; 11 presents);
- dump proof: `/tmp/d3dm42/td42-diag-182449/native/pso-025/pipeline.bin` (188 bytes, hash `466247ff...`);
- production runtime binary: `/tmp/d3dm42/victory-production-15.42-runtime.exe` (`ab5c8be5...`);
- tests: `/tmp/d3dm42/wine_default_native_tests_final.log` and `/tmp/d3dm42/wine_diag_native_tests_final.log`;
- workspace tests: `/tmp/d3dm42/workspace_tests_final.log`;
- source and build records: `/tmp/d3dm42/final-source-hashes.txt`, `/tmp/d3dm42/final-binaries.txt`,
  `/tmp/d3dm42/build-production-final.log`, `/tmp/d3dm42/build-diagnostics-final.log`.

RESEARCH.md was 6,401 lines, md5 `58786fbe564cf85854f4b960b4b35655`, immediately before this append. The 4507-line
prefix is `e3c423a887ada1c88a7cd7c24c18d876`, the 4725-line prefix
`0f5b9c7fc55b1f7425e7f7ecc2bff424`, and the 5073-line prefix `3a4c6e64441f8960061870429d2c2fe4`. This section is
append-only and does not rewrite §15.39, §15.40, or §15.41.


#### 15.42.10 Pixel capture: the output is still zero

A later controlled diagnostics run directly captured the presented frames instead of inferring the image from the
black-frame warning. The fresh directory is `/tmp/d3dm42/td42-capture-1845`; the command supplied
`VICTORY_DIAGNOSTICS=1`, `VICTORY_SHADER_SOURCES=/tmp/d3dm39/sources`,
`VICTORY_CAPTURE=<dir>/frames`, and `VICTORY_CAPTURE_FRAMES=7,32,64,128,256,512,1024`. The capture code also saves
every power-of-two frame. The watchdog stopped the run after 110 seconds; no game, Wine, or watchdog process remained.

Thirteen PNGs were saved: frames 1, 2, 4, 7, 8, 16, 32, 64, 128, 256, 512, 1024, and 2048. They are all 1920x1080
and all have the same SHA-256:

```
a98e935aab1c7e01f25b51ebfc4db2fc7769bd6164a262fea54e5e23fcca5512
```

Each PNG contains exactly one RGB color, `000000`, with **0 of 2,073,600 pixels nonzero**. The log also contains
`a black frame ... frame=1 ... levels=[0]` and `levels after the black frame frame=7 levels=[0,0,0,0,0,0,0]`. This
direct capture supersedes the sentence in §15.42.4 that said no frame capture had been performed after the black-frame
report. It establishes that the movie/pipeline window is still producing a black image at every captured point through
frame 2048.

The capture run is diagnostics (the capture code is diagnostics-only), but it used the same production decoder and the
same source-backed movie path. It found the five movie source calls and created the movie host pipelines without a
layout rejection or stage-in failure. The image failure is therefore **downstream of the resolved input-layout and
PSO-creation problem**, not a recurrence of the empty-layout or `CompileStageIn` failure.

The next blocker is **zero/black output after successful movie-pipeline creation**. It is distinct from the former
layout/PSO blocker and is also not a swapchain-creation or DXGI device-removal error: an explicit search of all three
runtime logs for `swapchain`, `DXGI_ERROR`, `device removed`, `DEVICE_REMOVED`, `E_OUTOFMEMORY`, and `0x887a` returned
zero matches. No `f29`/`f28` classification evidence was produced by these runs. The two startup vertex shaders that
fail to translate (`not a DXBC container len=396 magic=1074124808`) and the two 28-byte compute shaders are candidate
draw drops, but they are not the three movie source pairs; they cannot by themselves explain why the three movie
pipelines are black. The next investigation should trace the movie draws, their render targets and their final
presentation, with frame capture, rather than reopening the input-layout parser.

After the capture run the diagnostics target was rebuilt to a production release again. The final target hash is
`213264f7a7c6c58fdea63df6face69fb3568540a00eb4bf30104287265b11312`, 97,336,832 bytes
(`/tmp/d3dm42/victory-production-15.42-restored.exe`); it has `VICTORY_SHADER_SOURCES` and the rejection string but no
`VICTORY_DUMP_NATIVE_PSO`/native dump implementation. The production runtime evidence in §15.42.5 used `ab5c8be5...`;
both are production links from the same source, and the difference is not a diagnostics feature. The capture PNGs and
the decoded histogram are preserved at `/tmp/d3dm42/td42-capture-1845/frames/` and
`/tmp/d3dm42/td42-capture-1845/pixels.txt`.

This is still not a rendered movie or the main menu. The furthest verified milestone remains production PSO creation
with the corrected three-element layout and no rejection; the image is black.

### 15.43 Controlled Napoleon vs. VIctory runtime comparison

#### 15.43.1 Scope and the binary that actually ran

This section compares the current production runtime through two front doors: direct VIctory from a shell, and the
Napoleon Xbox-GDK backend. It uses the same six source containers, the same patched Wine prefix and D3DMetal, and the
same title path whenever a row is meant to be comparable. It does not modify the title, the prefix, D3DMetal, or
Napoleon's saved configuration. No diagnostics build was selected. Tests were serial and every launched game was
cleaned up.

The starting target was the preserved production binary
`213264f7a7c6c58fdea63df6face69fb3568540a00eb4bf30104287265b11312` (97,336,832 bytes), saved at
`/tmp/d3dm43/baseline/victory-baseline-213264.exe`. The pre-run check found that target in place. However,
`tools/macos/victory.sh` always runs `cargo build --quiet --release -p victory --target
x86_64-pc-windows-gnullvm` before executing. The first controlled command therefore rebuilt the target to
`811f28413e570d16a9a31a2b3a7fe676a31cf0278881d6cc7980dbb0b62923d1` (97,069,568 bytes) and executed that build.
The `213264...` baseline was preserved, but **it was not the binary executed by any test in this section**. All five
runtime rows below used `811f...`. This is a real limitation of the comparison: it compares launchers and environments
on one production link, not the old baseline against the new one. It is also evidence that the "latest target" check
must occur after the launcher's implicit build, not only before it.

#### 15.43.2 Test A - direct VIctory, exact title path

The controlled command was:

```
env VICTORY_SHADER_SOURCES=/tmp/d3dm39/sources VICTORY_LOG=info \
  python3 /tmp/d3dm42/run_with_timeout.py /tmp/d3dm43/testA-direct-1910/run.log 120 \
  /bin/sh tools/macos/victory.sh run --execute /Users/apple/Documents/Data/game_scarlett_master.exe
```

The input target before the command was `213264...`; the target executed was `811f...`. The run produced 10
`frame presented` lines, 70 `shader translated` lines, 3 draws/frame at the reported 30 fps, and 5 last-reported
drops `without a host pipeline`. It created the same six movie host-pipeline log lines (five distinct movie
source pairs) as the later runs, with zero `native pipeline input layout rejected`, zero `CompileStageIn`, and zero
`Failed to compile stage`. It reached the black `Americas` presentation and then failed at the known title
`int3`:

```
VIctory: first-chance exception 0x80000003 at victory-image-b99f876b74d4a77f.dll+0x1dac734
VIctory: unhandled exception 0x80000003 at victory-image-b99f876b74d4a77f.dll+0x1dac734
VIctory: unhandled exception 0xc0000005 at dbghelp.dll+0x1d549 (read 0xa5f94c1d8: reserved, never committed)
WER - Saving t:\victory-20261205-191148-32.crash.log - 2218 bytes
```

The exit code was 5. The 60-second full-screen capture, measured over the central 90% x 73% game area, had **0 of
3,899,193 pixels nonzero**. The `screen-30s.png` capture was a transition/UI image and is not used as frame evidence. No
menu or world was reached.

#### 15.43.3 Test A2 - direct VIctory with the package overlay

The same source environment and binary were used, but the executable path was the overlay copy
`/tmp/d3dm42/gta-root/game_scarlett_master.exe`; the original `/Users/apple/Documents/Data` lacks a
`core_licenses` directory and the overlay supplies it. The command was:

```
env VICTORY_SHADER_SOURCES=/tmp/d3dm39/sources VICTORY_LOG=info \
  python3 /tmp/d3dm42/run_with_timeout.py /tmp/d3dm43/testA2-overlay-1915/run.log 120 \
  /bin/sh tools/macos/victory.sh run --execute /tmp/d3dm42/gta-root/game_scarlett_master.exe
```

The target was `811f...` before and after the run. It produced 12 `frame presented` lines, 70
`shader translated` lines, 3 draws/frame, and the same six movie host-pipeline log lines. The last reported drop
count was 21 `without a host pipeline`; there were no layout rejections or stage-in failures. It did not crash in the
120-second window; the watchdog terminated the process group with SIGTERM (`child_exit=-15`).

The `screen-30s.png` and `screen-60s.png` captures each had **0 of 3,899,193 nonzero pixels** in the same central game area. The
window title stayed `Americas`; no menu, loading screen, or world appeared.

#### 15.43.4 Test B1 - Napoleon, exact title path

Napoleon was launched detached with `VICTORY_SHADER_SOURCES=/tmp/d3dm39/sources` and `VICTORY_LOG=info`. The
application's own environment was verified with `ps eww`; the variable was present. Library -> Data -> Play was then
driven through the accessibility tree (the Data button is the `AXButton` inside sidebar row 8, not the `AXHeading`
in row 7). The backend launched:

```
/Users/apple/Documents/VIctory-macOS-halfwave50-main-mac/target/wine-cx/lib/wine/x86_64-unix/wine \
  .../release/victory.exe run --execute /Users/apple/Documents/Data/game_scarlett_master.exe
```

as a direct child of Napoleon PID 44832. The actual child PID was 46309; its parent, command, and the backend's launch
record were captured. That child environment was not captured before it exited, so B1 cannot by itself prove the
variable crossed the wine boundary; B2 supplies that proof for the identical environment path. The launch record is
`Data-2026-12-05T14-16-44Z-273D74BD`; duration 47.60 seconds; state `crashed`; exit code 5.

B1 produced 10 `frame presented` lines, 70 shader translations, 3 draws/frame, six movie host-pipeline lines, and 6
last-reported `without a host pipeline` drops. It crashed with the same `victory-image+0x1dac734` `int3` and
`dbghelp.dll+0x1d549` read fault as Test A. No game pixels were captured after the failure, and no menu appeared.

#### 15.43.5 Test B2 - Napoleon, explicitly source-backed, with the overlay

Napoleon was relaunched detached with `VICTORY_SHADER_SOURCES=/tmp/d3dm39/sources`,
`VICTORY_PACKAGE_ROOT=/tmp/d3dm42/gta-root`, and `VICTORY_LOG=info`. The overlay was applied to the original
Data executable through the environment, not by changing the app's saved executable path. Play launched:

```
wine .../release/victory.exe run --execute /Users/apple/Documents/Data/game_scarlett_master.exe
```

Actual child PID 47129, direct child of Napoleon PID 46781. While that child was alive, `ps eww` showed:

```
VICTORY_SHADER_SOURCES=/tmp/d3dm39/sources
VICTORY_PACKAGE_ROOT=/tmp/d3dm42/gta-root
VICTORY_LOG=info
VICTORY_HELPER_DXC=.../target/dxc-d3dmetal
```

This is the required source-in-child proof: the environment reached the VIctory/Wine child, not merely the Napoleon
parent. The app and child records are in `/tmp/d3dm43/testB2-napoleon-1950/napoleon-env.txt` and
`actual-env.txt`.

B2 ran 230.34 seconds and was stopped by the operator with SIGTERM (exit code 15) after the image stayed black. It
produced 13 `frame presented` lines, 70 shader translations, 3 draws/frame, six movie host-pipeline log lines, and 41
last-reported drops `without a host pipeline`. There was no layout rejection, no stage-in failure, and no menu. The
`screen-30s.png` and `screen-95s.png` captures each had **0 of 3,899,193 nonzero pixels** in the central game area.

#### 15.43.6 Test C - ordinary Napoleon, no shader sources, same overlay

The app was relaunched with `VICTORY_SHADER_SOURCES` removed from its environment and
`VICTORY_PACKAGE_ROOT=/tmp/d3dm42/gta-root` retained, so the only changed variable relative to B2 was the shader
source directory. The app environment contained no source variable, and the actual child PID 47855 also had:
`grep -c VICTORY_SHADER_SOURCES` = 0. It did contain the package root and `VICTORY_LOG=info`. The child was a
direct child of Napoleon PID 47562 and ran the same executable and command as B2.

C ran 295.85 seconds and was stopped by the operator with SIGTERM (exit code 15). It produced 14 `frame presented`
lines, 68 shader translations, **2 draws/frame**, six movie host-pipeline log lines, and 56 last-reported drops
`without a host pipeline`. It still created the same five distinct movie source-pair host pipelines, with no layout
rejection and no stage-in failure. The `screen-30s.png` capture had **0 of 3,899,193 nonzero pixels**. No menu or world
appeared, and no Jason/gameplay frame was produced.

The fallback therefore does not merely fail to find the movie pipelines: it finds and creates them. The observable
difference from the source-backed runs is one fewer draw/frame and two fewer shader translations, not a different image
or different movie-pipeline set.

#### 15.43.7 Comparison

| Run | Executed binary | Child environment | Movie host pipelines | Presents | Game pixels (central crop) | Menu/world | Exit/failure |
|---|---|---|---|---|---|---|---|
| A direct, exact | `811f2841...` (97,069,568 B) | direct; source; original Data | 5 distinct / 6 lines; 0 layout/stage failures | 10 | 0 / 3,899,193 (`screen-60s.png`) | none | title `int3` + dbghelp; code 5 |
| A2 direct, overlay | `811f2841...` | direct; source; `/tmp/d3dm42/gta-root` | same | 12 | 0 / 3,899,193 (`screen-30s.png`, `screen-60s.png`) | none | watchdog SIGTERM; -15 |
| B1 Napoleon, exact | `811f2841...` | Napoleon app source; original Data; child env not captured | same | 10 | not captured | none | title `int3` + dbghelp; code 5 |
| B2 Napoleon, source+overlay | `811f2841...` | app and child source; overlay | same | 13 | 0 / 3,899,193 (`screen-30s.png`, `screen-95s.png`) | none | operator SIGTERM after 230 s; 15 |
| C Napoleon, no source+overlay | `811f2841...` | app and child no source; overlay | same | 14 | 0 / 3,899,193 (`screen-30s.png`) | none | operator SIGTERM after 296 s; 15 |

The pixel numbers are direct image measurements from `screen-30s.png`, `screen-60s.png`, and
`screen-95s.png` in each evidence directory, using `ffmpeg` to crop the central 90% x 73% game area and count nonzero
gray samples. They are not inferred from a log warning. The earlier diagnostics capture remains stronger for the movie
window itself: thirteen 1920x1080 PNGs, each exactly one RGB color `000000`, **0 of 2,073,600 pixels nonzero**, and
the same SHA-256 `a98e935aab1c7e01f25b51ebfc4db2fc7769bd6164a262fea54e5e23fcca5512` (§15.42.10).

#### 15.43.8 What the movie pipelines prove

Every row, including the ordinary no-source row, created the same five distinct movie source pairs:

```
bbc8a9d9207f6dcf / 82ba5eae46a856a4
6719e1bc1f82443a / a1f23b1756077215
a59924ecd59ce5dd / a820d0c3bdb59905
5b78f46254d0a0f7 / 013b71326830b11b
b736c8ce7e508394 / 59488c88b69f7bc5
```

There are six host-pipeline creation log lines because one pair is created again, but all five distinct pairs appear.
The host pipeline successes are therefore **not unique to the source-backed path**. The source path adds one draw per
frame and two shader translations, but it does not change the resulting image. Its five source lookups cannot be the
missing piece for the black presentation, because the fallback path also reaches those host pipelines and is also black.

The remaining failure is after pipeline creation and presentation setup. The logs show a 3840x2160 title texture being
presented, the movie pairs being created, and 2-3 draws/frame, but the central image is still exactly zero. The
`without a host pipeline` count is not zero either; those drops are a separate clue, not a layout failure. This section
does not establish which draw writes the presented texture, whether a clear is the last writer, or whether the title
texture is written at all. Those are the next questions.

#### 15.43.9 Historical milestone and decision

The December 3 Napoleon run used the older checkout and `VICTORY_PACKAGE_ROOT=/tmp/gta-root`; the operator observed
the main menu and world streaming, but there is no verified menu screenshot and no Jason/gameplay frame. That result is
not reproduced here. B2 and C use the current checkout and `811f...` build with the same overlay idea, and neither
reaches a menu in 230 or 296 seconds. The comparison is therefore a reproducibility gap, not a proven regression: the
checkout, binary, and launch path differ from December 3, and no single change has been isolated.

The decisions from this comparison are:

1. **Source-backed execution did not improve rendering.** It created the same movie pipelines as the fallback and the
   image remained exactly black at every captured point. It added one draw/frame and two shader translations, which is
   not a visible improvement and not a menu.
2. **Napoleon did not differ materially from direct VIctory.** In the exact original path both crashed with the same
   `int3`/dbghelp failure (A and B1); in the overlay path both stayed black with three draws/frame and the same movie
   pipeline set (A2 and B2). Napoleon's difference is process plumbing, not a distinct rendering result here.
3. **The black output is shared** by direct VIctory and Napoleon, by source-backed and fallback, and by the exact and
   overlay paths. The earlier diagnostics capture independently shows 0/2,073,600 pixels at all thirteen captured
   points through frame 2048.
4. **Automatic shader-source discovery is not the key rendering issue.** It is still an architectural gap for a durable
   production launch, but explicit source already reaches the movie pipelines and remains black. Discovery would not
   by itself change this image.
5. **The next experiment should trace the movie draw/present path, not reopen the parser.** The parser and the movie
   input layouts are succeeding; the failure is downstream of them.

The exact original-path crash is consistent with the missing `core_licenses` overlay, because A2 with the overlay did
not crash, but this was not proven by a controlled license-only run. It remains a likely environment explanation, not a
confirmed root cause.

#### 15.43.10 Smallest next experiment

Run one diagnostics build with the source directory explicit and the overlay applied, and add **frame capture plus
per-draw/pipeline logging for the presented 3840x2160 title texture**. The minimum question is: before
`presenting a title texture frame=1`, which of the 2-3 draws writes that texture, and does the last write leave it
black? Capture frames 1, 2, 4, 7, and 8, log each movie pair's created/used key and each `without a host pipeline`
drop, and log the clear/copy/draw order into the presented texture. If the texture is never written, fix the bind or
copy; if it is written and still black, inspect the pixel shader output and format. This is smaller and more diagnostic
than adding automatic source discovery, and it tests the failure that remains after all five movie pipelines succeed.
No parser change and no permanent launcher change should be part of that experiment.

#### 15.43.11 Evidence and preservation

- Baseline: `/tmp/d3dm43/baseline/victory-baseline-213264.exe`, 97,336,832 bytes,
  `213264f7a7c6c58fdea63df6face69fb3568540a00eb4bf30104287265b11312`; `baseline.txt` and `binary.txt`.
- Test A: `/tmp/d3dm43/testA-direct-1910/` (run.log 77,376 bytes; 10 presents; crash 5; 60 s capture).
- Test A2: `/tmp/d3dm43/testA2-overlay-1915/` (run.log 145,280 bytes; 12 presents; 21 drops; -15).
- Test B1: `/tmp/d3dm43/testB1-napoleon-1924/`; session
  `Data-2026-12-05T14-16-44Z-273D74BD` (stderr 79,809 bytes; 10 presents; crash 5); launch history copy.
- Test B2: `/tmp/d3dm43/testB2-napoleon-1950/`; session
  `Data-2026-12-05T14-21-43Z-6ABF3024` (stderr 231,803 bytes; 13 presents; 41 drops; 15); `actual-env.txt`;
  `actual-process.txt`; `monitor.txt`.
- Test C: `/tmp/d3dm43/testC-napoleon-1956/`; session
  `Data-2026-12-05T14-26-35Z-576891D0` (stderr 298,125 bytes; 14 presents; 56 drops; 15); `actual-env.txt`;
  `actual-process.txt`; `monitor.txt`.
- Screenshots and black-pixel counts: `screen-30s.png`, `screen-60s.png`, `screen-95s.png` under the run
  directories; the earlier 13-PNG capture is `/tmp/d3dm42/td42-capture-1845/frames/`.
- App binary: `/Users/apple/Documents/Sanketh/Napoleon/build/Napoleon.app/Contents/MacOS/Napoleon`,
  SHA-256 `64eeca7bd04766378ce1188a82b14f5cbe37dc9ee666c3de8ebcf7e0c0c4ae31`, 3,002,416 bytes.
- Target executed in all five rows: `811f28413e570d16a9a31a2b3a7fe676a31cf0278881d6cc7980dbb0b62923d1`,
  97,069,568 bytes.

Before this append, `RESEARCH.md` was 6,689 lines, 488,483 bytes, MD5
`e69500770f450d120eb58b0ac4c785fa`, SHA-256
`ca5fed425efb75ffaf63cabb1a5d5e483d35a193acc2dbf471ef7f9d94db8c97`. The 4,507-line prefix is
`e3c423a887ada1c88a7cd7c24c18d876`, the 4,725-line prefix
`0f5b9c7fc55b1f7425e7f7ecc2bff424`, and the 5,073-line prefix
`3a4c6e64441f8960061870429d2c2fe4`. This is an append-only section; it does not rewrite §15.39, §15.40,
§15.41, or §15.42. No game asset, Wine prefix, D3DMetal file, or saved Napoleon setting was changed. All game and
Napoleon processes were stopped, the last orphan wineserver was terminated, ReportCrash was idle, load average was
1.13, and the root volume had 7.8 GiB free. No commit or push was made.

---

## §15.44 — Repair Napoleon GPTK Detection and Restore Launcher Reliability

Date: 2026-12-05 (IST). Scope: Napoleon only. No commit and no push were made. The VIctory checkout was not
reinstalled, its Wine tree was not rebuilt, its D3DMetal framework was not replaced, and the game configuration
was not edited. The one exception to "do not write the VIctory prefix" is disclosed in §15.44.7: an existing
non-executing VIctory dry-validation test rewrote three Wine registry files while this verification ran.

### §15.44.1 Original cause

`RuntimeManager.detectGPTK()` treated the first candidate directory that existed as a GPTK installation. It did
not require an executable Wine binary, did not model an incomplete or redistributable-only tree, and did not keep
searching after a directory that merely existed. The saved custom value was `/Users/apple/Downloads`, so that
directory won before any real candidate even if a valid installation had existed. The status therefore exposed a
root as if GPTK were present, and `GamePortingToolkitBackend` could report a misleading root-found state.

The same detector searched D3DMetal only directly under the root and under `root/lib`. That missed the layouts
used by a real evaluation extraction and by VIctory (`lib/external`, `redist/lib/external`, and their parents).
There was also no distinction between a complete Wine runtime and a GPTK redistributable that contains D3DMetal
but no executable `bin/wine`.

The machine did not contain a complete system GPTK runtime. The user-supplied
`Game_Porting_Toolkit_4.0_beta_3.dmg` is a redistributable/evaluation image, not a Wine runtime. Pointing
Napoleon at the DMG or at its containing folder cannot make a complete GPTK backend.

### §15.44.2 Configuration repair and preservation

Two complete preference backups were taken:

- `~/Library/Application Support/Napoleon/Backups/napoleon-preferences-before-15.44-20261205T155216Z.plist`
  (SHA-256 `9ef52a2c51290778073f99a6a3d5dad51f2b9a5c27a2a5ead46421ad9fa1afe5`). This captures the original
  invalid `napoleon.gptkPath = /Users/apple/Downloads`.
- `~/Library/Application Support/Napoleon/Backups/napoleon-preferences-before-15.44-second-clear-20261205T160945Z.plist`
  (SHA-256 `f638c18408a2d419476ca68fbc030d61cdf3da1e680699a07a407a4114212a4c`). This captures the later
  transient value `/Users/apple/Documents`. The DMG had been moved to Documents, but that folder is still not a
  complete GPTK root; it is the parent of the DMG.

The active preference was cleared with the in-app **Runtime Manager → Clear custom path** action at about 21:44.
The live process now reads `napoleon.gptkPath` as `nil`; `defaults read com.sanketh.Napoleon napoleon.gptkPath`
is absent, and the same is true for the case-variant domain and for the separate `Napoleon` domain. Excluding
`napoleon.gptkPath`, every preference in the second backup equals the current preference dictionary (Python
`plistlib` comparison: `True`). `napoleon.victoryPath` remains exactly
`/Users/apple/Documents/VIctory-macOS-halfwave50-main-mac`.

The DMG is at `/Users/apple/Documents/Game_Porting_Toolkit_4.0_beta_3.dmg`, 104,666,842 bytes, SHA-256
`32ce206597e392267574a6c423ef80b9eab8b3c710d8957f011d2b106393b87b`. It was not mounted, not passed to
Napoleon, and is not referenced by any active preference. `hdiutil info` showed no mounted GPTK volume. The
backups contain the old invalid values by design; they are not active configuration.

### §15.44.3 Source changes

`Sources/NapoleonCore/Runtime/RuntimeManager.swift`

- `GPTKStatus` now reports `rootPath`, `wineBinaryPath`, `wineVersion`, `d3dmetalDetected`, `d3dmetalPaths`,
  `incompleteRootPaths`, `redistributableRootPaths`, `searchedRootPaths`, and computed `isComplete` /
  `isRedistributableOnly` / `summary`.
- The production `detectGPTK()` reads the custom preference and delegates to a testable static detector.
- `gptkCandidateRoots(customPath:)` searches Homebrew Cellar entries, `/opt/homebrew/opt/game-porting-toolkit`,
  `/usr/local/opt/game-porting-toolkit`, and `/Applications/Game Porting Toolkit.app/Contents/Resources/wine`.
  A custom path is tried first but is not trusted until it contains an executable Wine binary. No Downloads,
  DMG, Whisky, or VIctory path is hardcoded or auto-selected.
- `executableWine(in:)` accepts only an executable `bin/wine`, `bin/wine64`, or `libexec/wine`.
- `d3dmetalComponents(in:)` checks `lib/external`, `redist/lib/external`, `lib`, `redist/lib`, and the root,
  finding D3DMetal components in the nested layouts used by the evaluation extraction and VIctory.
- An existing directory with no executable Wine is recorded as incomplete and the search continues. A
  redistributable-only tree is recorded separately. If nothing complete exists, the result has `rootPath == ""`
  and an honest unavailable summary; it never returns an incomplete directory as the active root.
- Tests can inject candidate roots and a version query without scanning the real machine or starting a runtime.

`Sources/NapoleonCore/Backends/WineBackend.swift`

- `GamePortingToolkitBackend.info` uses `status.isComplete`; it no longer treats an existing root as ready.
- A redistributable-only note explains that it has no executable Wine binary and is not a complete GPTK runtime.
- The unavailable note names the number of searched locations and the required `bin/wine` executable.

`Sources/Napoleon/UI/RuntimeManagerView.swift`

- The GPTK badge is now **Detected**, **Incomplete**, or **Not found** instead of a binary found/not-found claim.
- A redistributable root is shown as **Redistributable only: …**. Root and D3DMetal details are shown only when
  `isComplete` is true.

`Tests/NapoleonTests/GPTKDetectionTests.swift` adds five regression tests:

1. an existing directory with no Wine binary is incomplete;
2. an invalid custom path followed by a valid candidate still finds the valid candidate;
3. a valid Wine binary with nested D3DMetal is found;
4. a DMG-style redistributable without Wine is not a complete runtime;
5. no runtime installed reports the searched roots and an empty active root.

No change was made to `target/wine-cx`, the VIctory prefix, the local D3DMetal framework, the game files, or
the Xbox GDK backend selection rules.

### §15.44.4 Tests and build

- `swift test --filter GPTKDetectionTests`: **5 tests, 0 failures**, 0.008 s. All five named regressions passed.
- `swift test --filter XboxGDKBackendTests`: **17 tests, 0 failures**, 32.306 s. This includes the real VIctory
  detection test, the real non-executing dry-validation test, ordinary-PC-vs-console selection tests, Wine
  refusal of console executables, and launch/stage/lifecycle tests.
- A temporary ordinary-Windows routing test (removed after the run) used a normal Wine `notepad.exe` fixture and
  the real installed Whisky runtime: `AVAILABLE_BACKENDS=["wine"]`, one test passed. The fixture was copied to
  `/tmp/napoleon-15.44/ordinary-windows-game/`; no game directory or game setting was changed.
- The earlier full suite after the source changes was **70 tests, 0 failures**, 82.294 s. The temporary test is
  not counted in that 70 and was deleted before the final tree check.
- `zsh Scripts/build_app.sh` succeeded. The rebuilt app is version `0.1.0`, build `1`, Mach-O arm64, ad-hoc
  signed, bundle ID `com.sanketh.napoleon`; binary SHA-256
  `f6f74b3b901c53bf185cacd7860c8e968928ec7f476cdf2f5c95a511bac7e46d`.

### §15.44.5 App launch and UI verification

The rebuilt app was launched and remained alive as PID 59564, window ID 2902, title **Dashboard**. Startup was
clean: the window was responsive, no new crash report was produced, and the Dashboard showed:

- 1 title;
- game directory `/Users/apple/Documents/Data`, status **Valid**;
- 110 files, 207.61 GB, 1 executable, 79 archives.

The Library showed the **Data** card. Its compatibility caption remained the existing console-build wording.
Opening Data (without pressing Play) showed:

- verdict: **Xbox Series X|S console build — experimental VIctory path only**;
- backend: **Victory — Xbox GDK (experimental)** selected; no Wine or GPTK backend offered;
- executable `game_scarlett_master.exe` and working directory `/Users/apple/Documents/Data`.

The game was not launched, so the black-screen path was not exercised. The red Library badge
`Console build — not runnable on macOS` is an existing wording inconsistency: it does not change the fact that
the only candidate backend is VIctory and the experimental path is ready. Fixing that wording was out of scope.

### §15.44.6 Backend routing verification

After the path was cleared, **Runtime Manager** showed:

- Native macOS execution: **Ready**;
- Wine (Windows PC games): **Ready**, Whisky runtime `wine-7.7`, x86-64/Rosetta, validated;
- Game Porting Toolkit (D3DMetal): **Unavailable** — "No complete GPTK Wine runtime was found in 3 searched
  location(s). A usable GPTK root must contain an executable bin/wine.";
- Victory — Xbox GDK (experimental): **Ready**, Wine 11.0, D3DMetal 4.0b3, patch stamp present.

The generic GPTK backend therefore reports actual availability honestly. It has no active root and does not
claim that the DMG or a redistributable is a runtime.

Ordinary Windows PC: a real `notepad.exe` fixture classified as `windowsPCGame` ("Wine or Game Porting Toolkit
required"), not as an Xbox build. The temporary routing test against the real ExecutionManager returned exactly
`["wine"]`; the Xbox backend was not present, and GPTK was not offered because it is not complete.

Xbox GDK: `testGDKConsoleClassifiesWithVictoryCandidate` asserts that the candidate list is exactly
`[XboxGDKBackend.backendID]`. `testPCGameClassifiesWithoutVictory` excludes Xbox and includes Wine.
`testBackendSelectionMirrorsWine` confirms Wine refuses console executables while VIctory accepts console
evidence. The GUI Data detail independently showed only the Victory backend. Ordinary and console routing remain
separate.

### §15.44.7 Preservation, deviations, and remaining issues

**VIctory prefix disclosure (important).** The existing real-machine test
`testRealVictoryDryValidationOfGDKExecutable` was run as part of the Xbox test class. It did not pass `--execute`;
VIctory output said `not executing`, and the title was not launched. However, Wine rewrote three files in
`target/wineprefix-play` at 21:47:35: `system.reg`, `user.reg`, and `userdef.reg`. This is a write to the VIctory
prefix and is a deviation from the instruction not to change it. There was no baseline copy of those three files,
so I did not attempt a speculative restore. I did not recreate the prefix, reinstall VIctory, replace D3DMetal,
or modify `target/wine-cx`; its protected mtimes remained Dec 2 for `wine-cx/bin/wine` and Dec 2 for the Wine tree,
with D3DMetal dated Oct 20. The deviation is recorded rather than concealed.

Other remaining issues:

- There is still no complete system GPTK installation. The DMG is a redistributable, not a Wine root. Do not
  restore `napoleon.gptkPath` to Downloads, Documents, the DMG, Whisky, or VIctory. Install a complete GPTK Wine
  runtime elsewhere first if generic GPTK execution is wanted.
- The Library badge wording above conflicts with the experimental VIctory readiness and should be corrected in a
  separate UI wording change, not by changing backend routing.
- The black-screen rendering failure in VIctory/Napoleon is untouched and unresolved by this mission. No game was
  launched during this verification.
- The two backups intentionally retain the invalid historical values for audit; they must not be restored wholesale
  without removing `napoleon.gptkPath` again.

### §15.44.8 Evidence and append-only record

Before this append, `RESEARCH.md` was 6,937 lines and 505,438 bytes, MD5
`83a95612fda1d917cc4d320d7a8a5b40`, SHA-256
`26b5d11da90fa9458907c59fb5e4e019189783b46363123af42656f761f76f4b`. The 4,507-line prefix was
`e3c423a887ada1c88a7cd7c24c18d876`, the 4,725-line prefix
`0f5b9c7fc55b1f7425e7f7ecc2bff424`, and the 5,073-line prefix
`3a4c6e64441f8960061870429d2c2fe4`; all three were rechecked immediately before this append. This is an
append-only §15.44. It does not rewrite §15.39 through §15.43 or any earlier section.

The app remains open at Runtime Manager. No commit or push was made. The source tree has only the three modified
Napoleon files plus the new GPTK test file. The VIctory tree has this required RESEARCH append and the three
Wine registry files named above; no game configuration was changed.



## §15.48 — Napoleon Independent Compatibility Runtime: Architecture and Regression Audit

This section is an audit. It changes no code, starts no game, builds and downloads nothing, and does not touch a Wine
prefix, D3DMetal, a game file, or a saved Napoleon setting. Everything below is either read directly from the two VIctory
checkouts, from the Napoleon repository, from Napoleon's own session logs, or measured on this host during this session.
Claims are labelled **VERIFIED** (read or measured here, where exactly is named), **DOCUMENTED** (stated in an earlier
section of this document) or **HYPOTHESIS** (a candidate explanation that this audit could not settle).

### 15.48.1 Git baseline

| Item | Value | Label |
| --- | --- | --- |
| Repository | `/Users/apple/Documents/Sanketh/Napoleon` | **VERIFIED** |
| Branch | `main`, the only local branch, tracking `origin/main` | **VERIFIED** |
| `HEAD` | `6577efdf6adc16a284accd30e21d2694c9111464` — "Harden startup and launch tracking", 2026-12-02 17:47:49 +0530 | **VERIFIED** |
| Commits below `HEAD` | `4d8927a` Integrate Whisky runtime and VIctory Xbox GDK backend; `967f035` Complete Napoleon v2 execution engine; `89993ca` Merge remote repository; `80be600` Initial release: Napoleon v0.1.0; `4c89397` Initial commit | **VERIFIED** |
| Stashes | none | **VERIFIED** |
| Working tree | 5 modified tracked files and 6 untracked paths; 11 entries total, nothing staged as committed work | **VERIFIED** |

Modified, not committed (`git diff --numstat`): `README.md` 31+/11−, `Sources/Napoleon/UI/RuntimeManagerView.swift`
179+/3−, `Sources/NapoleonCLI/NapoleonCLI.swift` 12+/0−, `Sources/NapoleonCore/Backends/WineBackend.swift` 11+/2−,
`Sources/NapoleonCore/Runtime/RuntimeManager.swift` 135+/37− — 368 insertions and 53 deletions.

Untracked:

- `Docs/NAPOLEON_RUNTIME.md` — 1,906 lines (the earlier plan sections cited as §15.45–§15.47 live only here).
- `Scripts/run_safe_tests.sh` (129 lines) and `Scripts/safe-tests.txt` (132 lines, 129 allowlisted specifiers).
- `Sources/NapoleonCore/Runtime/NapoleonRuntime/` — 10 Swift files, 2,839 lines: `RuntimeIdentity`, `RuntimeProfile`,
  `RuntimeManifest`, `RuntimeCatalog`, `RuntimeStoreRoot`, `RuntimeStore`, `RuntimeValidator`, `RuntimeCommand`,
  `PrefixRecord`, `PrefixInventory`.
- `Tests/NapoleonTests/GPTKDetectionTests.swift` (139 lines) and `Tests/NapoleonTests/NapoleonRuntimeTests.swift`
  (1,080 lines).

The uncommitted work is therefore two things: a **release-hardening patch** on the committed backends and UI (the five
modified files) and a **new, not yet wired runtime-core library** (`NapoleonRuntime`, CLI `status|list|validate|open|reclaim`)
with its safety-gated test runner. Nothing in this audit resets, cleans, stashes, checks out, or overwrites any of it.

### 15.48.2 Implementation inventory

| Subsystem | Where | State | Label |
| --- | --- | --- | --- |
| Backend protocol and registry | `Backends/LaunchBackend.swift`, `Execution/ExecutionManager.swift` | `LaunchBackend` protocol; `ExecutionManager` registers exactly `[NativeMacBackend, WineBackend, GamePortingToolkitBackend, XboxGDKBackend]` | **VERIFIED** |
| Xbox GDK route | `Backends/XboxGDKBackend.swift` | Spawns `/bin/sh <VIctory root>/tools/macos/victory.sh run --execute <exe>` with the VIctory repo as working directory; prior commit `6577efd` moved it off a direct Wine spawn | **VERIFIED** |
| Wine/GPTK route | `Backends/WineBackend.swift` | Launches the runtime's own `wine` binary directly (no VIctory shim); requires a complete `WineInstallation.status`, and reports honestly when a root only has redistributable pieces | **VERIFIED** |
| Child environment | `Runtime/RuntimeEnvironment.swift` | `wineEnvironment(installation:wineBinaryPath:prefixPath:overrides:)` is the only place a child environment is built: prepends the runtime `bin` to `PATH`, sets `WINEPREFIX`, appends overrides last, never sets `DYLD_LIBRARY_PATH` | **VERIFIED** |
| Runtime manager | `Runtime/RuntimeManager.swift`, `Runtime/WinePrefixManager.swift` | Whisky-derived detection/install of a Wine runtime plus prefix creation | **VERIFIED** |
| Launch tracking | `Execution/{ExecutionManager,ProcessMonitor,RunningGame,LaunchHistory}.swift` | In-memory `RunningGame`, liveness by `kill(pid, 0)`, JSON history at `~/Library/Application Support/Napoleon/LaunchHistory.json` | **VERIFIED** |
| New runtime core | `Runtime/NapoleonRuntime/` (untracked) | Store root resolution (explicit → preference → env → default `~/Library/Application Support/Napoleon/Runtime`), manifest with per-entry size/SHA-256/mode, L0 structure / L1 manifest / L2 content validation, catalog channels, prefix records, inventory, reclaim; **no launch path and no DLL-override consumer** | **VERIFIED** |
| Prefix bookkeeping | `NapoleonRuntime/PrefixRecord.swift`, `PrefixInventory.swift` | Per-prefix `record.json` (schema, prefixID, titleKey, backendID, runtimeID, runtime upstream version, profile, timestamps, state, dllOverrides, graphicsID, snapshotIDs); unmanaged prefix directories are never rewritten | **VERIFIED** |
| Tests | `Tests/NapoleonTests/` | New runtime tests run only through `Scripts/run_safe_tests.sh` (positive allowlist, `testReal*` abort, unallowlisted discovery abort) | **VERIFIED** |

The gap is explicit: the management layer exists as an island. `RuntimeManagerView.swift` calls `RuntimeStore.shared`
`status()/validateAll()/reclaim()`; no backend asks it which runtime to run, and no code consumes `PrefixRecord.dllOverrides`.

### 15.48.3 Regression analysis — what the earlier path actually was

**The expected menu run is not a single uniform configuration.** Re-read of the session logs shows the title rendering
different content at different sizes, and only one of the two configurations ever reached menu-level work:

| Session | Target binary | Output | Render size | Max draws/frame | Max `draws` value | Shader translate failures | Exit | Label |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `Data-2026-12-02T20-26-16Z-737BF1A0` | old `876014ef…` | 1280×720 | 1280×720 | 20 | 384 | 0 | no crash logged | **VERIFIED** |
| `Data-2026-12-03T09-10-11Z-269B67F4` | old `876014ef…` | 1280×720 | 1280×720 | 32 | 21,504 | 0 | `0x80000003` + WER log | **VERIFIED** |
| `Data-2026-12-03T09-15-26Z-28E22756` | old `876014ef…` | 1280×720 | 1280×720 | 32 | 13,970 | 0 | `0x80000003` + WER log | **VERIFIED** |
| `Data-2026-12-03T09-47-45Z`, `09-53-26Z`, `10-01-22Z` | old `876014ef…` | 1280×720 | 1280×720 | 13, 13, 9 | — | 0 | `0x80000003` (2 of 3) | **VERIFIED** |
| `Data-2026-12-02T11-55-52Z-A8A457D2` and all six 2026-12-05 sessions | old `876014ef…` (12-02) / new `811f2841…` (12-05) | 3840×2160 | 2560×1440 (title's own 2/3 scale), later 4096×4096 present | 3 (2 on 12-05) | 53,248 | 0 (12-02) / 4–6 (12-05) | `0x80000003`, or none | **VERIFIED** |

Every Napoleon record of a menu-era milestone is an **old-checkout `876014ef…` binary at 1280×720** (the 2026-12-02 20:26
and 2026-12-03 09:10/09:15 runs, which reconcile with §14's "same 95 MB release binary (2026-12-03 01:37:28)" note).
Every 2026-12-05 run is the **new `811f2841…` binary** and every one of them runs the title's 2560×1440 render scale.

**Proven findings.**

1. The launch configuration changed at 2026-12-05 17:46:42 (recorded §15.41.6, `/tmp/d3dm39/napoleon_path_before.txt`):
   `napoleon.victoryPath` moved from `/Users/apple/Documents/VIctory-macOS-main` (`victory.exe` 99,101,184 B, 2026-12-03
   01:37, SHA-256 `876014ef…`) to `/Users/apple/Documents/VIctory-macOS-halfwave50-main-mac` (97,069,568 B, 2026-12-05
   19:10, `811f2841…`). **VERIFIED** in the preference file, both preference backups and all launch records after that time.
2. The device-slot map changed with it. In the old checkout `device.rs:460–462` binds `f[55]`, `f[57]` and `f[67]` all to
   `query_feature_x` — a diagnostics probe that returns `E_NOTIMPL`, or `S_OK` with a null out pointer under
   `VICTORY_STUB_DEVICE_QUERY` — so the old host **never created a pipeline state through `0x1c8` at all**. In the new
   checkout `f[55]` is `derived_pipeline_x` → `create_graphics_slot_1c8`, `f[57]` is `create_graphics_x` →
   `pipeline::create_graphics_slot_1c8` (real host PSO, warning "slot 1c8 failed" on a null or failed result), and `f[67]` is
   `create_compute_slot_218`. **VERIFIED** by reading both `device.rs` files.
3. The logs agree with (2). Every 2026-12-05 session logs exactly one `WARN victory_gpu::device: slot 1b8 called
   desc=0x543e6d0 count=1 out=0x213eba0 iid=0x6ffff37306b8`, and no session anywhere logs "slot 1c8 failed" or even the
   string `0x1c8` in a device message, so a slot is reached but no slot failure is reported. **VERIFIED** by count.
4. The rendering configuration differs, not only the binary. The 12-02/12-03 runs apply "settings' output size applied
   (1280x720)"; every 12-05 run applies "render scale the title's own 2/3: 2560x1440 render for the 3840x2160 output" and
   later presents 4096×4096. No `VICTORY_OUTPUT` or other size variable is set anywhere in Napoleon, and
   `tools/macos/victory.sh` in either checkout does not set one (it only `cd`s to the repo root, resolves DXC, and
   `exec`s Wine). **VERIFIED** by reading the script and grepping every log and the app sources.
5. The old-binary runs fail to translate **zero** shaders; the 12-05 runs fail on 4 or 6 (`shader does not translate`).
   The old binary translates the movie set `dfafaf38…/06295fb1…`, `bbc8a9d9…/82ba5eae…`, `6719e1bc…/a1f23b17…` — the same
   set that produced the §15.42 frame capture — and the new binary reaches the same first three shader hashes but then
   skips the rest. **VERIFIED** by per-session grep.
6. Both eras share the same title exception: `0x80000003` at `victory-image-b99f876b74d4a77f.dll`, different offsets
   (`+0x29defb1` on 12-03, `+0x1dac734` on 12-05), always after only 10–14 presents. Nothing in this audit shows the
   12-03 run reaching a *different* milestone than 12-05; it shows the 12-03 run doing more work before it crashed.
   **VERIFIED** by reading the crash blocks.
7. The post-switch start-up is *faster*, not slower: first frame at +8.4 s (12-02 20:26) and +8.5 s (12-03 09:15)
   versus +5.4 s (12-05 16:47). A launch-path latency regression is therefore not supported by these logs.
   **VERIFIED** by timestamp comparison.
8. The launcher is not the difference: `victory.sh` exists with the same content in both checkouts (`exec "$WINE"
   "$target_dir/$TARGET/release/victory.exe" "$@"` after `cd "$(dirname "$0")/../.."`), and Napoleon passes
   `VICTORY_PACKAGE_ROOT=/tmp/gta-root` in both eras. **VERIFIED** by reading the committed launcher and the app sources.

**Hypotheses this audit did not settle.** Each would need a run, which this mission forbids.

- H1. The new native pipeline path is the change: `0x1c8` now genuinely creates a host pipeline from a 0x160-byte
  console description, and its fallback path passes `desc` through to `create_graphics`. If the title asks for the same
  objects through the new slot, the "PSO handling that regressed" is exactly this newly-enabled path.
- H2. The layout parser. The halfwave50 tree rewrote the input-layout reader for a six-word console metadata record
  (`native_layout_keeps_every_word_in_the_pc_description`, `native_movie_layout_reaches_all_three_pc_descriptors`,
  both `#[test]` in `pipeline/host.rs`); the old tree has no such tests. §15.42 already recorded that the corrected
  three-element layout (POSITION/COLOR/TEXCOORD) was the fixes-without-rejection state, so this parser is a plausible
  gate for the missing draws.
- H3. The render configuration, not the code. The same title already ran with 2–3 draws/frame on 2026-12-02 11:55 with the
  old binary, so the split tracks output size at least as well as it tracks the checkout. Which of the two the 12-03
  runs really depended on cannot be decided from logs alone.
- H4. The tree lineage. §15.42/§15.43 call `811f2841…` a *later* tree, but this host documents the opposite twice:
  `~/Documents/VIctory-macOS-main` compiled at 2026-12-03 01:37 from sources dated 2026-12-02 13:08, while
  `/Users/apple/Documents/VIctory-macOS-halfwave50-main-mac` was downloaded 2026-12-01 18:44 and its `victory.exe` was
  last written 2026-12-05 19:10 — from `~/.cargo/.package-cache` mtime 2026-06-28 15:53 → epoch 1,787,901,190
  = 2026-08-25 04:13 UTC. **VERIFIED** for the mtimes; the order of the two trees' upstream revisions is **UNKNOWN**.
  The "later tree regressed it" framing is therefore unproven and should be dropped in favour of "old target versus
  halfwave50 target".

**What is definitely not the cause** (already established earlier in this document, repeated so it is not retried): the
`0x1b8/0x1c8/0x218` assert theory (§6.3 row 5, §6.4) — `0x1c8` is genuinely implemented there and the assert still
fires; the `VICTORY_SHADER_SOURCES` gate alone — the fallback path still creates a pipeline object; the launcher shim
(8); and cold-start latency (7).

### 15.48.4 Proposed architecture

The audit supports a five-subsystem platform. Each subsystem must be able to answer "what exactly am I running" from its
own recorded data, and the boundaries below are the ones Napoleon's current code already implies.

**(1) Napoleon Runtime Core** — *the runtime is a data object Napoleon owns.*

- One store root, resolved explicit → preference → `NAPOLEON_RUNTIME_ROOT` → `~/Library/Application Support/Napoleon/Runtime`.
- A runtime ID is a directory name; the manifest records every entry's size, SHA-256 and mode, plus `upstreamVersion`,
  `profile`, `recipeRevision`, `recipeHash`, `sourceURL`, `sourceSHA256`, `license`, `createdBy`.
- Lifecycle: stage (`makeStagingDirectory`) → `publish` (must be a direct child of `staging/`, non-symlink, L0–L2 must pass
  first) → `install(from:)`; `validate(runtimeID:level:)` / `validateAll(through:)`; `remove(runtimeID:pinnedBy:)` and
  `removeIfDamaged` refuse to delete a runtime a prefix pins; `point(channel:to:)`; `reclaim()`.
- Selection: a catalog of channels plus `PrefixRecord.runtimeID`, so a prefix names the runtime it was made with.
- What it does not yet have and needs: a manifest *role* field for graphics and interposition libraries (`d3d12`, `dxgi`,
  `winemetal`, `d3dmetal`), and a code path that actually selects a runtime at launch.

**(2) Wine Compatibility Backend** — *own the build, borrow the engine.*

- A pinned upstream Wine (see 15.48.7), built for the profile below, not "whatever Whisky or VIctory bundled".
- First profile: `machOArch: "x86_64"`, `windowsArchs: ["x86_64"]`, `translation: .rosetta2`, `signing: .adhoc`.
  `RuntimeProfile.referenceX86_64` currently says `["i386", "x86_64"]`; that must become `["x86_64"]` until a 32-bit-PE
  build is actually produced and verified, because this host's Rosetta/Metal path has no 32-bit support to claim.
- Dependencies: x86-64 copies of GMP, Nettle, GnuTLS, FreeType and SDL2 built on this host (see 15.48.8) — anything from
  `/opt/homebrew` is arm64-only and cannot be loaded by an x86-64 Wine.
- Prefix lifecycle: a prefix records its runtime, DLL overrides, graphics ID and snapshot IDs; Napoleon must grow
  creation, pinning, migration and deletion around `PrefixInventory.prefixes(pinning:)`.
- **Not** a Wine rewrite: Nero-Rosetta2/QEMU-style reimplementations are reimplementations of `ntdll`/wineserver, and this
  contract is explicitly to build on upstream Wine.

**(3) Graphics Backend** — *a strategy, not a bundled binary.*

- An interface with one question: for runtime R and prefix P, which D3D12 implementation answers?
- Candidate strategies: (a) builtin WineD3D over Apple's Metal via `winemetal` — fully redistributable, no license
  needed, slowest; (b) D3DMetal from the user's own GTA VI install — what the game needs today, must never be downloaded,
  bundled or redistributed by Napoleon; (c) whatever future upstream D3D-on-Metal layer passes the game's own probes.
- Napoleon records **which** strategy is active (`PrefixRecord.graphicsID`) and never silently mixes them. The override
  set that makes D3DMetal win today is documented in §2.5: `WINEDLLOVERRIDES="mscoree,mshtml=;winedbg.exe=d;d3d12,d3d12core,dxgi=b"`,
  and it belongs in the graphics strategy, not in a shell script.

**(4) Xbox GDK Compatibility Layer** — *the part that is genuinely Napoleon's.*

- It owns the platform API inventory, the package and licence resolution, the title lifecycle (`Game Init` → present loop),
  and the graphics/input/gamepad integration. Currently this lives entirely inside VIctory (`victory-hle`,
  `victory-gpu`, `victory_loader`), and Napoleon reaches it through the VIctory launcher; §15.44.6 already routes the
  `victory-xbox` backend to it.
- Staged replacement: (i) Napoleon selects runtime and prefix; (ii) Napoleon supplies DLL overrides and environment
  itself instead of inheriting them from `victory.sh`; (iii) Napoleon supplies package, licence and log configuration;
  (iv) the launch decision moves out of VIctory's launcher. Each stage is a smaller change than the total and can be
  verified independently by a run, which this audit does not make.
- **Ordinary Wine cannot launch an Xbox GDK title by itself.** No upstream release resolves a GDK package or licence, and
  no upstream release implements the `xg`/`xgameruntime` objects, `dstorage`, `gameinput`, the `xmem` allocator the title
  hands to its device, or the GDK loader image mapping. Any statement that "just use plain Wine" would have to be a
  statement after that layer exists, not before.

**(5) Napoleon Native Application** — *the operator surface.*

- Runtime install and update (the store actions above), compatibility profiles (backend + runtime profile + graphics
  strategy + output configuration), diagnostics (`RuntimeCommand` `status|list|validate|open|reclaim`, plus the backends'
  own notes), and launch/process tracking (`ExecutionManager`, `ProcessMonitor`, `LaunchHistory`).
- Everything below the UI must be scriptable: the CLI already has the same actions, so the UI and the CLI share one code
  path, and "did the launcher work" can be answered without a window.

### 15.48.5 What upstream Wine provides, and what Napoleon must implement

| Concern | Upstream Wine | Napoleon |
| --- | --- | --- |
| PE loader, `ntdll`, `kernel32`/`user32`/`gdi32`, `.NET`-free runtime | Provided | Nothing for a plain Win32 title | **DOCUMENTED** (upstream Wine scope) |
| PE 32/64-bit split | `--enable-archs=…` chooses; a pure x86-64 build cannot run a 32-bit PE | Must state `windowsArchs` truthfully in the profile | **VERIFIED** (VIctory's own configure uses `--enable-archs=x86_64`) |
| Windows→macOS process/threading | `wineserver` + `ntdll` unix side | Two patches VIctory carries are about Wine itself, not D3D (free-address search, view indexing); a Napoleon runtime should carry the same fixes deliberately | **VERIFIED** (`tools/macos/patches/`) |
| D3D12 | Wine ships `d3d12`/`dxgi` as *builtin* stubs that forward to a host D3D12 provider | Napoleon must decide which provider, and must not ship D3DMetal | **DOCUMENTED** §2.5 |
| Xbox GDK platform APIs | **Absent** | Entirely Napoleon's compatibility layer | **VERIFIED** |
| GDK package/licence resolution | **Absent** | Napoleon's | **VERIFIED** |
| Prefix creation and registry | `wineboot`, `system.reg`, `user.reg`, `userdef.reg` | Napoleon must decide policy, not reimplement the registry | **VERIFIED** |
| Rosetta 2 execution | Works: an x86-64 Mach-O Wine runs under Rosetta | Napoleon must record `translation: .rosetta2` and validate it | **VERIFIED** (`clang -arch x86_64` test binary exited 42) |

### 15.48.6 Xbox GDK requirements observed in the title's own logs

From the recorded sessions (all **VERIFIED** by grep of Napoleon's session logs, which are the only evidence this audit used):

- Package root: `VICTORY_PACKAGE_ROOT=/tmp/gta-root`, holding 63 files/symlinks of the game package; the title opens
  `G:\movies.rpf` and ~96 `dstorage` file opens per session.
- Licence: the `core_licenses` package device is required and is referenced as absent in the preserved fixture
  (`/tmp/d3dm42/gta-root` has `core_licenses` missing and 63 dangling `~/Documents/Data` links).
- Platform objects actually exercised: `xgameruntime` (2 messages), `xuser` (1 on 12-03), `gameinput` (5–7), `xmem` (1–3),
  `kernel`, `files`, `display`, `net`, `lifecycle`, `dstorage`, `tls`. The title also allocates through `XMemAlloc` and
  page maps through `map_alias` into its D3D12.X device, so memory-API compatibility is part of the layer.
- Graphics: the D3D12.X device vtable, slot `0x1b8`/`0x1c8`, native pipeline creation, and the host presenting to a
  1280×720 or 3840×2160/4096×4096 window.
- Input: the layout parser reads console metadata holding six words after an unpadded semantic name (POSITION, COLOR,
  TEXCOORD); the old binary forced semantic index 0 and lost the last word.
- Resolution: the title itself decides between "settings' output size applied" and its own 2/3 render scale; Napoleon
  cannot currently override that, and the difference matters (15.48.3).

### 15.48.7 Wine build readiness for 11.23

Planned pin, unchanged from `Docs/NAPOLEON_RUNTIME.md` §15.47.7 — no download was made and none was verified against the
current server this session: `wine-11.23.tar.xz` (2026-11-27, 44.8 MiB) from `https://dl.winehq.org/wine/source/11.x/`,
unpacked sources with SHA-512 `1b90677301529e9c3f6c00b7b663a93b3399867500a8a7c230c02a2a333edf869a999d08e2db31fb38c70481c09ce0ef6c0683d6a9ecb5b9e8342b2b4bdad4f5`,
signed by `wine-11.23.tar.xz.sign` (833 B) and covered by `sha512sums.asc`. Not present on this host.

| Prerequisite | State on this host | Verdict |
| --- | --- | --- |
| CPU translated x86-64 | Rosetta 2 runs an x86-64 Mach-O (`arch -x86_64` test binary exited 42) | **Ready** |
| Native clang | `/usr/bin/clang` is universal, `clang -arch x86_64` works; llvm/clang-23 also installed | **Ready** |
| make/libtool/flex/bison | `/usr/bin/make` (GNU Make 3.81), `/usr/bin/libtool`, `/usr/bin/flex`, `/usr/bin/bison` | **Ready** |
| Arm64 Homebrew only | `/opt/homebrew` (brew 7.0.18); **no** `/usr/local/bin/brew`; `pkg-config`, `x86_64-w64-mingw32-gcc`, `i686-w64-mingw32-gcc` are arm64 and cannot run under Rosetta ("Bad CPU type in executable") | **Blocker** |
| x86-64 dependency sources | VIctory's own `build-deps.sh` builds GMP 6.3.0, Nettle 3.10, GnuTLS 3.8.13, FreeType 2.14.3, SDL2 2.32.10 from source for x86_64 with pinned SHA-256s, precisely because "Homebrew on Apple Silicon only ships arm64 builds" | **Ready** (script exists, not run here) |
| 32-bit PE support | Nothing built or verified for `i686` | **Not claimed** |
| Reference host | GTA VI runs at all on an M1 Pro with 16 GB; the patched-Wine source is verified against an M3 Max/macOS 27.2.1 report | **Unknown** |
| Free space | `/` 494 GB, 17 GB used, **222–239 GiB available**; the pinned plan wants ≥64 GiB to start and aborts below 5 GiB | **Ready** (no second volume needed) |
| Memory | 16 GiB unified; a Wine link is the peak | **Expected adequate** |
| Sources | `wine-11.23.tar.xz` absent; no `gpg` for the signature | **Blocked until download** |

**Verdict:** the build is *not* blocked by space or by a missing compiler, as the earlier plan assumed. It is blocked by
the x86-64 *build tool*, i.e. `pkg-config` (and, if cross-building Windows DLLs, `x86_64-w64-mingw32-gcc`) which exist on
this host only as arm64. The remedy is a small x86-64 toolchain prefix (a source build of `pkgconf`, or an x86-64
Homebrew under Rosetta) referenced by `PKG_CONFIG_PATH`/`HOSTCC`, plus the five dependency tarballs above. The mission
rule stands: do not download or build anything during this audit.

### 15.48.8 Storage and toolchain blockers

1. **No x86-64 developer tools.** Measured this session: `/opt/homebrew/bin/pkg-config --version` fails under
   `arch -x86_64` with `Bad CPU type in executable`; the same for both mingw compilers. Rosetta cannot translate an
   arm64 executable, so no amount of `arch -x86_64` fixes this.
2. **No `gpg`, no `winetricks`, no Keka, no `bzip2`.** Source verification must therefore be by hash and by `tar` only,
   and installing Windows dependencies cannot use winetricks today.
3. **No second volume cheaply available.** `/dev/disk5s1` (931 GB, 208 GB used) holds the game and must not be written
   to; `/Users/apple/Documents` and `/tmp` are on the same internal volume. With 222–239 GiB free, a 20–25 GiB Wine build
   plus its dependencies fits, provided the plan keeps the ≥32 GiB start / 5 GiB stop rule.
4. **No verified source yet.** `wine-11.23.tar.xz` is absent, and nothing was fetched, so the pin's availability is from
   `Docs/NAPOLEON_RUNTIME.md` and not re-verified here.
5. **No provenance for either VIctory checkout.** Neither `/Users/apple/Documents/VIctory-macOS-main` nor
   `/Users/apple/Documents/VIctory-macOS-halfwave50-main-mac` has `.git`, so which upstream revision produced each
   `victory.exe` cannot be established from this host. A Napoleon runtime must record `sourceURL` + `sourceSHA256` for
   this reason alone.
6. **The new runtime core cannot select a runtime at launch yet.** It exists and validates; nothing calls it from a
   backend, and `PrefixRecord.dllOverrides` has no consumer. Wiring that is code, not audit.

### 15.48.9 Safe next milestone

The smallest step that produces new information without risking the recorded state:

1. **Lock the observable in Napoleon, not in VIctory** (code only, no run). Record output size, render scale,
   environment and runtime ID in `LaunchHistory`/session metadata, so a later comparison cannot again mix a 1280×720 run
   with a 2560×1440 run. This is the direct consequence of 15.48.3 findings 1 and 4.
2. **Make the runtime core the launch authority** (code only, no run): `ExecutionManager` asks `RuntimeStore` for the
   runtime a prefix records, passes it to `RuntimeEnvironment`, and `WineBackend` uses that runtime's binary. The store
   already validates it; only the call is missing.
3. **Then, and only with an explicit operator decision, one comparative run**: the current halfwave50 target versus the
   preserved old target `876014ef…`, both at one fixed output size, both with `VICTORY_LOG=info`, capturing the first
   bind, draw counts, dropped pipelines and crash offset. That single run would separate H1/H2 from H3.
4. **In parallel and independent of the game: build the pinned Wine 11.23 runtime skeleton** — the five x86-64
   dependency libraries first, then configure with the plain upstream flags (`--enable-archs=x86_64 --without-x
   --without-wayland` …), publish it with `RuntimeStore.publish`, and validate L0–L2. Doing this once turns the store
   from a tested library into a real runtime, and needs only the toolchain work in 15.48.8.

What must **not** be the next milestone: another caption/slot experiment against the assert, a diagnostics rebuild of
VIctory, or a forced `VICTORY_STUB_DEVICE_QUERY`. Each was already rejected earlier in this document.

### 15.48.10 Preservation and evidence

- This section is an **append**: §0–§15.44 and everything before this heading are byte-identical. Before this append
  `RESEARCH.md` was 7,125 lines, 518,004 bytes, MD5 `a289ce9ffef5252e14ca391360e9c01c`, SHA-256
  `30e6c8bf1ca1f68422ec116e6ad2dec88f8849736c36b166b5d2305e0f491770`; the 4,507-line prefix was
  `e3c423a887ada1c88a7cd7c24c18d876`, the 4,725-line prefix `0f5b9c7fc55b1f7425e7f7ecc2bff424`, the 5,073-line
  prefix `3a4c6e64441f8960061870429d2c2fe4`, and the 6,689-line prefix `e69500770f450d120eb58b0ac4c785fa`.
- **No game run.** No launcher, no Wine process, no VIctory build, no capture was started; no Wine prefix, D3DMetal file,
  game file, registry file or saved preference was written; no download and no build was performed.
- **Baseline preserved.** Napoleon keeps `HEAD 6577efd`, its 5 modified and 6 untracked paths, and its stashes; both
  VIctory checkouts are unmodified by this audit.
- **Evidence copies.** The two sessions this audit quotes most are copied byte-for-byte to `/tmp/d348-12-03T09-15-26Z-28E22756.{stderr,stdout}.log`
  (`629d782b…` / `d45b3ae8…`) and `/tmp/d348-12-05T14-26-35Z-576891D0.{stderr,stdout}.log` (`bebc83df…` / `afb69835…`)
  so the numbers in 15.48.3 remain checkable after the log rotation.
- **No commit and no push.**



## §15.49 — Runtime Authority and Reproducible Launch Metadata

§15.48 audited the architecture. This section is the first integration milestone: `NapoleonRuntime` stopped being a
library that sits beside Napoleon and became the thing Napoleon asks before it starts a Wine process. It also gives
every launch attempt a record detailed enough to tell two different test conditions apart. It starts no game, builds
nothing, downloads nothing, installs nothing, and does not touch VIctory.

### 15.49.1 What changed, and what deliberately did not

Changed:

- **A runtime authority sits in front of every ordinary Wine launch.** `ExecutionManager` resolves a runtime identity
  before a backend is called, and hands that identity to the backend. The backend may not search the filesystem for a
  different one.
- **Backends are no longer self-selecting.** `LaunchBackend` now takes a `RuntimeSelection` argument. `WineBackend`
  executes exactly the binary authority named; `XboxGDKBackend` refuses any selection that is not an Xbox GDK one;
  `GamePortingToolkitBackend` refuses anything but a graphics-translation selection.
- **Every launch attempt carries reproducible metadata**: backend, runtime identity and version, Windows guest
  architecture, graphics strategy with its verification state, prefix identity, macOS version and host architecture,
  resolution and render scale when they are actually known, a redacted environment summary, a timestamp, and the
  outcome.
- **Two new files for metadata** (`LaunchMetadata.swift`, `LaunchMetadataFactory.swift`), three for authority
  (`RuntimeSelection.swift`, `RuntimeResolver.swift`, `RuntimeAuthority.swift`), and one test file.
- **`napoleon runtime resolve [arch]`** — a read-only CLI command that prints the decision authority would make, or the
  typed reason it refuses. Nothing is started.
- **A read-only authority row in Settings** showing which runtime an ordinary Wine launch would use, or why none can.

Unchanged, on purpose:

- **The Xbox GDK path.** GTA VI is still never routed through `WineBackend`. A GDK selection carries no Wine identity at
  all, and a Wine selection of any kind cannot make a GDK title launchable — `XboxGDKBackend` refuses it, and
  `WineBackend.canLaunch` still rejects a console executable.
- **VIctory's ownership of its own launcher.** No VIctory file was read, rebuilt, modified or executed.
- **No silent fallback anywhere.** Selecting a runtime is now a decision that either succeeds with a named identity or
  fails with a stated reason.

### 15.49.2 The selection rule

Resolution order for an ordinary Wine launch, implemented once in `RuntimeResolver` and reachable only through
`RuntimeAuthority`:

1. **An explicit selection wins, and is never substituted.** Stored as `napoleon.runtimeSelection`, either a runtime ID
   (`wine-<ver>-<PROFILE>-napoleon.<rev>.<hash8>`) or a binary path (`wine-bin:<path>`). If the named runtime is
   missing, damaged, unvalidated, or the wrong architecture, the launch is refused. A "better" neighbouring runtime is
   never chosen in its place, because that would make the user's choice meaningless and the launch unreproducible.
2. **A unique channel pointer is authoritative** — but only when exactly one channel names a runtime. Two channels
   naming two different runtimes is precisely the ambiguity being refused, so it is not quietly resolved by channel
   order.
3. **A single eligible runtime** is selected. "Eligible" means: validated at least to L1, a `ready` catalog entry, an
   upstream Wine installation (not a redistributable-only tree), a host architecture the machine can actually execute
   (native arm64, or x86_64 with Rosetta present), and a Windows guest architecture covering the executable's PE
   format.
4. **Anything else is refused** with a typed `RuntimeAuthorityError` whose message names the candidates, so the answer
   is the same on every run and explains itself.

A discovered, non-managed Wine installation (Homebrew, CrossOver, Whisky) is **never** picked implicitly. It is reachable
only through an explicit `wine-bin:` choice, and then it is marked as unvalidated (`profileValidated == false`) rather
than being given a validation it never received.

Determinism was tested directly, not assumed: the same set of runtimes installed in different directory-creation orders
resolves to the same identity, because the tie-break is the runtime ID and the store root is read through
`RuntimeStorePaths.resolve` rather than guessed.

### 15.49.3 The four launch routes, kept apart

| Route | Selection architecture | Runtime owner | What may be launched |
| --- | --- | --- | --- |
| Native macOS | `.native` | none (no runtime identity) | Mach-O arm64/x86_64 executables |
| Ordinary Wine | `.wine` | `RuntimeStore` + authority | PE executables whose imports Wine can resolve |
| Graphics translation | `.graphicsTranslation` | GPTK, with a user-supplied D3DMetal | PE titles needing D3DMetal |
| Xbox GDK | `.xboxGDK` | VIctory (patched CrossOver Wine + D3DMetal) | GDK console/title packages |

These are four identities, not one ladder. Selecting an upstream Wine runtime changes nothing about the GDK route, and
the code enforces that rather than merely documenting it: `WineBackend` throws for a `.xboxGDK` selection and
`XboxGDKBackend` throws for a `.wine` selection. The tests assert both directions.

### 15.49.4 Graphics strategy identity

`GraphicsStrategy` records *which* Direct3D implementation a launch used and *whether its components were actually
found*: `wineBuiltin` (Wine's own D3D, always present when the runtime is valid), `userSupplied` (a D3DMetal or other
layer the user provides), `napoleonManaged`, and `unknown`. A strategy identifier inside a manifest is not evidence:
`GraphicsStrategyDescriptor.resolve(componentsFound:)` marks a strategy unusable when no component was verified, and the
launch is refused before it starts. Napoleon bundles, copies, downloads and redistributes nothing — it only records what
it found on this machine and who supplied it.

### 15.49.5 The launch record

`LaunchRecord` gained optional fields, all `nil` when genuinely unknown:

`architecture`, `runtimeOrigin`, `runtimeID`, `runtimeUpstreamVersion`, `runtimeProfileName`, `runtimeHostArch`,
`runtimeWindowsArchs`, `runtimeTranslation`, `graphicsStrategyID`, `launchCondition`, `environmentSummary`.

`LaunchCondition` holds the test-condition fields: `graphics`, `render` (width, height, render scale), `macOSVersion`,
`hostArchitecture`, `rosettaAvailable`, `environment`, and `unknownNotes` explaining anything that could not be measured.

Three properties are deliberate:

- **Unknown stays unknown.** An unmeasured resolution is recorded as unknown and explained in `unknownNotes`; it is never
  filled with a guessed window size or a default display mode.
- **Different resolutions are different conditions.** `RenderConfiguration.isComparable(to:)` returns false when the
  resolution or the render scale differs, so a 1280×720 record and a 2560×1440 record can never be mistaken for a
  repeated measurement. This is the concrete lesson of §15.48.3, where two runs of the same title at different
  resolutions produced different binaries and a different conclusion.
- **Records are redacted at construction.** `LaunchEnvironmentRecord` copies an allow-list (`WINEPREFIX`,
  `WINEDLLOVERRIDES`, `WINEDEBUG`, `WINEESYNC`, `WINEFSYNC`, `WINEARCH`, and the `NAPOLEON_*` markers), redacts any value
  whose key looks sensitive, and summarises everything else as a count plus variable *names* only. A credential cannot
  reach a history file, a log or a bug report through this path.

Records written before this section still decode: every new field is optional, and an old record reports its runtime as
unknown rather than inventing one (tested).

### 15.49.6 Refusals are recorded, not just thrown

A refused launch now persists a `failedToStart` record carrying the reason, so a failure is visible in history instead of
appearing as "nothing happened". During implementation this exposed two real gaps, both fixed: the backend-readiness check
threw before any record existed, and the authority path relied on Foundation bridging `errorDescription` from a
non-Objective-C error enum — which it does not do reliably — so the typed description is composed explicitly at the
catch site.

### 15.49.7 Test results

Safe suite only: `Scripts/run_safe_tests.sh`. Before execution the selection was validated with `--check`, which printed
every selected name and confirmed that all discovered safe tests are allowlisted and that zero `testReal*` tests were
selected.

```
Discovered safe tests: 157   Excluded testReal*: 4   Selected (allowlist): 157
Executed 157 tests, with 0 failures (0 unexpected)
```

28 new specifiers, in isolated `NSTemporaryDirectory` fixtures, no real prefix and no real game file:

- `RuntimeResolverTests` (13): single eligible runtime selected; selection independent of directory order; channel
  pointer picks one deterministically; explicit selection wins and is never substituted; explicit selection of an
  unusable runtime refused; missing runtime reported honestly; corrupt runtime never launchable; architecture mismatch
  refused; profile mismatch refused; Rosetta unavailable refuses an x86_64 runtime; discovered installation needs an
  explicit choice; explicit binary path outside detection refused; redistributable-only runtime is not a usable
  installation.
- `LaunchMetadataTests` (7): resolution and render scale distinguish conditions; record carries separate runtime/backend/
  graphics identities and survives JSON round-trip; older records without metadata still decode; environment redacted and
  never copied verbatim; unknown metadata stays unknown; a named graphics strategy is not assumed available without
  verified components; launch condition records host facts and notes unknowns.
- `RuntimeAuthorityIntegrationTests` (4): authority refuses a launch against an empty store; a refused Wine launch is
  recorded with a reason; Windows guest arch comes from the PE header; a native selection carries no Wine identity.
- `XboxGDKSeparationTests` (4): the Wine backend refuses GDK and native selections; the Xbox backend refuses an ordinary
  Wine selection; a GDK selection names no Wine runtime; a console executable never routes to Wine.

Two previously existing `XboxGDKBackendTests` needed updating because the backend signature changed; they now pass a
GDK selection explicitly, which is the honest default for that backend. All other existing tests passed unchanged.

Build: `swift build` complete with no errors; `swift build --build-tests` complete. The app binary was started once and
remained running for 8 seconds with an empty error log, then was terminated; no game was launched.

CLI behaviour against a temporary store root (all exits are explicit):

```
$ NapoleonCLI runtime resolve --root <empty temp dir>
Runtime authority: no runtime can launch this executable.
  Code:        no-installed-runtime
  Reason:      No Napoleon-managed runtime matching Windows x86_64 is installed. Install one with the runtime store;
               Napoleon will not guess a Wine installation.
$ NapoleonCLI runtime status --root <empty temp dir>     # unchanged
```

### 15.49.8 What is still not integrated

This milestone makes authority *consulted*. It does not yet make the whole product consistent with it:

- **`RuntimeManager` still performs its own detection** for the UI's installation list, and `napoleon.runtimeSelection`
  is not yet surfaced in the Runtime Manager screen (only in Settings, read-only plus a "Use automatic" reset). Both read
  the same store, so they cannot disagree about what is installed, but the UI does not yet let a user *pick* a stored
  runtime instead of typing a binary path.
- **Launch records do not capture resolution automatically.** `RenderConfiguration` is recorded when the caller knows it;
  nothing measures the window the game actually created. The field and the comparison rule exist and are tested; the
  producer does not yet exist, so in practice most records will honestly say "unknown".
- **Graphics strategy verification is per-launch, not per-store.** A D3DMetal supplied for GPTK is verified at launch
  time; the runtime store has no notion of a runtime's graphics strategy yet.
- **No runtime can be installed or built from inside Napoleon.** The store can list, validate and now resolve; it cannot
  obtain a runtime. On this machine the store is empty, so every ordinary Wine launch is correctly refused.

### 15.49.9 Preservation

- Napoleon remains at `HEAD 6577efdf6adc16a284accd30e21d2694c9111464` on `main`. Nothing was reset, cleaned, checked out,
  stashed or overwritten; the five modified files present before this section are still modified, and the pre-existing
  untracked files (`Docs/`, `Scripts/run_safe_tests.sh`, `Scripts/safe-tests.txt`, `GPTKDetectionTests.swift`,
  `NapoleonRuntimeTests.swift`) are intact.
- Files this section added: `RuntimeSelection.swift`, `RuntimeResolver.swift`, `RuntimeAuthority.swift`,
  `LaunchMetadata.swift`, `LaunchMetadataFactory.swift`, `RuntimeAuthorityTests.swift` (1,813 lines). Files it modified:
  `LaunchBackend.swift`, `NativeMacBackend.swift`, `WineBackend.swift`, `XboxGDKBackend.swift`, `ExecutionManager.swift`,
  `LaunchHistory.swift`, `RunningGame.swift`, `RuntimeCommand.swift`, `AppState.swift`, `SettingsView.swift`,
  `XboxGDKBackendTests.swift`, `Scripts/safe-tests.txt`.
- **No game run.** No launcher, no Wine process, no build, no download, no install; no Wine prefix, D3DMetal file, game
  file or real stored preference was written; every test fixture lives in a temporary directory that is removed.
- **This appendix is byte-preserving.** `RESEARCH.md` was 7,433 lines, 546,647 bytes, SHA-256
  `13390b400d3ae6ac3cbc0fc9f2f72bf8453f11dbde44f567b0fde7e648e10bca`; the 4,507-line prefix was `e3c423a8…`, the
  4,725-line prefix `0f5b9c7f…`, the 5,073-line prefix `3a4c6e64…`, the 6,689-line prefix `e6950077…`, and the
  7,125-line prefix `a289ce9f…`, all unchanged after the append.
- **No commit and no push.**

### 15.49.10 Next smallest safe milestone

Let the user *choose* a store runtime, and make the runtime manager screen the single place that shows authority.

Concretely: add `runtime select <id>|--auto` to the CLI and a picker to the Runtime Manager listing eligible runtimes
with their state, writing through the already-tested `RuntimeAuthority.setStoredSelection`; make `RuntimeManager` report
the authority decision instead of its own recommendation; and extend the read-only authority row from Settings into that
screen. It touches no launch path, starts nothing, needs no runtime to be installed, and is verifiable entirely by the
safe suite plus CLI output on a temporary store root. It is the prerequisite for the milestone after it — producing real
resolution measurements — because a test condition can only be reproduced once the user can reproduce the runtime.

## §15.50 — Runtime Selection UX, CLI Authority, and Persistent Preferences

§15.49 made the authority be *consulted*. §15.50 makes it throw control to the user: a runtime can now be chosen
explicitly from the CLI and from the Runtime Manager screen, the choice is persisted through one tested writer, and
every screen reports what the authority decided instead of what the screen thinks ought to happen. It installs
nothing, builds nothing, downloads nothing, starts no game and does not touch VIctory, Whisky, CrossOver or any prefix.

### 15.50.1 What the user can now do

```sh
# what is installed, and every fact needed to choose between them
./.build/debug/NapoleonCLI runtime list
./.build/debug/NapoleonCLI runtime list --json

# why one runtime can or cannot be chosen
./.build/debug/NapoleonCLI runtime inspect wine-11.23-REFERENCE_X86_64-napoleon.1.abcdef12

# store an explicit choice (validated before anything is written)
./.build/debug/NapoleonCLI runtime select wine-11.23-REFERENCE_X86_64-napoleon.1.abcdef12

# forget the choice and go back to the automatic policy
./.build/debug/NapoleonCLI runtime select --auto

# what would launch right now, and why (nothing is started)
./.build/debug/NapoleonCLI runtime resolve
./.build/debug/NapoleonCLI runtime resolve --json
```

`list` prints, per runtime: runtime ID, display name, upstream version, profile, host architecture, the Windows
guest architectures it covers, validation state, readiness, eligibility and its reason, whether it is the explicitly
selected runtime, and whether it is the one that resolves now. Those five words are kept distinct on purpose —
**installed** (a directory exists), **validated** (the store last verified it), **eligible** (it satisfies this
launch's requirement), **selected** (the stored preference names it), **resolved** (authority would use it now). A
runtime can be installed and still ineligible, and the listing says why (`why not: Not validated`, `why not: Damaged
installation`, `why not: Needs Rosetta 2`).

On this machine the store is empty, so all of these are honest refusals:

```text
$ NapoleonCLI runtime list
No runtimes installed in /Users/apple/Library/Application Support/Napoleon/Runtime/NapoleonRuntime

$ NapoleonCLI runtime resolve
Runtime authority (ordinary Wine launches)
  Store:       /Users/apple/Library/Application Support/Napoleon/Runtime  (default location)
  Requirement: Windows x86_64
  Selected:    automatic (no explicit preference)
  Resolved:    none
  Code:        no-installed-runtime
  Reason:      No Napoleon-managed runtime matching Windows x86_64 is installed. …
```

All CLI examples above were also exercised against a throwaway `--root` store, where `select` refuses an unknown ID
with `runtime-not-installed` and `--auto` succeeds without touching anything.

### 15.50.2 The Runtime Manager workflow

The **Napoleon Runtime** section now begins with a picker instead of a bare installation list:

1. **Selected** — the stored preference, exactly as stored (`Automatic` when there is none).
2. **Resolved now** — the runtime the authority would actually use, or the typed refusal with its code and reason.
3. **Automatic** — a row that clears the preference; its subtitle states what automatic policy would do right now
   (the single eligible runtime it would use, or that several are eligible and nothing may be guessed).
4. One row **per installed runtime**, with display name, version, profile, host architecture, validation state,
   readiness, eligibility, selection state and an "In use" badge for the resolved one. An ineligible runtime is shown,
   **disabled**, with its reason — it is never hidden, so an installed runtime cannot appear to have vanished.

Clicking a row runs one sequence and no other: validate → persist → refresh the store → re-read the authority report →
display it. The confirmation message is taken from the refreshed report, not from the click, so a failed write
produces "Selection refused — …" or "Selection could not be confirmed" rather than a success. On the next application
start the report is rebuilt from the persisted preference, so the choice survives a restart.

### 15.50.3 One writer, one report, no second resolver

- **No second selection algorithm.** `RuntimeResolver` still owns every eligibility rule. The new
  `RuntimeResolver.assessRuntimes(profileName:windowsArchs:)` does not re-implement them: it calls the existing
  `validateStoreCandidate(_:requirement:channel:)` once per candidate (sorted by runtime ID) and pairs each verdict
  with the refusal the resolver itself produced. `RuntimeSelectionReport` and the CLI render that; they do not decide.
- **One decision per screen.** `RuntimeAuthority.report(store:storedSelection:profileName:windowsArchs:rosettaAvailable:)`
  runs the real `resolve()` and returns the outcome *and* the per-candidate assessment from the same call, so the
  stored preference, the resolution and the candidate rows cannot disagree. It never throws: a store failure becomes a
  `.storeUnavailable` refusal shown to the user.
- **Validate before writing.** `RuntimeAuthority.validatedSelection(_:…)` resolves the requested value without writing,
  and `persistSelection(_:previous:defaults:)` writes and then *reads back*, restoring the previous value and throwing
  `.selectionNotPersisted` if the read-back disagrees. `select --auto` / "Automatic" removes the key and verifies its
  absence. Nothing is ever reported as selected before it is stored.
- **The choice is never substituted.** If the selected runtime is uninstalled later, resolution refuses with
  `runtime-not-installed` while the preference remains — the UI shows the refusal and the remaining eligible runtimes,
  never a quietly different runtime. Choosing a value that is not a runtime ID is refused as
  `explicit-selection-not-found` before the store is consulted.
- **Channel pointers and ambiguity.** A channel pointer is authoritative only when exactly one channel names an
  eligible runtime. Two channels naming two runtimes, or several eligible runtimes with no pointer, is refused — and
  §15.50 gave that refusal its own typed case, `RuntimeAuthorityError.ambiguousSelection(candidates:detail:)`, with the
  stable code `ambiguous-selection` and the candidate IDs in the message. It used to be reported as
  `noInstalledRuntime`, which read like an empty store; the wording and candidate list are unchanged for existing
  callers. Filesystem order is never used anywhere.
- **Xbox GDK stayed separate.** `XboxGDKBackend` is untouched; GDK selections still carry no Wine identity, the Wine
  backends still refuse GDK and translation selections, and VIctory is neither read, rebuilt nor executed.

### 15.50.4 Persistence

The preference is the single key `napoleon.runtimeSelection` in `UserDefaults.standard`, written only by
`RuntimeAuthority.persistSelection` / `clearStoredSelection`, and read only by `RuntimeAuthority.storedSelection`. There
is no second settings store and no parallel record in the runtime catalog. Because Swift 6 strict concurrency forbids
passing `UserDefaults` into an actor-isolated method, the value is read on the caller side and passed in as `String?` —
which is also why every test can substitute a scratch `UserDefaults(suiteName:)` instead of the real preferences.

### 15.50.5 Eligibility and refusal rules applied to selection

`select <id>` refuses, without writing anything, when the runtime is: not a runtime ID at all
(`explicit-selection-not-found`), absent from the store (`runtime-not-installed`), never validated
(`runtime-validation-failed`), damaged (`runtime-damaged`), incomplete (`runtime-incomplete`), of the wrong profile or
host/guest architecture (`profile-mismatch`, `architecture-mismatch`, `windows-arch-unsupported`), needing an
unavailable CPU translation (`translation-unavailable`), lacking its binary (`binary-missing`), or a bare D3DMetal
redistributable that is not a complete runtime (`runtime-incomplete`). Ambiguous automatic situations are refused, never
broken by ordering. External Wine installations discovered on the filesystem remain **ineligible** — Homebrew, Whisky
and CrossOver installs are not silently adopted, and a `wine-bin:<path>` preference stays unvalidated.

### 15.50.6 Tests and exact results

The safe runner was not changed except to add positively named specifiers; `Scripts/run_safe_tests.sh --check` validates
the list without running anything. Current state:

| Quantity | Value |
| --- | --- |
| Allowlist lines (`Scripts/safe-tests.txt`) | 184 (181 specifiers + 3 comment lines) |
| Discovered safe tests | 181 |
| Selected / passed | 181 / 181 |
| Failures | 0 |
| `testReal*` excluded | 4 |
| `testReal*` in allowlist | 0 |
| Bare `swift test` / `--skip` used | never |

New tests added by §15.50 (23 scenarios, all fixture-based, every temporary directory and scratch preference
domain removed afterwards):

- `RuntimeSelectionCLITests` — parse (`select <id>`, `select --auto`, and the four malformed forms), select an
  eligible runtime and persist it, the preference surviving a restart-equivalent fresh store actor, `--auto` clearing
  the key without touching the runtime, unknown IDs, malformed values, unvalidated runtimes, damaged runtimes, an
  unsupported Windows architecture, a redistributable-only path, a selection that became unavailable, ambiguous channel
  pointers, an empty store, several eligible runtimes, and read-back verification of persistence.
- `RuntimeSelectionReportTests` — ineligible runtimes shown and disabled with a reason, stored preference kept
  separate from resolution, automatic reports naming their candidates, an unreadable store reported as a refusal,
  `inspect`, the five distinct states in `list` text and JSON, a failed change leaving the previous preference exactly
  as it was, and the picker's validate→persist→refresh workflow against the real persistence path.

One pre-existing test changed meaning rather than strength:
`RuntimeResolverTests.testSelectionDoesNotDependOnDirectoryOrder` previously expected the ambiguity to arrive as
`noInstalledRuntime`; it now expects `ambiguousSelection` and additionally pins the candidate IDs. No assertion was
weakened and no safety check was removed.

Build and smoke checks: `swift build` completes (`Build complete!`); `NapoleonCLI runtime list|resolve|select|inspect`
were run with `--root` on a temporary store and on the real (empty) default store, which only reads; and the app binary
was started and terminated after a few seconds without launching anything.

### 15.50.7 What is still not done

- **No runtime can still be installed or built from inside Napoleon.** Selection is now real, but on this machine it
  can only ever select nothing until a runtime exists.
- **Durability is still `UserDefaults`-level.** The write is verified by reading it back, not by `fsync`; a crash
  between write and read-back is out of scope (see §15.47.3).
- **The selection does not yet record *why* it was chosen.** There is no per-title runtime preference; a future
  milestone could store `(title → runtime)` overrides, which the resolver already has the shape to support.
- **External discovery remains deliberately unused by selection.** `wine-bin:` continues to work as before and stays
  unvalidated; nothing promotes a discovered install into an eligible one.

### 15.50.8 Preservation

- Napoleon remains at `HEAD 6577efdf6adc16a284accd30e21d2694c9111464` on `main`, with 0 stashes. Nothing was reset,
  cleaned, checked out or stashed; the 14 modified tracked files and 21 untracked paths recorded before §15.50 are all
  still present, and the 10 files this section touched are among them.
- **No game run, no Wine build, no download, no install, no VIctory rebuild.** No real Wine prefix, registry, Whisky,
  CrossOver or VIctory file was read or written; every test fixture is a temporary directory that is removed, and
  every preference write in tests used a scratch `UserDefaults` suite.
- **`RESEARCH.md` is byte-preserving.** It was 7,645 lines, 561,758 bytes (MD5 `d17f05f003a5cbc4bf8df633edadc808`)
  before this appendix; the 4,507-line prefix was `e3c423a8…`, 4,725 `0f5b9c7f…`, 5,073 `3a4c6e64…`, 6,689
  `e6950077…`, 7,125 `a289ce9f…`, all unchanged. Napoleon `RESEARCH.md`-adjacent docs updated:
  `Docs/NAPOLEON_RUNTIME.md` §15.50 and the README runtime paragraph.
- **No commit and no push.**

### 15.50.9 Next smallest safe milestone

Produce the first **real** resolution measurement, now that a runtime can be chosen reproducibly: a launch record that
captures the resolved runtime ID, the Windows guest architecture actually in use and the graphics strategy measured
from the window the game created, so two test conditions can be told apart rather than described. It continues to need
no runtime to be built for the code to be testable, and it touches no external installation.

## §15.29 — ScriptStore assert resolved as a mode-handle miss; the load stalls earlier (9 December)

Continuation of §15.28. The question was why the title trips the invalid-handle
assert at `image+0x29defb1` during load.

### What the assert actually checks

Disassembling the function that contains the call (not just the trap site) shows:

```
0x29de7a0  -> calls 0x2afeea0 -> 0x938930 (lea rax,[rcx+0xc8]; ret) on RVA 0xaae3b70
              stores a non-zero word at RVA 0x697ee34 (current-mode cache)
              then one ScriptStore map lookup;  miss returns 0x003fffff
0x29defa1  call 0x29de7a0
0x29defa6  mov eax,[rdi]           ; eax = returned handle
0x29defa8  not eax
0x29defaa  test eax,0x3fffff       ; non-zero unless handle == 0x003fffff
0x29defaf  jne 0x29defb2
0x29defb1  int3                    ; fires only on the miss sentinel
```

So the assert is *not* a lookup of `joaat("main")` (`0x27eb33d7`) against a store
that holds `0xb407af85`. `0x27eb33d7` is only the cache's initial value, and
`0xb407af85` is a tracked content id, unrelated to this lookup. The failing key is
whatever the mode manager reports; the assert fires when it reports nothing
(`0x003fffff`). §15.28's "maybe the key should be `Story000`" is rejected.

### The load now stops at a different, earlier check

With `VICTORY_STEP_OVER=0x29defb1,0x2afc8b0,0x29df437` the title no longer reaches
the mode assert. It dies at frame 128, 11 s after start, with
`unhandled exception 0x80000003 at victory-image-*.dll+0x1dac734` and a title crash
log reading `Game State: Game Init`, `Frame: 0`, `running script threads: 0`.

`0x1dac734` is the same idiom one level up:

```
0x1dac70d  lea rdx,[rip+0x4554ac8]  ; RVA 0x63011dc, guard string
0x1dac714  call 0x1d5ec00           ; returns a byte
0x1dac719  test al,al ; je 0x1dac735
0x1dac71d  mov rcx,[rip+0x6153dec]  ; RVA 0x7f00510
0x1dac72b  call 0x1d77d90           ; returns whether a value changed
0x1dac732  jne 0x1dac735
0x1dac734  int3
```

The hashes the enclosing function branches on (`0x461e92af`, `0x20789eeb`,
`0xe8046e9f`) have no printable preimage anywhere in the title image (joaat scan of
all strings of 4 to 64 characters), so this is not a script-function lookup and not
the orient-to-ground family.

### Diagnostics

`target/x86_64-pc-windows-gnullvm/release/victory.exe` was a release build; the
ScriptStore hooks live only in the `diag` build, which Napoleon does not resolve.
Swapping the diagnostics binary in for one comparison run reproduced the release
result byte for byte (same stall, same frame, same address), so on this path the two
builds agree and the host needs no further probe work here.

Also found: a stray `WINE=` in the app's environment makes Napoleon's own
compatibility validation refuse every launch ("no Wine at ..."). Napoleon launches
through `<checkout>/target/wine-cx/bin/wine` only; never export `WINE` for probes.

### Classification

- **VERIFIED:** `image+0x29defb1` is a mode-manager miss sentinel check; `0x29de7a0`
  is a mode handle, not a store key lookup.
- **VERIFIED:** the load stalls in `Game Init` before scripts start, at `0x1dac734`.
- **UNVERIFIED:** the menu, and every input path after the loading screens.
- **NEXT:** find the writer that should populate `[0xaae3b70]+0xc8`, and the value
  read at `0x7f00510` that `0x1d77d90` reports unchanged.
