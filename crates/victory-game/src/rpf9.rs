//! \`RPF9\`: the engine's archive format. The 64-byte header is plaintext; the
//! table of contents from \`0x40\` to \`payload_start\` is a CBC ciphertext,
//! and the payload region runs to \`file.len() - trailer_size\`.
//!
//! \`\`\`text
//! header: "9FPR" (u32 0x5250_4639), u32 payload_start, u32 split,
//!   u32 trailer_size, u64 archive_id, u32 gen_word, u32 gen_const,
//!   u16 version_low, u16 version_high, u32 entry_count, u32 key_id,
//!   u32 flags, u32 alignment, 12 reserved bytes
//! toc:    CBC ciphertext of the column directory and the entry tables
//! \`\`\`
//!
//! The plaintext TOC starts with a directory of 24-byte column descriptors
//! \`{u64 id, u32 count, u32 offset, u64 stride}\` sharing one base. The
//! record table is found by scanning for \`count\` consecutive records whose
//! payloads lie inside the payload region and do not overlap (the directory
//! itself is located by its run of known column ids). A 24-byte record is
//! \`{u32 offset/16 | (flags bit 0 as bit 32), u32 flags, u64 stored/16,
//! u64 decoded}\`; a 20-byte record (the \`0xba18_...\` column) is
//! \`{u32 size_hint, u32 flags, u32 blocks, u32 offset_units, u32 aux}\` and
//! its payload starts 16 bytes past \`offset_units * 16\`.
//!
//! Payloads are either raw (stored exactly the decoded size padded to 16) or
//! a run of zlib streams, each part at most 64 KiB unpacked and each stream
//! starting at a multiple of 16. Only the payloads the caller asks for are
//! read, and every offset and size is bounds checked.
//!
//! The cipher and its key/tables are the game's own data: \`keys.bin\` is
//! \`n * 0x10F4\` bytes (\`{u32 magic, 60 u32 round keys, 16 x 256 S-boxes}\`)
//! and \`tables.bin\` is 0x5000 bytes (\`16 x 256 S-boxes, then 16 x 256 u32
//! T-tables\`). They are not shipped with this crate.

use miniz_oxide::inflate::{
    TINFLStatus,
    core::{DecompressorOxide, decompress, inflate_flags},
};

/// The first four bytes of an archive, little endian.
pub const MAGIC: [u8; 4] = [0x39, 0x46, 0x50, 0x52];
/// Size of the plaintext header.
pub const HEADER: usize = 0x40;
/// Size of a 24-byte record.
pub const RECORD: usize = 24;
/// Size of a compact (20-byte) record.
pub const COMPACT_RECORD: usize = 20;
/// The compact record column.
pub const COMPACT_SECTION: u64 = 0xba18_0afb_232d_1b4b;
/// The 24-byte record column.
pub const RECORDS: u64 = 0x33f7_0dfa_f2c5_0989;
/// The u32 name-hash column.
pub const NAME_HASHES: u64 = 0xb707_6b62_45d3_5fb5;
/// Every column id seen in a directory; used to find where it starts.
pub const COLUMN_IDS: [u64; 8] = [
    RECORDS,
    NAME_HASHES,
    0xba18_0afb_232d_1b4b,
    0x73bc_b72d_ce74_f11f,
    0xe0c1_2d7a_5d48_84c5,
    0xb6f5_bdb2_c66d_a2e9,
    0x2860_30a3_58a7_89fb,
    0x9045_6c0f_bc4d_5746,
];
/// Fixed CBC initialisation vector of the TOC.
pub const TAG_IV: [u8; 16] = [
    0xc1, 0x7a, 0xad, 0x4c, 0x53, 0xd6, 0x0e, 0xfa, 0xd6, 0x01, 0xd6, 0xae, 0xba, 0x5f, 0xc6, 0x0e,
];
/// No payload is allowed past this size, so a corrupt record cannot make us
/// allocate without bound.
const MAX_DECODED: u64 = 1 << 30;
/// Unpacked bytes per zlib stream.
const PART: usize = 64 << 10;

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}

