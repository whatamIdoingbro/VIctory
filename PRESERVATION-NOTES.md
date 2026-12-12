# Preservation Notes

This repository preserves the **source, documentation, scripts and configuration**
of a VIctory development tree. It is **not** a runtime backup.

## What is NOT in this repository

Build output, Wine runtimes, Wine prefixes and diagnostic artifacts are
**excluded**. They are preserved in the Geonix archive:

```
/Volumes/Geonix/Napoleon-Archive/
  VIctory/A-halfwave50/VIctory-A-snapshot/   complete tree incl. target/ (15 GB)
  VIctory/B-macOS-main/VIctory-B-snapshot/   complete tree incl. target/ (1.0 GB)
  Runtime/Wine/wine-cx/                      standalone custom Wine 11.0 (934 MB)
  Runtime/Prefixes/wineprefix/               797 MB
  Runtime/Prefixes/wineprefix-play/          1.4 GB
  Runtime/D3DMetal/                          D3DMetal.framework (67 MB) + dxc
```

### Excluded paths here

| Path | Size | Why |
|---|---|---|
| `target/` | 15 GB (A) / 1.0 GB (B) | Rust build output + Wine runtime + prefixes; too large for Git, fully preserved on Geonix |
| `victory.toml` | 4 KB | Git-ignored by this project's own policy: local config holding your machine-specific paths |
| `AGENTS.md` | (A only) | Git-ignored by this project: "Private notes, kept out of the repository" |
| `.DS_Store` (x3) | 12 KB | macOS folder metadata noise |

## Restoring a working tree

1. Clone the branch you want (`preserved/halfwave50` or `preserved/macos-main`).
2. Restore `target/` from the matching Geonix snapshot directory.
3. For **preserved/macos-main** specifically: that tree has no Wine runtime of
   its own. Its `target/wine-cx` and `target/wineprefix-play` were **symlinks**
   into the halfwave50 tree, and it has no `wineprefix` at all. Restore the
   halfwave50 tree alongside it, or repoint the two links at
   `Runtime/Wine/wine-cx` and `Runtime/Prefixes/wineprefix-play`.
   The two prefixes are independent and must not be merged.
4. Recreate `victory.toml` from `victory.example.toml` and point it at your own
   game files (see the asset policy in `docs/asset-policy.md`).

## Provenance

Snapshotted 2026-12-12 from a local working tree that had no `.git` directory,
so no prior commit history exists. This is a fresh history whose single initial
commit captures that tree. Provenance commits at the top of the branch record
the exact file inventory and checksums.
