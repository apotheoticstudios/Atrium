//! The files in the archives (`.bsa`) of the game and of mods.
use std::fs::File;
use std::io::{self, Error, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

/// Files are packed if this is set for the archive or for the file, but not for both.
const PACKED: u32 = 0x4;
const OTHER_WAY: u32 = 1 << 30;
/// Before each file is its name.
const NAMES_INSIDE: u32 = 0x100;
/// No script or mesh is that big. A damaged file could claim any size.
const TOO_BIG: usize = 64 << 20;

struct Entry {
    name: String,
    size: u32,
    at: u32,
}

/// In lower case, with backslashes. The files themselves are not read.
pub fn names(path: &Path) -> io::Result<Vec<String>> {
    let (_, entries) = index(&mut File::open(path)?, path)?;
    Ok(entries.into_iter().map(|entry| entry.name).collect())
}

/// Gives the files that are `wanted` to `then`, one after the other. What is packed in the way of
/// old Skyrim or is damaged is left out.
pub fn read(
    path: &Path,
    wanted: impl Fn(&str) -> bool,
    mut then: impl FnMut(&str, &[u8]),
) -> io::Result<()> {
    let mut file = File::open(path)?;
    let (flags, entries) = index(&mut file, path)?;
    for entry in entries {
        let size = (entry.size & !OTHER_WAY) as usize;
        if !wanted(&entry.name) || size > TOO_BIG {
            continue;
        }
        file.seek(SeekFrom::Start(entry.at.into()))?;
        let mut bytes = Vec::new();
        file.by_ref().take(size as u64).read_to_end(&mut bytes)?;
        let mut content = &bytes[..];
        if flags & NAMES_INSIDE != 0 {
            let length = content.first().map_or(0, |length| usize::from(*length) + 1);
            content = content.get(length..).unwrap_or_default();
        }
        if (flags & PACKED != 0) != (entry.size & OTHER_WAY != 0) {
            // First comes the size that it will have.
            if let Some(content) = content.get(4..).and_then(unpack) {
                then(&entry.name, &content);
            }
        } else {
            then(&entry.name, content);
        }
    }
    Ok(())
}

/// The LZ4 frame format, without its checksums.
fn unpack(packed: &[u8]) -> Option<Vec<u8>> {
    let mut rest = packed.strip_prefix(&[0x04, 0x22, 0x4D, 0x18])?;
    let flags = *rest.first()?;
    let has = |bit: u8, size: usize| if flags & bit != 0 { size } else { 0 };
    // Two bytes with settings, the size, the number of a dictionary, and a checksum.
    rest = rest.get(2 + has(0x8, 8) + has(0x1, 4) + 1..)?;
    let mut all = Vec::new();
    loop {
        let (size, next) = rest.split_first_chunk()?;
        let size = u32::from_le_bytes(*size);
        if size == 0 {
            return Some(all);
        }
        let (block, next) = next.split_at_checked((size & !(1 << 31)) as usize)?;
        if size >> 31 == 1 {
            all.extend(block);
        } else {
            unpack_block(block, &mut all)?;
        }
        if all.len() > TOO_BIG {
            return None;
        }
        rest = next.get(has(0x10, 4)..)?;
    }
}

/// Each piece is some bytes as they are, and then a copy of what came before.
fn unpack_block(mut rest: &[u8], all: &mut Vec<u8>) -> Option<()> {
    fn length(start: u8, rest: &mut &[u8]) -> Option<usize> {
        let mut length = usize::from(start);
        let mut more = start == 15;
        while more {
            let (byte, next) = rest.split_first()?;
            length += usize::from(*byte);
            more = *byte == 255;
            *rest = next;
        }
        Some(length)
    }
    loop {
        let (token, next) = rest.split_first()?;
        rest = next;
        let plain = length(token >> 4, &mut rest)?;
        let (plain, next) = rest.split_at_checked(plain)?;
        all.extend(plain);
        // Only the last piece has no copy.
        if next.is_empty() {
            return Some(());
        }
        let (back, next) = next.split_first_chunk()?;
        rest = next;
        let from = all.len().checked_sub(u16::from_le_bytes(*back).into())?;
        let copy = length(token & 15, &mut rest)? + 4;
        if from == all.len() || all.len() + copy > TOO_BIG {
            return None;
        }
        // One by one, since it may copy what it has just written.
        for at in from..from + copy {
            all.push(all[at]);
        }
    }
}

fn index(file: &mut File, path: &Path) -> io::Result<(u32, Vec<Entry>)> {
    let wrong =
        |why: &str| Error::new(ErrorKind::InvalidData, format!("{}: {why}", path.display()));
    let mut head = [0; 36];
    file.read_exact(&mut head)
        .map_err(|_| wrong("is too short"))?;
    let number = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().unwrap()) as usize;
    let record = match (&head[..4], number(4)) {
        (b"BSA\0", 104) => 16,
        (b"BSA\0", 105) => 24,
        _ => return Err(wrong("is no archive of Skyrim")),
    };
    // Without both there are only checksums.
    if number(12) & 3 != 3 {
        return Err(wrong("has no names"));
    }
    let (folders, files) = (number(16), number(20));
    // Each folder name has one byte more than its length says.
    let size = [
        folders * record,
        number(24),
        folders,
        files * 16,
        number(28),
    ];
    let size: usize = size.iter().sum();
    let mut bytes = Vec::new();
    file.take(size as u64).read_to_end(&mut bytes)?;
    let entries = list(&bytes, record, folders).ok_or_else(|| wrong("is damaged"))?;
    Ok((number(12) as u32, entries))
}

fn list(bytes: &[u8], record: usize, folders: usize) -> Option<Vec<Entry>> {
    let (records, mut rest) = bytes.split_at_checked(folders * record)?;
    let mut entries = Vec::new();
    for folder in records.chunks_exact(record) {
        let files = u32::from_le_bytes(folder[8..12].try_into().ok()?) as usize;
        let length = usize::from(*rest.first()?);
        let name = clean(rest.get(1..1 + length)?);
        let (about, next) = rest.get(1 + length..)?.split_at_checked(files * 16)?;
        rest = next;
        entries.extend(about.as_chunks::<16>().0.iter().map(|about| Entry {
            name: name.clone(),
            size: u32::from_le_bytes(about[8..12].try_into().unwrap()),
            at: u32::from_le_bytes(about[12..16].try_into().unwrap()),
        }));
    }
    for entry in &mut entries {
        let end = rest.iter().position(|b| *b == 0)?;
        entry.name = format!("{}\\{}", entry.name, clean(&rest[..end]));
        rest = &rest[end + 1..];
    }
    Some(entries)
}

fn clean(name: &[u8]) -> String {
    String::from_utf8_lossy(name)
        .trim_end_matches('\0')
        .to_lowercase()
}