/// The plaintext header of an archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub payload_start: u64,
    pub split: u64,
    pub trailer_size: u64,
    pub archive_id: u64,
    pub gen_word: u32,
    pub gen_const: u32,
    pub version_low: u16,
    pub version_high: u16,
    pub entry_count: u32,
    pub key_id: u32,
    pub flags: u32,
    pub alignment: u32,
}

impl Header {
    /// Reads the header of \`file\`, refusing one whose sizes do not fit it.
    pub fn parse(file: &[u8]) -> Option<Header> {
        if file.get(..4)? != MAGIC {
            return None;
        }
        let h = Header {
            payload_start: u64::from(u32_at(file, 0x04)?),
            split: u64::from(u32_at(file, 0x08)?),
            trailer_size: u64::from(u32_at(file, 0x0c)?),
            archive_id: u64_at(file, 0x10)?,
            gen_word: u32_at(file, 0x18)?,
            gen_const: u32_at(file, 0x1c)?,
            version_low: u16_at(file, 0x20)?,
            version_high: u16_at(file, 0x22)?,
            entry_count: u32_at(file, 0x24)?,
            key_id: u32_at(file, 0x28)?,
            flags: u32_at(file, 0x2c)?,
            alignment: u32_at(file, 0x30)?,
        };
        (HEADER as u64 <= h.payload_start
            && h.payload_start <= file.len() as u64
            && h.trailer_size <= file.len() as u64 - h.payload_start)
            .then_some(h)
    }

    /// Where the payload region ends (the trailer starts here).
    pub fn payload_end(&self, file: &[u8]) -> usize {
        (file.len() as u64 - self.trailer_size) as usize
    }
}

/// True if \`data\` starts with a zlib stream header.
pub fn zlib_head(data: &[u8]) -> bool {
    data.len() >= 2 && data[0] == 0x78 && u16::from_be_bytes([data[0], data[1]]).is_multiple_of(31)
}

/// The cipher's static tables.
#[derive(Clone, Copy)]
pub struct Tables<'a> {
    sboxes: &'a [u8],
    t: &'a [u8],
}

impl<'a> Tables<'a> {
    /// \`bytes\` must be the game's 0x5000-byte table file.
    pub fn parse(bytes: &'a [u8]) -> Option<Tables<'a>> {
        (bytes.len() >= 0x5000).then(|| Tables {
            sboxes: &bytes[..0x1000],
            t: &bytes[0x1000..0x5000],
        })
    }

    fn sbox(&self, table: usize, v: u8) -> u8 {
        self.sboxes[table * 0x100 + usize::from(v)]
    }

    fn tt(&self, table: usize, v: u8) -> u32 {
        let at = table * 0x400 + usize::from(v) * 4;
        u32::from_le_bytes(self.t[at..at + 4].try_into().unwrap())
    }
}

/// One round-key blob: 60 round keys and 16 output S-boxes.
#[derive(Clone, Copy)]
pub struct Key<'a> {
    round: &'a [u8],
    sboxes: &'a [u8],
}

impl<'a> Key<'a> {
    /// The size of one blob in \`keys.bin\`.
    pub const SIZE: usize = 0x10f4;

    /// \`bytes\` must be one 0x10F4-byte blob.
    pub fn parse(bytes: &'a [u8]) -> Option<Key<'a>> {
        (bytes.len() >= Key::SIZE).then(|| Key {
            round: &bytes[4..4 + 60 * 4],
            sboxes: &bytes[4 + 60 * 4..4 + 60 * 4 + 0x1000],
        })
    }

    fn rk(&self, i: usize) -> u32 {
        u32::from_le_bytes(self.round[i * 4..i * 4 + 4].try_into().unwrap())
    }

    fn out(&self, table: usize, v: u8) -> u8 {
        self.sboxes[table * 0x100 + usize::from(v)]
    }
}

/// Every key blob in \`file\` (\`n * 0x10F4\` bytes).
pub fn keys(file: &[u8]) -> impl Iterator<Item = Key<'_>> {
    (0..file.len() / Key::SIZE).filter_map(move |i| Key::parse(&file[i * Key::SIZE..]))
}

