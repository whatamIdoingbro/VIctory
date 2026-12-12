//! Extract every compute shader's source container from an SGD5 database,
//! keyed by the digest in its DXBC `HASH` chunk (the id the console
//! compute pipeline's stage metadata carries at `+0x38`).
//!
//! Usage: cargo run --release --example sgd5_compute_sources -p victory-game -- <sgd5.bin> <out_dir>

use std::path::PathBuf;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The `HASH` chunk's 16-byte digest, bounds checked.
fn hash_digest(record: &[u8]) -> Option<&[u8]> {
    let count = u32::from_le_bytes(record.get(0x18..0x1c)?.try_into().ok()?) as usize;
    for i in 0..count {
        let at = u32::from_le_bytes(record.get(0x20 + i * 4..0x24 + i * 4)?.try_into().ok()?) as usize;
        let chunk = record.get(at..)?;
        let size = u32::from_le_bytes(chunk.get(4..8)?.try_into().ok()?) as usize;
        if chunk.get(..4) == Some(b"HASH") && size >= 20 {
            return chunk.get(8 + 4..8 + 20);
        }
    }
    None
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: sgd5_compute_sources <sgd5.bin> <out_dir>")?;
    let out = PathBuf::from(args.next().ok_or("usage: sgd5_compute_sources <sgd5.bin> <out_dir>")?);
    let file = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut total = 0usize;
    let mut written = 0usize;
    for db in victory_game::sgd5::databases(&file) {
        for shader in &db.shaders[5] {
            total += 1;
            let Some(record) = shader.record.unpack() else { continue };
            let Some(digest) = hash_digest(&record) else { continue };
            let name = format!("{}.dxbc", hex(digest));
            if std::fs::write(out.join(&name), &record).is_ok() {
                written += 1;
            }
        }
    }
    println!("compute shaders {total}, sources written {written} to {}", out.display());
    Ok(())
}
