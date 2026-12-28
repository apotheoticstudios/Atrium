//! Takes apart what Windows writes about the files of a folder: one entry after the other, each
//! beginning with the distance to the next. Safe code that also runs elsewhere, so tests reach it.
use super::{Content, Entry};
use std::{
    io,
    num::{NonZeroI64, NonZeroU128},
    ops::Range,
};

/// Where the two kinds of entries differ. Up to the file name's length they are the same.
pub(super) struct Shape {
    pub(super) number: Range<usize>,
    pub(super) name: usize,
}
/// FILE_ID_EXTD_DIR_INFO
pub(super) const BITS128: Shape = Shape {
    number: 72..88,
    name: 88,
};
/// FILE_ID_BOTH_DIR_INFO
pub(super) const BITS64: Shape = Shape {
    number: 96..104,
    name: 104,
};

/// Adds all entries of one answer to the content of the folder.
pub(super) fn unpack(mut rest: &[u8], shape: &Shape, content: &mut Content) -> io::Result<()> {
    loop {
        let entry = entry(rest, shape).ok_or(io::ErrorKind::InvalidData)?;
        content.add(entry.name, entry.is_folder, entry.file)?;
        if entry.next == 0 {
            return Ok(());
        }
        rest = rest.get(entry.next..).ok_or(io::ErrorKind::InvalidData)?;
    }
}

struct Item {
    next: usize,
    name: Result<String, String>,
    is_folder: bool,
    file: Entry,
}

fn entry(bytes: &[u8], shape: &Shape) -> Option<Item> {
    let four = |at: usize| Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?));
    let eight = |at: usize| Some(i64::from_le_bytes(*bytes.get(at..)?.first_chunk()?));
    let attributes = four(56)?;
    let length = four(60)? as usize;
    let name = bytes.get(shape.name..)?.get(..length)?;
    let units = name
        .chunks_exact(2)
        .map(|unit| u16::from_le_bytes([unit[0], unit[1]]));
    let units: Vec<u16> = units.collect();
    let number = bytes.get(shape.number.clone())?;
    let mut digits = [0; 16];
    // All zeros or all ones mean that the file has no number of its own.
    if number.iter().any(|byte| *byte != 0xFF) {
        digits[..number.len()].copy_from_slice(number);
    }
    Some(Item {
        next: four(0)? as usize,
        name: String::from_utf16(&units).map_err(|_| String::from_utf16_lossy(&units)),
        // FILE_ATTRIBUTE_DIRECTORY and FILE_ATTRIBUTE_REPARSE_POINT
        is_folder: attributes & 0x10 != 0,
        file: Entry {
            name: Box::default(),
            size: eight(40)? as u64,
            written: eight(24)?,
            changed: NonZeroI64::new(eight(32)?),
            number: NonZeroU128::new(u128::from_le_bytes(digits)),
            link: attributes & 0x400 != 0,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::{super::tests::unlimited, *};

    /// Writes entries as Windows does.
    fn pack(shape: &Shape, entries: &[(&[u16], u32, u128)]) -> Vec<u8> {
        let mut all = Vec::new();
        for (at, (name, attributes, number)) in entries.iter().enumerate() {
            let mut bytes = vec![0xEE; shape.name];
            bytes[24..32].copy_from_slice(&7i64.to_le_bytes());
            bytes[32..40].copy_from_slice(&8i64.to_le_bytes());
            bytes[40..48].copy_from_slice(&(at as u64 + 1000).to_le_bytes());
            bytes[56..60].copy_from_slice(&attributes.to_le_bytes());
            bytes[60..64].copy_from_slice(&(name.len() as u32 * 2).to_le_bytes());
            let digits = number.to_le_bytes();
            bytes[shape.number.clone()].copy_from_slice(&digits[..shape.number.len()]);
            bytes.extend(name.iter().flat_map(|unit| unit.to_le_bytes()));
            bytes.resize(bytes.len().next_multiple_of(8), 0xEE);
            let next = if at + 1 == entries.len() {
                0
            } else {
                bytes.len() as u32
            };
            bytes[..4].copy_from_slice(&next.to_le_bytes());
            all.extend(bytes);
        }
        all
    }

    fn wide(name: &str) -> Vec<u16> {
        name.encode_utf16().collect()
    }

    #[test]
    fn both_kinds_of_windows_entries_are_read() {
        for shape in [&BITS128, &BITS64] {
            let limits = unlimited();
            let mut content = Content::new("Data".into(), &limits);
            let bytes = pack(
                shape,
                &[
                    (&wide("."), 0x10, 1),
                    (&wide(".."), 0x10, 2),
                    (&wide("meshes"), 0x10, 3),
                    (&wide("Stein \u{1F5FF}.nif"), 0x20, 4),
                    (&wide("junction"), 0x410, 5),
                    (&wide("link.esp"), 0x420, 6),
                    (&wide("no number"), 0x20, u128::MAX),
                    (&wide("no number either"), 0x20, 0),
                    (&[0x61, 0xD800], 0x20, 7),
                    (&wide("a\\b"), 0x20, 8),
                    (&wide("a/b"), 0x10, 9),
                    (&wide("stream:name"), 0x20, 10),
                    (&wide(""), 0x20, 11),
                ],
            );
            unpack(&bytes, shape, &mut content).unwrap();
            assert_eq!(content.folders, ["Data/meshes"]);
            let files: Vec<_> = content
                .files
                .iter()
                .map(|file| {
                    (
                        &*file.name,
                        file.size,
                        file.link,
                        file.number.map(NonZeroU128::get),
                    )
                })
                .collect();
            let expected = [
                ("Stein \u{1F5FF}.nif", 1003, false, Some(4)),
                ("junction", 1004, true, Some(5)),
                ("link.esp", 1005, true, Some(6)),
                ("no number", 1006, false, None),
                ("no number either", 1007, false, None),
            ];
            assert_eq!(files, expected);
            assert!(content
                .files
                .iter()
                .all(|file| file.written == 7 && file.changed == NonZeroI64::new(8)));
            let gaps: Vec<_> = content.gaps.iter().map(|gap| &*gap.path).collect();
            assert_eq!(
                gaps,
                [
                    "Data/a\u{FFFD}",
                    "Data/a\\b",
                    "Data/a/b",
                    "Data/stream:name",
                    "Data/"
                ]
            );
        }
    }

    #[test]
    fn damaged_entries_end_in_an_error() {
        let limits = unlimited();
        for shape in [&BITS128, &BITS64] {
            let whole = pack(
                shape,
                &[(&wide("one.txt"), 0x20, 1), (&wide("two.txt"), 0x20, 2)],
            );
            let mut content = Content::new(String::new(), &limits);
            unpack(&whole, shape, &mut content).unwrap();
            for end in 0..whole.len() - 2 {
                let result = unpack(&whole[..end], shape, &mut content);
                assert_eq!(
                    result.unwrap_err().kind(),
                    io::ErrorKind::InvalidData,
                    "{end}"
                );
            }
            for at in (0..4).chain(60..64) {
                let mut bytes = whole.clone();
                bytes[at] = 0xFF;
                let _ = unpack(&bytes, shape, &mut content);
            }
        }
    }
}