/// Decrypts one block of the TOC cipher: 13 rounds of four T-table lookups
/// per word, and the final byte permutation through the key's S-boxes.
pub fn decrypt_block(t: &Tables, key: &Key, input: &[u8; 16]) -> [u8; 16] {
    let mut w5 = u32::from_be_bytes([
        t.sbox(0, input[0]),
        t.sbox(1, input[1]),
        t.sbox(2, input[2]),
        t.sbox(3, input[3]),
    ]) ^ key.rk(0);
    let mut w6 = u32::from_be_bytes([
        t.sbox(4, input[4]),
        t.sbox(5, input[5]),
        t.sbox(6, input[6]),
        t.sbox(7, input[7]),
    ]) ^ key.rk(1);
    let mut w13 = u32::from_be_bytes([
        t.sbox(8, input[8]),
        t.sbox(9, input[9]),
        t.sbox(10, input[10]),
        t.sbox(11, input[11]),
    ]) ^ key.rk(2);
    let mut w4 = u32::from_be_bytes([
        t.sbox(12, input[12]),
        t.sbox(13, input[13]),
        t.sbox(14, input[14]),
        t.sbox(15, input[15]),
    ]) ^ key.rk(3);
    let mut rk = 5;
    let mut rnd = 0;
    let (mut w7, mut w9, mut w8, mut w10);
    let (b1, b2, b3) = loop {
        w7 = t.tt(10, (w13 >> 8) as u8)
            ^ t.tt(13, (w4 >> 16) as u8)
            ^ t.tt(0, (w5 >> 24) as u8)
            ^ t.tt(7, w6 as u8)
            ^ key.rk(rk - 1);
        w9 = t.tt(1, (w5 >> 16) as u8)
            ^ t.tt(14, (w4 >> 8) as u8)
            ^ t.tt(4, (w6 >> 24) as u8)
            ^ t.tt(11, w13 as u8)
            ^ key.rk(rk);
        w8 = t.tt(5, (w6 >> 16) as u8)
            ^ t.tt(2, (w5 >> 8) as u8)
            ^ t.tt(8, (w13 >> 24) as u8)
            ^ t.tt(15, w4 as u8)
            ^ key.rk(rk + 1);
        w10 = t.tt(9, (w13 >> 16) as u8)
            ^ t.tt(6, (w6 >> 8) as u8)
            ^ t.tt(12, (w4 >> 24) as u8)
            ^ t.tt(3, w5 as u8)
            ^ key.rk(rk + 2);
        let b1 = (w7 >> 16) as u8;
        let b2 = (w10 >> 8) as u8;
        let b3 = (w9 >> 16) as u8;
        if rnd == 0x0c {
            break (b1, b2, b3);
        }
        rnd += 2;
        w5 = t.tt(10, (w8 >> 8) as u8)
            ^ t.tt(13, (w10 >> 16) as u8)
            ^ t.tt(0, (w7 >> 24) as u8)
            ^ t.tt(7, w9 as u8)
            ^ key.rk(rk + 3);
        w6 = t.tt(1, b1)
            ^ t.tt(14, b2)
            ^ t.tt(4, (w9 >> 24) as u8)
            ^ t.tt(11, w8 as u8)
            ^ key.rk(rk + 4);
        w13 = t.tt(2, (w7 >> 8) as u8)
            ^ t.tt(5, b3)
            ^ t.tt(8, (w8 >> 24) as u8)
            ^ t.tt(15, w10 as u8)
            ^ key.rk(rk + 5);
        w4 = t.tt(6, (w9 >> 8) as u8)
            ^ t.tt(9, (w8 >> 16) as u8)
            ^ t.tt(12, (w10 >> 24) as u8)
            ^ t.tt(3, w7 as u8)
            ^ key.rk(rk + 6);
        rk += 8;
    };
    let idx = [
        (w7 >> 24) as u8,
        (w10 >> 16) as u8,
        (w8 >> 8) as u8,
        w9 as u8,
        (w9 >> 24) as u8,
        b1,
        b2,
        w8 as u8,
        (w8 >> 24) as u8,
        b3,
        (w7 >> 8) as u8,
        w10 as u8,
        (w10 >> 24) as u8,
        (w8 >> 16) as u8,
        (w9 >> 8) as u8,
        w7 as u8,
    ];
    std::array::from_fn(|i| key.out(i, idx[i]))
}

