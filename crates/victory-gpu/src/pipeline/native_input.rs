//! The input layout in a console native graphics pipeline's metadata.
//!
//! `DeserializeGraphicsPipelineStateX` carries a metadata blob whose input
//! layout starts at `+0x38` (its byte size), with the element count at
//! `+0x4c` and the first element at `+0x50`. Each element is the encoding
//! the engine also uses in the shader pack (`victory-game::shaderpack`):
//!
//! ```text
//! u32 name length (including the NUL), name bytes, then six u32:
//! semantic index, DXGI format, input slot, byte offset, slot class,
//! instance step rate.
//! ```
//!
//! The name is not padded to four bytes. This is the console's compact
//! encoding, not a PC `D3D12_INPUT_ELEMENT_DESC`: a name of 9 bytes (the
//! `\0` included) is followed immediately by the semantic index.
//!
//! The PC description that D3DMetal receives has the same six fields after
//! the name pointer, so every field is carried through at its own word.

/// One decoded element, owning its semantic name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Element {
    pub(crate) semantic: String,
    pub(crate) index: u32,
    pub(crate) format: u32,
    pub(crate) slot: u32,
    pub(crate) offset: u32,
    pub(crate) class: u32,
    pub(crate) step_rate: u32,
}

/// Why a metadata blob does not hold a usable input layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Error {
    TooShort { len: usize },
    DeclaredEnd { end: usize, len: usize },
    TooManyElements { count: u32 },
    Truncated { at: usize, need: usize, end: usize },
    SemanticEmpty { at: usize },
    SemanticTooLong { len: u32 },
    SemanticMissingNul { at: usize },
    SemanticNotAscii { at: usize },
    SemanticInteriorNul { at: usize },
    InvalidFormat { format: u32, at: usize },
    SlotOutOfRange { slot: u32, at: usize },
    OffsetOutOfRange { offset: u32, at: usize },
    ClassOutOfRange { class: u32, at: usize },
    StepRateOutOfRange { class: u32, step: u32, at: usize },
    TrailingBytes { at: usize, end: usize },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooShort { len } => write!(f, "metadata is {len} bytes, shorter than 0x50"),
            Self::DeclaredEnd { end, len } => {
                write!(
                    f,
                    "input layout ends at {end:#x}, outside metadata of {len} bytes"
                )
            }
            Self::TooManyElements { count } => {
                write!(f, "input layout has {count} elements, more than 32")
            }
            Self::Truncated { at, need, end } => {
                write!(
                    f,
                    "input layout needs {need} bytes at {at:#x} but ends at {end:#x}"
                )
            }
            Self::SemanticEmpty { at } => write!(f, "empty semantic name at {at:#x}"),
            Self::SemanticTooLong { len } => {
                write!(f, "semantic name length {len} is over 256 bytes")
            }
            Self::SemanticMissingNul { at } => {
                write!(f, "semantic name at {at:#x} has no trailing NUL")
            }
            Self::SemanticNotAscii { at } => {
                write!(f, "semantic name at {at:#x} is not ASCII")
            }
            Self::SemanticInteriorNul { at } => {
                write!(f, "semantic name at {at:#x} contains an interior NUL")
            }
            Self::InvalidFormat { format, at } => {
                write!(
                    f,
                    "DXGI format {format} at {at:#x} is not one the host can describe"
                )
            }
            Self::SlotOutOfRange { slot, at } => {
                write!(f, "input slot {slot} at {at:#x} is over 31")
            }
            Self::OffsetOutOfRange { offset, at } => {
                write!(f, "byte offset {offset} at {at:#x} is over 0x1000")
            }
            Self::ClassOutOfRange { class, at } => {
                write!(f, "slot class {class} at {at:#x} is not 0 or 1")
            }
            Self::StepRateOutOfRange { class, step, at } => {
                write!(
                    f,
                    "per-vertex element at {at:#x} has step rate {step} (class {class})"
                )
            }
            Self::TrailingBytes { at, end } => {
                write!(
                    f,
                    "input layout has {at:#x} bytes used but ends at {end:#x}"
                )
            }
        }
    }
}

impl std::error::Error for Error {}

const END_OFFSET: usize = 0x38;
const COUNT_OFFSET: usize = 0x4c;
const FIRST_OFFSET: usize = 0x50;
const MAX_ELEMENTS: u32 = 32;
const MAX_NAME: u32 = 256;
const MAX_OFFSET: u32 = 0x1000;

