//! Read-only scan of an SGD5 shader database: per-stage record counts, the
//! first records' names/hashes, and which records match a digest list.
//!
//! Usage: cargo run --example sgd5_scan -- <sgd5.bin> [digests.txt]

use std::collections::HashSet;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: sgd5_scan <sgd5.bin> [digests.txt]")?;
    let file = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    let mut wanted = HashSet::new();
    let mut out_dir = None;
    if let Some(list) = args.next() {
        let text = std::fs::read_to_string(&list).map_err(|e| format!("{list}: {e}"))?;
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let bytes = (0..line.len() / 2)
                .map(|i| u8::from_str_radix(&line[i * 2..i * 2 + 2], 16).ok())
                .collect::<Option<Vec<u8>>>()
                .ok_or_else(|| format!("bad digest {line:?}"))?;
            wanted.insert(bytes);
        }
    }
    if let Some(dir) = args.next() {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{dir}: {e}"))?;
        out_dir = Some(dir);
    }
    let dbs = victory_game::sgd5::databases(&file);
    println!("file {} bytes, {} database(s), {} digests", file.len(), dbs.len(), wanted.len());
    for (n, db) in dbs.iter().enumerate() {
        println!("db {n}: start {:#x} end {:#x} effects {}", db.start, db.end, db.effects.len());
        for (slot, stage) in victory_game::sgd5::STAGES.iter().enumerate() {
            println!("  slot {slot} {stage}: {} shaders", db.shaders[slot].len());
        }
        let mut shown = 0;
        for (slot, stage) in victory_game::sgd5::STAGES.iter().enumerate() {
            for shader in &db.shaders[slot] {
                let ok = shader.record.unpack();
                if shown < 6 {
                    let first = ok.as_deref().map(|b| hex(&b[..b.len().min(12)])).unwrap_or_default();
                    println!(
                        "  {stage} hash {:016x} kind {:#x} rec_off {:#x} unpacked {:?} first {first} name {:?}",
                        shader.hash,
                        shader.record.kind,
                        shader.record.offset,
                        ok.as_ref().map(|b| b.len()),
                        shader.record.name
                    );
                    shown += 1;
                }
                if let Some(bytes) = &ok {
                    let tail = bytes.len().saturating_sub(16);
                    for w in &wanted {
                        if bytes.get(tail..) == Some(&w[..]) || bytes.windows(w.len()).any(|b| b == w.as_slice()) {
                            if let Some(dir) = &out_dir {
                                let _ = std::fs::write(format!("{dir}/{}.dxbc", hex(w)), bytes);
                            }
                            println!(
                                "MATCH {} slot {slot} {stage} hash {:#x} name {:?} at {:?}",
                                hex(w),
                                shader.hash,
                                shader.record.name,
                                bytes.windows(w.len()).position(|b| b == w.as_slice())
                            );
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