/// Decrypts a CBC chain of TOC blocks.
pub fn decrypt_cbc(t: &Tables, key: &Key, ciphertext: &[u8]) -> Option<Vec<u8>> {
    if ciphertext.is_empty() || !ciphertext.len().is_multiple_of(16) {
        return None;
    }
    let mut out = Vec::with_capacity(ciphertext.len());
    let mut prev = TAG_IV;
    for block in ciphertext.chunks_exact(16) {
        let input: [u8; 16] = block.try_into().ok()?;
        let mut plain = decrypt_block(t, key, &input);
        for (b, p) in plain.iter_mut().zip(prev) {
            *b ^= p;
        }
        out.extend_from_slice(&plain);
        prev = input;
    }
    Some(out)
}

/// The fields of a directory column descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Column {
    count: usize,
    offset: u64,
    stride: u64,
}

fn column(plain: &[u8], id: u64) -> Option<Column> {
    let at = memchr::memmem::find(plain, &id.to_le_bytes())?;
    Some(Column {
        count: u32_at(plain, at + 8)? as usize,
        offset: u64::from(u32_at(plain, at + 12)?),
        stride: u64_at(plain, at + 16)?,
    })
}

/// Where the column directory starts: the first run of at least two known
/// column ids at the 24-byte descriptor stride.
fn directory_start(plain: &[u8]) -> Option<usize> {
    let is_id =
        |at: usize| -> bool { u64_at(plain, at).is_some_and(|id| COLUMN_IDS.contains(&id)) };
    let mut best: Option<(usize, usize)> = None;
    for at in 0..plain.len().saturating_sub(24) {
        if !is_id(at) || (at >= 24 && is_id(at - 24)) {
            continue;
        }
        let mut run = 1;
        while at + run * 24 + 24 <= plain.len() && is_id(at + run * 24) {
            run += 1;
        }
        if run >= 2 && best.is_none_or(|(b, _)| run > b) {
            best = Some((run, at));
        }
    }
    best.map(|(_, at)| at)
}

/// Decodes a 24-byte record into \`(offset, flags, stored, decoded)\`.
fn decode(rec: &[u8]) -> Option<(u64, u32, u64, u64)> {
    let units = u32_at(rec, 0)?;
    let flags = u32_at(rec, 4)?;
    let stored = u64_at(rec, 8)?;
    let decoded = u64_at(rec, 16)?;
    let offset = (u64::from(units) | (u64::from(flags & 1) << 32)) * 16;
    (units != 0 && stored != 0).then(|| (offset, flags & !1, stored.saturating_mul(16), decoded))
}

/// Decodes a 20-byte compact record into \`(offset, flags, stored, decoded)\`.
fn decode_compact(rec: &[u8]) -> Option<(u64, u32, u64, u64)> {
    let _size_hint = u32_at(rec, 0)?;
    let flags = u32_at(rec, 4)?;
    let blocks = u64::from(u32_at(rec, 8)?);
    let units = u64::from(u32_at(rec, 12)?);
    let _aux = u32_at(rec, 16)?;
    (blocks > 1 && units != 0).then(|| (units * 16 + 16, flags, blocks * 16 - 16, 0))
}

/// One archive entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub index: usize,
    /// Absolute file offset of the stored payload (for compact records, past
    /// the 16-byte zero prefix).
    pub offset: u64,
    /// Stored bytes.
    pub stored: u64,
    /// Declared unpacked size (24-byte records).
    pub decoded: u64,
    pub flags: u32,
    pub name_hash: Option<u32>,
    compact: bool,
}

impl Entry {
    /// True if the payload is a run of zlib streams.
    pub fn is_zlib(&self, file: &[u8]) -> bool {
        !self.compact
            && file
                .get(self.offset as usize..)
                .is_some_and(|b| zlib_head(b))
    }
}

/// A parsed archive: the header, the decrypted TOC and the records located
/// in it. The payloads stay in \`file\`; only \`read\` touches them.
pub struct Archive<'a> {
    file: &'a [u8],
    pub header: Header,
    toc: Vec<u8>,
    records_at: usize,
    stride: usize,
    count: usize,
    record_column: u64,
    names_at: Option<usize>,
    names_count: usize,
}

