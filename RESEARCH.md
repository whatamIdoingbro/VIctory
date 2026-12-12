# GTA VI on macOS via VIctory — Session Record

File: `~/Documents/VIctory-macOS-main/RESEARCH.md`

This file did not exist in the `VIctory-macOS-main` checkout. The root cause
recorded below is the one proved in
`~/Documents/VIctory-macOS-halfwave50-main-mac/RESEARCH.md` §15.24; it is
written here because that is where the launcher used for these runs lives.

## §1 — Configuration and result of this session

| Item | Value |
| --- | --- |
| Checkout | `~/Documents/VIctory-macOS-main` |
| `victory.exe` | release build, 102,285,312 bytes, rebuilt in place with `--features diagnostics` |
| Wine | patched CrossOver `wine-11.0`, x86-64 (Rosetta 2) |
| D3DMetal | 4.0 beta 3 |
| Prefix | `target/wineprefix-play` |
| Launch | `VICTORY_PACKAGE_ROOT=/tmp/gta-root sh tools/macos/victory.sh run --execute "/Volumes/Geonix/Games/GTA 6/game_scarlett_master.exe"` |

**VERIFIED:** with the corrected package root the title renders its own setup screen
(`ACCOUNT PICKER (Y) / PLAYER (A)`, window title `Americas`) at 29-30 fps and stays
alive past `frame=4096`, `draws=26624`, **0 exceptions**.

**BLOCKER:** input never reaches the title on this host. OS keyboard events were
delivered (`AXIsProcessTrusted=true`, `wine` frontmost) with no effect, and the
scripted paths `VICTORY_KEYS` / `VICTORY_KEYS_FILE` produced **no**
`a key was asked for` trace even from a `--features diagnostics` build. The title
never requests the input object because `0x1b8` is still `E_NOTIMPL` in this build.

## §2 — The one check that must be made first

If a run traps at `+0x1dac734`, the package root is missing the symlink
`pack/core_licenses/core_licenses_data.rpf`. The overlay holds **only symlinks**:

```sh
G="/Volumes/Geonix/Games/GTA 6"; OVL=/tmp/gta-root
mkdir -p "$OVL"; for f in "$G"/*; do ln -s "$f" "$OVL/$(basename "$f")"; done
rm "$OVL/pack"; mkdir -p "$OVL/pack"
for d in "$G"/pack/*; do ln -s "$d" "$OVL/pack/$(basename "$d")"; done
mkdir -p "$OVL/pack/core_licenses"
ln -sfn "$G/core_licenses_data.rpf" "$OVL/pack/core_licenses/core_licenses_data.rpf"
```

`/tmp` does not survive; this overlay must be rebuilt after every reboot.

## §3 — Correction to the offsets

This build maps the image itself, so offsets are image-relative. The earlier notes
show both `+0x1dac734` and `+0x29defb1`; this session did not pass the setup screens,
so it makes **no claim** about which site the post-Start trap is. Do not treat the
two numbers as different sites without a run that reaches Start.

## §4 — Next action

Implement `0x1b8` so scripted keys reach the title, then replay this configuration
with `VICTORY_KEYS` to reach Start.