fn word(blob: &[u8], at: usize, end: usize) -> Result<u32, Error> {
    let next = at
        .checked_add(4)
        .ok_or(Error::Truncated { at, need: 4, end })?;
    if next > end {
        return Err(Error::Truncated { at, need: 4, end });
    }
    let bytes = blob
        .get(at..next)
        .ok_or(Error::Truncated { at, need: 4, end })?;
    let Ok(bytes) = bytes.try_into() else {
        return Err(Error::Truncated { at, need: 4, end });
    };
    Ok(u32::from_le_bytes(bytes))
}

/// Decode the compact input layout at `+0x4c`.
///
/// The declared layout end is checked before any element is read, every
/// field must stay inside that end, and a non-empty layout that stops before
/// its declared end is rejected. An empty layout is the valid count-0 form
/// (declared size 4), not a convenient result for a malformed one.
pub(crate) fn decode(blob: &[u8]) -> Result<Vec<Element>, Error> {
    if blob.len() < FIRST_OFFSET {
        return Err(Error::TooShort { len: blob.len() });
    }
    let declared = word(blob, END_OFFSET, blob.len())? as usize;
    let end = COUNT_OFFSET
        .checked_add(declared)
        .ok_or(Error::DeclaredEnd {
            end: usize::MAX,
            len: blob.len(),
        })?;
    if end < FIRST_OFFSET || end > blob.len() {
        return Err(Error::DeclaredEnd {
            end,
            len: blob.len(),
        });
    }
    let count = word(blob, COUNT_OFFSET, end)?;
    if count > MAX_ELEMENTS {
        return Err(Error::TooManyElements { count });
    }
    let mut at = FIRST_OFFSET;
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let len = word(blob, at, end)?;
        if len == 0 {
            return Err(Error::SemanticEmpty { at });
        }
        if len > MAX_NAME {
            return Err(Error::SemanticTooLong { len });
        }
        let name_at = at
            .checked_add(4)
            .ok_or(Error::Truncated { at, need: 4, end })?;
        let name_end = name_at.checked_add(len as usize).ok_or(Error::Truncated {
            at: name_at,
            need: len as usize,
            end,
        })?;
        if name_end > end {
            return Err(Error::Truncated {
                at: name_at,
                need: len as usize,
                end,
            });
        }
        let name = &blob[name_at..name_end];
        if name.last() != Some(&0) {
            return Err(Error::SemanticMissingNul { at: name_at });
        }
        let semantic = &name[..name.len() - 1];
        if semantic.is_empty() {
            return Err(Error::SemanticEmpty { at: name_at });
        }
        if !semantic.is_ascii() {
            return Err(Error::SemanticNotAscii { at: name_at });
        }
        if semantic.contains(&0) {
            return Err(Error::SemanticInteriorNul { at: name_at });
        }
        at = name_end;
        let mut fields = [0u32; 6];
        for (i, field) in fields.iter_mut().enumerate() {
            *field = word(blob, at + 4 * i, end)?;
        }
        let fields_at = at;
        at = at
            .checked_add(24)
            .ok_or(Error::Truncated { at, need: 24, end })?;
        let (index, format, slot, offset, class, step) = (
            fields[0], fields[1], fields[2], fields[3], fields[4], fields[5],
        );
        if crate::resource::element(format).is_none() {
            return Err(Error::InvalidFormat {
                format,
                at: fields_at + 4,
            });
        }
        if slot > 31 {
            return Err(Error::SlotOutOfRange {
                slot,
                at: fields_at + 8,
            });
        }
        if offset > MAX_OFFSET {
            return Err(Error::OffsetOutOfRange {
                offset,
                at: fields_at + 12,
            });
        }
        if class > 1 {
            return Err(Error::ClassOutOfRange {
                class,
                at: fields_at + 16,
            });
        }
        if class == 0 && step != 0 {
            return Err(Error::StepRateOutOfRange {
                class,
                step,
                at: fields_at + 20,
            });
        }
        let Ok(semantic) = std::str::from_utf8(semantic) else {
            return Err(Error::SemanticNotAscii { at: name_at });
        };
        out.push(Element {
            semantic: semantic.to_owned(),
            index,
            format,
            slot,
            offset,
            class,
            step_rate: step,
        });
    }
    if at != end {
        return Err(Error::TrailingBytes { at, end });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    type Spec<'a> = (&'a str, u32, u32, u32, u32, u32, u32);

    /// The encoding written by `victory-game::shaderpack`, without any
    /// bytes from the retail pack.
    fn metadata(elements: &[Spec<'_>]) -> Vec<u8> {
        let mut out = vec![0u8; COUNT_OFFSET];
        out.extend_from_slice(&(elements.len() as u32).to_le_bytes());
        for (name, index, format, slot, offset, class, step) in elements {
            let len = name.len() + 1;
            out.extend_from_slice(&(len as u32).to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.push(0);
            for value in [*index, *format, *slot, *offset, *class, *step] {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        let declared = (out.len() - COUNT_OFFSET) as u32;
        out[END_OFFSET..END_OFFSET + 4].copy_from_slice(&declared.to_le_bytes());
        out
    }

    fn movie() -> Vec<u8> {
        metadata(&[
            ("POSITION", 0, 6, 0, 0, 0, 0),
            ("COLOR", 0, 28, 0, 12, 0, 0),
            ("TEXCOORD", 0, 16, 0, 16, 0, 0),
        ])
    }

    #[test]
    fn decodes_the_movie_layout_shape() {
        let blob = movie();
        assert_eq!(blob.len(), 188);
        let got = decode(&blob).expect("valid layout");
        assert_eq!(got.len(), 3);
        assert_eq!(
            got[0],
            Element {
                semantic: "POSITION".into(),
                index: 0,
                format: 6,
                slot: 0,
                offset: 0,
                class: 0,
                step_rate: 0
            }
        );
        assert_eq!(
            got[1],
            Element {
                semantic: "COLOR".into(),
                index: 0,
                format: 28,
                slot: 0,
                offset: 12,
                class: 0,
                step_rate: 0
            }
        );
        assert_eq!(
            got[2],
            Element {
                semantic: "TEXCOORD".into(),
                index: 0,
                format: 16,
                slot: 0,
                offset: 16,
                class: 0,
                step_rate: 0
            }
        );
    }

    #[test]
    fn unpadded_name_does_not_shift_the_fields() {
        let got = decode(&metadata(&[("POSITION", 0, 6, 0, 0, 0, 0)])).unwrap();
        assert_eq!(got[0].format, 6);
        assert_eq!(got[0].index, 0);
        assert_eq!(got[0].slot, 0);
    }

    #[test]
    fn preserves_semantic_index() {
        let got = decode(&metadata(&[("TEXCOORD", 2, 16, 3, 24, 0, 0)])).unwrap();
        assert_eq!(got[0].index, 2);
        assert_eq!(got[0].slot, 3);
        assert_eq!(got[0].offset, 24);
    }

    #[test]
    fn preserves_class_and_instance_step_rate() {
        let got = decode(&metadata(&[("BLENDINDICES", 1, 41, 2, 4, 1, 2)])).unwrap();
        assert_eq!(got[0].index, 1);
        assert_eq!(got[0].class, 1);
        assert_eq!(got[0].step_rate, 2);
    }

    #[test]
    fn empty_layout_is_valid() {
        let blob = metadata(&[]);
        assert_eq!(blob.len(), 0x50);
        assert_eq!(decode(&blob).unwrap(), Vec::new());
    }

    #[test]
    fn nonempty_declared_end_with_no_elements_is_not_empty() {
        let mut blob = metadata(&[]);
        blob.extend_from_slice(&[0u8; 4]);
        let declared = (blob.len() - COUNT_OFFSET) as u32;
        blob[END_OFFSET..END_OFFSET + 4].copy_from_slice(&declared.to_le_bytes());
        assert!(matches!(decode(&blob), Err(Error::TrailingBytes { .. })));
    }

    #[test]
    fn rejects_invalid_dxgi_format() {
        let blob = metadata(&[("POSITION", 0, 0x600, 0, 0, 0, 0)]);
        assert!(matches!(
            decode(&blob),
            Err(Error::InvalidFormat { format: 0x600, .. })
        ));
    }

    #[test]
    fn rejects_out_of_range_slot_offset_class_and_step() {
        let bad = |spec: Spec<'_>| decode(&metadata(&[spec])).is_err();
        assert!(bad(("POSITION", 0, 6, 32, 0, 0, 0)));
        assert!(bad(("POSITION", 0, 6, 0, 0x1001, 0, 0)));
        assert!(bad(("POSITION", 0, 6, 0, 0, 2, 0)));
        assert!(bad(("POSITION", 0, 6, 0, 0, 0, 1)));
    }

    #[test]
    fn rejects_truncation_at_every_element_field() {
        let full = metadata(&[("POSITION", 0, 6, 0, 0, 0, 0)]);
        let name_at = FIRST_OFFSET + 4;
        let fields_at = name_at + "POSITION".len() + 1;
        let cuts = [
            ("name", name_at + 2),
            ("index", fields_at + 2),
            ("format", fields_at + 6),
            ("slot", fields_at + 10),
            ("offset", fields_at + 14),
            ("class", fields_at + 18),
            ("step", fields_at + 22),
        ];
        for (which, cut) in cuts {
            let mut blob = full.clone();
            blob.truncate(cut);
            let declared = (blob.len() - COUNT_OFFSET) as u32;
            blob[END_OFFSET..END_OFFSET + 4].copy_from_slice(&declared.to_le_bytes());
            assert!(decode(&blob).is_err(), "truncation at {which} was accepted");
        }
    }

    #[test]
    fn rejects_trailing_bytes_inside_the_declared_layout() {
        let mut blob = metadata(&[("POSITION", 0, 6, 0, 0, 0, 0)]);
        blob.extend_from_slice(&[0u8; 4]);
        let declared = (blob.len() - COUNT_OFFSET) as u32;
        blob[END_OFFSET..END_OFFSET + 4].copy_from_slice(&declared.to_le_bytes());
        assert!(matches!(decode(&blob), Err(Error::TrailingBytes { .. })));
    }

    #[test]
    fn rejects_malformed_names() {
        let mut no_nul = metadata(&[("POSITION", 0, 6, 0, 0, 0, 0)]);
        no_nul[FIRST_OFFSET + 4 + "POSITION".len()] = b'X';
        assert!(matches!(
            decode(&no_nul),
            Err(Error::SemanticMissingNul { .. })
        ));

        let mut empty = metadata(&[("", 0, 6, 0, 0, 0, 0)]);
        assert!(matches!(decode(&empty), Err(Error::SemanticEmpty { .. })));
        empty = metadata(&[("POSITION", 0, 6, 0, 0, 0, 0)]);
        empty[FIRST_OFFSET + 4 + 2] = 0;
        assert!(matches!(
            decode(&empty),
            Err(Error::SemanticInteriorNul { .. })
        ));
    }

    #[test]
    fn rejects_more_than_32_elements() {
        let spec = ("POSITION", 0, 6, 0, 0, 0, 0);
        let blob = metadata(&vec![spec; 33]);
        assert!(matches!(
            decode(&blob),
            Err(Error::TooManyElements { count: 33 })
        ));
    }

    #[test]
    fn decodes_a_real_metadata_blob_when_one_is_supplied() {
        let Some(path) = std::env::var_os("VICTORY_NATIVE_LAYOUT_BLOB") else {
            return;
        };
        let blob = std::fs::read(path).expect("read VICTORY_NATIVE_LAYOUT_BLOB");
        let got = decode(&blob).expect("real metadata layout");
        assert_eq!(got.len(), 3);
        assert_eq!(
            got.iter().map(|e| e.semantic.as_str()).collect::<Vec<_>>(),
            ["POSITION", "COLOR", "TEXCOORD"]
        );
        assert_eq!(got.iter().map(|e| e.index).collect::<Vec<_>>(), [0, 0, 0]);
        assert_eq!(
            got.iter().map(|e| e.format).collect::<Vec<_>>(),
            [6, 28, 16]
        );
        assert_eq!(got.iter().map(|e| e.slot).collect::<Vec<_>>(), [0, 0, 0]);
        assert_eq!(
            got.iter().map(|e| e.offset).collect::<Vec<_>>(),
            [0, 12, 16]
        );
        assert_eq!(got.iter().map(|e| e.class).collect::<Vec<_>>(), [0, 0, 0]);
        assert_eq!(
            got.iter().map(|e| e.step_rate).collect::<Vec<_>>(),
            [0, 0, 0]
        );
    }

    /// The whole retail pack, when a local copy is named, is the strongest
    /// regression check for the alignment change: every graphics record must
    /// decode exactly, not merely the movie record that exposed the old
    /// five-word reader.
    #[test]
    fn decodes_every_graphics_layout_in_a_pack_when_one_is_supplied() {
        let Some(path) = std::env::var_os("VICTORY_NATIVE_PACK") else {
            return;
        };
        let pack = std::fs::read(path).expect("read VICTORY_NATIVE_PACK");
        let word = |at: usize| -> usize {
            u32::from_le_bytes(pack[at..at + 4].try_into().expect("four bytes")) as usize
        };
        let graphics = word(0x50);
        let compute = word(0x54);
        let blobs = word(0x58);
        let programs = word(0x5c);
        let blob_table = 0x80 + graphics * 0x70 + compute * 0x18;
        let blob_data = blob_table + blobs * 8 + programs * 8;
        for i in 0..graphics {
            let record = 0x80 + i * 0x70;
            let blob = word(record + 12);
            let offset = word(blob_table + blob * 8);
            let size = word(blob_table + blob * 8 + 4);
            let metadata = &pack[blob_data + offset..blob_data + offset + size];
            decode(metadata).unwrap_or_else(|error| panic!("record {i}: {error}"));
        }
        eprintln!("decoded {graphics} graphics layouts");
        assert!(graphics > 0);
    }
}