impl<'a> Archive<'a> {
    /// Opens \`file\` with the given tables and the first key that yields a
    /// directory and record table whose payloads all fit the file.
    pub fn open(file: &'a [u8], tables: &Tables<'_>, keys: &[Key<'_>]) -> Option<Archive<'a>> {
        let header = Header::parse(file)?;
        let ciphertext = file.get(HEADER..header.payload_start as usize)?;
        for key in keys {
            let toc = decrypt_cbc(tables, key, ciphertext)?;
            if let Some(archive) = Archive::from_toc(file, header, toc) {
                return Some(archive);
            }
        }
        None
    }

    fn from_toc(file: &'a [u8], header: Header, toc: Vec<u8>) -> Option<Archive<'a>> {
        let start = directory_start(&toc)?;
        let end = file.len() as u64 - header.trailer_size;
        let records = column(&toc, RECORDS)?;
        let compact = column(&toc, COMPACT_SECTION);
        let (record_column, count, stride, col_offset) = if records.count != 0 {
            (
                RECORDS,
                records.count,
                usize::try_from(records.stride.max(RECORD as u64)).ok()?,
                records.offset,
            )
        } else if let Some(c) = compact.filter(|c| c.count != 0) {
            (COMPACT_SECTION, c.count, COMPACT_RECORD, c.offset)
        } else {
            return None;
        };
        if stride > 0x1000 || count > 1 << 22 {
            return None;
        }
        // The column offsets are relative to the directory's end.
        let dir_end = start + 24;
        let first = (dir_end as u64 + col_offset).next_multiple_of(8) as usize;
        let records_at = (first..)
            .step_by(8)
            .take_while(|&at| at + count * stride <= toc.len())
            .find(|&at| {
                let mut spans = Vec::with_capacity(count.min(1 << 12));
                for i in 0..count.min(1 << 12) {
                    let rec = &toc[at + i * stride..];
                    let decoded = if record_column == RECORDS {
                        decode(rec)
                    } else {
                        decode_compact(rec)
                    };
                    let Some((offset, _, stored, decoded)) = decoded else {
                        return false;
                    };
                    if offset < header.payload_start
                        || offset.saturating_add(stored) > end
                        || decoded > MAX_DECODED
                    {
                        return false;
                    }
                    spans.push((offset, stored));
                }
                spans.sort_unstable();
                spans
                    .windows(2)
                    .all(|w| w[0] == w[1] || w[0].0 + w[0].1 <= w[1].0)
            })?;
        let names = column(&toc, NAME_HASHES);
        let names_at = names.and_then(|n| {
            let at = (records_at as i128 + i128::from(n.offset) - i128::from(records.offset))
                .try_into()
                .ok()?;
            (at + n.count * 4 <= toc.len()).then_some(at)
        });
        Some(Archive {
            file,
            header,
            toc,
            records_at,
            stride,
            count,
            record_column,
            names_at,
            names_count: names.map_or(0, |n| n.count),
        })
    }

    /// The entry records, in the TOC's order.
    pub fn entries(&self) -> impl Iterator<Item = Entry> + '_ {
        (0..self.count).map(|index| {
            let at = self.records_at + index * self.stride;
            let rec = &self.toc[at..];
            let (offset, flags, stored, decoded) = if self.record_column == RECORDS {
                decode(rec).unwrap()
            } else {
                decode_compact(rec).unwrap()
            };
            let name_hash = self
                .names_at
                .filter(|_| index < self.names_count)
                .and_then(|at| u32_at(&self.toc, at + index * 4));
            Entry {
                index,
                offset,
                stored,
                decoded,
                flags,
                name_hash,
                compact: self.record_column != RECORDS,
            }
        })
    }

    /// The bytes an entry's payload unpacks to, or \`None\` if the stored span
    /// does not decode to its declared size.
    pub fn read(&self, entry: &Entry) -> Option<Vec<u8>> {
        let data = self
            .file
            .get(entry.offset as usize..entry.offset.checked_add(entry.stored)? as usize)?;
        if entry.compact {
            return Some(data.to_vec());
        }
        let decoded = usize::try_from(entry.decoded).ok()?;
        if decoded > MAX_DECODED as usize {
            return None;
        }
        if !zlib_head(data) && entry.stored == entry.decoded.next_multiple_of(16) {
            return data.get(..decoded).map(<[u8]>::to_vec);
        }
        if !zlib_head(data) {
            // An unidentified codec: report the stored bytes as they are.
            return Some(data.to_vec());
        }
        let mut out = Vec::with_capacity(decoded.min(1 << 26));
        let mut pos = 0usize;
        while out.len() < decoded {
            let part = data.get(pos..)?;
            let want = (decoded - out.len()).min(PART);
            let mut chunk = vec![0u8; want];
            let flags = inflate_flags::TINFL_FLAG_PARSE_ZLIB_HEADER
                | inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
            let (status, used, written) =
                decompress(&mut DecompressorOxide::new(), part, &mut chunk, 0, flags);
            if status != TINFLStatus::Done || written == 0 || used == 0 {
                return None;
            }
            out.extend_from_slice(&chunk[..written]);
            pos = (pos + used).next_multiple_of(16);
        }
        (out.len() == decoded).then_some(out)
    }

    /// The name hashes, when the archive has a column for them.
    pub fn name_hashes(&self) -> Vec<u32> {
        self.entries().filter_map(|e| e.name_hash).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_rejects_short_and_absurd_sizes() {
        let mut file = vec![0u8; 0x200];
        file[..4].copy_from_slice(&MAGIC);
        file[0x04..0x08].copy_from_slice(&0x100u32.to_le_bytes());
        let h = Header::parse(&file).unwrap();
        assert_eq!(h.payload_start, 0x100);
        assert_eq!(h.payload_end(&file), 0x200);
        file[0x0c..0x10].copy_from_slice(&0x1000u32.to_le_bytes());
        assert!(Header::parse(&file).is_none());
    }

    #[test]
    fn table_and_key_parsers_check_their_sizes() {
        assert!(Tables::parse(&[0u8; 0x4fff]).is_none());
        assert!(Tables::parse(&[0u8; 0x5000]).is_some());
        assert!(Key::parse(&[0u8; Key::SIZE - 1]).is_none());
        assert!(Key::parse(&[0u8; Key::SIZE]).is_some());
    }

    #[test]
    fn records_decode_offsets_sizes_and_the_flag_bit() {
        let mut rec = [0u8; RECORD];
        rec[..4].copy_from_slice(&0x1234u32.to_le_bytes());
        rec[4..8].copy_from_slice(&0xff01u32.to_le_bytes());
        rec[8..16].copy_from_slice(&3u64.to_le_bytes());
        rec[16..24].copy_from_slice(&0x1000u64.to_le_bytes());
        let (offset, flags, stored, decoded) = decode(&rec).unwrap();
        assert_eq!(offset, (0x1_0000_1234u64) * 16);
        assert_eq!(flags, 0xff00);
        assert_eq!(stored, 48);
        assert_eq!(decoded, 0x1000);
    }

    #[test]
    fn compact_records_start_past_the_prefix() {
        let mut rec = [0u8; COMPACT_RECORD];
        rec[..4].copy_from_slice(&7u32.to_le_bytes());
        rec[4..8].copy_from_slice(&0x40u32.to_le_bytes());
        rec[8..12].copy_from_slice(&4u32.to_le_bytes());
        rec[12..16].copy_from_slice(&0x200u32.to_le_bytes());
        rec[16..20].copy_from_slice(&9u32.to_le_bytes());
        let (offset, flags, stored, _) = decode_compact(&rec).unwrap();
        assert_eq!(offset, 0x2000 + 16);
        assert_eq!(flags, 0x40);
        assert_eq!(stored, 4 * 16 - 16);
    }

    #[test]
    fn zlib_head_matches_stream_headers() {
        assert!(zlib_head(&[0x78, 0x9c]));
        assert!(zlib_head(&[0x78, 0xda]));
        assert!(!zlib_head(&[0x78, 0x9d]));
        assert!(!zlib_head(&[0x44, 0x58]));
    }
}
