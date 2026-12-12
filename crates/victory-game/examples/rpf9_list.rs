//! Read-only view of an RPF9 archive: lists the entries, extracts one, and
//! resolves shader digests through the SGD5 databases the archive holds.
//!
//! Usage: cargo run --example rpf9_list -- <archive> <tables.bin> <keys.bin>
//!          [digests.txt outdir] [--extract <index> <path>]

use std::collections::HashSet;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (archive_path, rest) = args.split_first().ok_or("usage: rpf9_list <archive> <tables.bin> <keys.bin> ...")?;
    let tables_path = rest.first().ok_or("missing tables.bin")?;
    let keys_path = rest.get(1).ok_or("missing keys.bin")?;
    let file = std::fs::read(archive_path).map_err(|e| format!("{archive_path}: {e}"))?;
    let tables = std::fs::read(tables_path).map_err(|e| format!("{tables_path}: {e}"))?;
    let keys = std::fs::read(keys_path).map_err(|e| format!("{keys_path}: {e}"))?;
    let tables = victory_game::rpf9::Tables::parse(&tables).ok_or("tables.bin: short")?;
    let keys: Vec<_> = victory_game::rpf9::keys(&keys).collect();
    let archive = victory_game::rpf9::Archive::open(&file, &tables, &keys).ok_or("no key opens the TOC")?;
    let h = archive.header;
    println!(
        "{}: payload_start {:?} split {:?} trailer {:?} archive_id {:016x} gen {:x}/{:x} version {:?} entries {:?} key_id {:08x} flags {:x} align {:x}",
        archive_path, h.payload_start, h.split, h.trailer_size, h.archive_id, h.gen_word, h.gen_const,
        (h.version_low, h.version_high), h.entry_count, h.key_id, h.flags, h.alignment
    );
    for entry in archive.entries() {
        println!(
            "entry {:3} offset {:#x} stored {:8} decoded {:8} flags {:#06x} name_hash {:?}",
            entry.index, entry.offset, entry.stored, entry.decoded, entry.flags,
            entry.name_hash.map(|n| format!("{n:08x}"))
        );
    }
    let mut rest = &rest[2..];
    if let Some(_) = rest.first().filter(|a| a.as_str() == "--extract") {
        rest = &rest[1..];
        let index: usize = rest.first().ok_or("--extract: index")?.parse().map_err(|_| "--extract: index")?;
        let out = rest.get(1).ok_or("--extract: path")?;
        let entry = archive.entries().find(|e| e.index == index).ok_or("--extract: no such entry")?;
        let bytes = archive.read(&entry).ok_or("--extract: entry does not decode")?;
        std::fs::write(out, &bytes).map_err(|e| format!("{out}: {e}"))?;
        println!("wrote {} bytes to {out}", bytes.len());
        return Ok(());
    }
    let (Some(digests_path), Some(out_dir)) = (rest.first(), rest.get(1)) else {
        return Ok(());
    };
    let text = std::fs::read_to_string(digests_path).map_err(|e| format!("{digests_path}: {e}"))?;
    let wanted: HashSet<Vec<u8>> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|line| {
            (0..line.len() / 2)
                .map(|i| u8::from_str_radix(&line[i * 2..i * 2 + 2], 16).ok())
                .collect::<Option<Vec<u8>>>()
                .ok_or_else(|| format!("bad digest {line:?}"))
        })
        .collect::<Result<_, _>>()?;
    std::fs::create_dir_all(out_dir).map_err(|e| format!("{out_dir}: {e}"))?;
    let mut found = 0usize;
    for entry in archive.entries() {
        let Some(data) = archive.read(&entry) else { continue };
        if !victory_game::sgd5::is_sgd5(&data) {
            continue;
        }
        for db in victory_game::sgd5::databases(&data) {
            for shader in db.shaders.iter().flatten() {
                let Some(bytes) = shader.record.unpack() else { continue };
                for digest in &wanted {
                    if bytes.windows(digest.len()).any(|w| w == digest.as_slice()) {
                        let path = format!("{out_dir}/{}.dxbc", digest.iter().map(|b| format!("{b:02x}")).collect::<String>());
                        std::fs::write(&path, &bytes).map_err(|e| format!("{path}: {e}"))?;
                        println!("resolved {} -> shader {:016x} {:?} ({} bytes)", digest.iter().map(|b| format!("{b:02x}")).collect::<String>(), shader.hash, shader.record.name, bytes.len());
                        found += 1;
                    }
                }
            }
        }
    }
    println!("resolved {found} of {} digests into {out_dir}", wanted.len());
    Ok(())
}
