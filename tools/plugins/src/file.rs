//! The bytes of a plugin: groups, records and fields. Nothing here trusts a size in the file.
use flate2::read::ZlibDecoder;
use std::fs::File;
use std::io::{self, BufReader, ErrorKind, Read, Seek, SeekFrom};

pub type Kind = [u8; 4];

const HEAD: usize = 24;
const MASTER: u32 = 0x1;
const HIDDEN: u32 = 0x4;
const DELETED: u32 = 0x20;
const LOCALIZED: u32 = 0x80;
pub const LIGHT: u32 = 0x200;
const COMPRESSED: u32 = 0x4_0000;

pub struct Raw<'a> {
    pub kind: Kind,
    pub id: u32,
    pub deleted: bool,
    /// Of armour and weapons: only the game itself uses it, such as a skin.
    pub hidden: bool,
    pub compressed: bool,
    pub data: &'a [u8],
}

pub struct Header {
    pub master: bool,
    pub light: bool,
    /// Names are numbers of texts in another file.
    pub localized: bool,
    pub masters: Vec<String>,
}

/// The version of the format that Skyrim SE writes.
const VERSION: u32 = 44;

pub fn zero(text: &str) -> Vec<u8> {
    [text.as_bytes(), b"\0"].concat()
}

/// A field to write. Ours are all far below the limit of 65,535 bytes.
pub fn field(kind: &Kind, data: &[u8]) -> Vec<u8> {
    [kind, &(data.len() as u16).to_le_bytes()[..], data].concat()
}

/// A record to write.
pub fn record(kind: &Kind, flags: u32, id: [u8; 4], data: &[u8]) -> Vec<u8> {
    let size = (data.len() as u32).to_le_bytes();
    let head = [*kind, size, flags.to_le_bytes(), id, [0; 4]].concat();
    [&head, &VERSION.to_le_bytes()[..], data].concat()
}

/// All records of one kind to write.
pub fn group(kind: &Kind, records: &[u8]) -> Vec<u8> {
    let size = (records.len() + HEAD) as u32;
    let head = [*b"GRUP", size.to_le_bytes(), *kind].concat();
    [&head, &[0; 12][..], records].concat()
}

pub fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u16::from_le_bytes(*bytes))
}

pub fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u32::from_le_bytes(*bytes))
}

pub fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    u32_at(bytes, at).map(f32::from_bits)
}

/// Windows-1252 differs from the first Unicode characters only in the bytes from 0x80 to 0x9F.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
];

/// Old plugins use Windows-1252, new ones mostly UTF-8. A text ends at the first zero.
pub fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    let bytes = &bytes[..end];
    match str::from_utf8(bytes) {
        Ok(text) => text.into(),
        Err(_) => {
            let char = |byte: &u8| match byte {
                0x80..=0x9F => WINDOWS_1252[usize::from(byte - 0x80)],
                _ => char::from(*byte),
            };
            bytes.iter().map(char).collect()
        }
    }
}

/// The next record or group, and what comes after it. A group is a record without an ID here.
fn next(bytes: &[u8]) -> Option<(Raw<'_>, &[u8])> {
    let kind = *bytes.first_chunk()?;
    let size = u32_at(bytes, 4)? as usize;
    // The size of a group includes its head, that of a record does not.
    let end = if &kind == b"GRUP" {
        size
    } else {
        size.checked_add(HEAD)?
    };
    let flags = u32_at(bytes, 8)?;
    let raw = Raw {
        kind,
        id: u32_at(bytes, 12)?,
        deleted: flags & DELETED != 0,
        hidden: flags & HIDDEN != 0,
        compressed: flags & COMPRESSED != 0,
        data: bytes.get(HEAD..end)?,
    };
    Some((raw, &bytes[end..]))
}

/// The fields of a compressed record. It starts with the size that they have.
pub fn unpack(data: &[u8]) -> Option<Vec<u8>> {
    let size = u32_at(data, 0)?;
    let mut fields = Vec::new();
    let unpacked = ZlibDecoder::new(&data[4..]).take(size.into());
    { unpacked }.read_to_end(&mut fields).ok()?;
    (fields.len() == size as usize).then_some(fields)
}

/// The name of a record of any kind. It is always the first field.
pub fn editor_id(raw: &Raw) -> String {
    let unpacked = if raw.compressed {
        unpack(raw.data)
    } else {
        None
    };
    let data = unpacked.as_deref().unwrap_or(raw.data);
    let name = data.strip_prefix(b"EDID").and_then(|data| data.get(2..));
    name.map(text).unwrap_or_default()
}

/// The records of a group. `None` if a size in it is wrong.
pub fn records(mut bytes: &[u8]) -> Option<Vec<Raw<'_>>> {
    let mut all = Vec::new();
    while !bytes.is_empty() {
        let (raw, rest) = next(bytes)?;
        bytes = rest;
        if &raw.kind != b"GRUP" {
            all.push(raw);
        }
    }
    Some(all)
}

/// The fields of a record. `None` if a size in it is wrong.
pub fn fields(mut bytes: &[u8]) -> Option<Vec<(Kind, &[u8])>> {
    let mut all = Vec::new();
    let mut long = None;
    while !bytes.is_empty() {
        let kind = *bytes.first_chunk()?;
        let short = u16_at(bytes, 4)? as usize;
        let size = long.take().unwrap_or(short);
        let data = bytes.get(6..size.checked_add(6)?)?;
        bytes = &bytes[6 + size..];
        // Holds the size of the next field, if that is larger than two bytes can say.
        if &kind == b"XXXX" {
            long = Some(u32_at(data, 0)? as usize);
        } else {
            all.push((kind, data));
        }
    }
    Some(all)
}

/// The IDs and fields of some things that stand in cells and worlds, after `header`. Those groups are
/// hundreds of megabytes, so nothing else in them is kept, and it stops after `count` things.
pub fn placed(
    file: File,
    count: usize,
    mut wanted: impl FnMut(u32) -> bool,
) -> io::Result<Vec<(u32, Vec<u8>)>> {
    let (mut file, mut found) = (BufReader::with_capacity(1 << 20, file), Vec::new());
    let mut head = [0; HEAD];
    while found.len() < count {
        match file.read_exact(&mut head) {
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => break,
            all => all?,
        }
        let number = |at| u32_at(&head, at).unwrap_or(0);
        let mut size = i64::from(number(4));
        if head.starts_with(b"GRUP") {
            // The groups in those of a cell or world have another type than 0.
            if number(12) != 0
                || [b"CELL", b"WRLD"]
                    .iter()
                    .any(|kind| head[8..12] == kind[..])
            {
                continue;
            }
            size -= HEAD as i64;
        } else if head.starts_with(b"REFR") && wanted(number(12)) {
            let mut data = Vec::new();
            (&mut file).take(size as u64).read_to_end(&mut data)?;
            let data = match number(8) & COMPRESSED {
                0 => data,
                _ => unpack(&data).unwrap_or_default(),
            };
            found.push((number(12), data));
            continue;
        }
        if size < 0 {
            break;
        }
        file.seek_relative(size)?;
    }
    Ok(found)
}

fn read(file: &mut File, size: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(size).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// `Ok(None)` if this is not a plugin.
pub fn header(file: &mut File) -> io::Result<Option<Header>> {
    let mut bytes = read(file, HEAD as u64)?;
    let size = u32_at(&bytes, 4).unwrap_or(0);
    bytes.extend(read(file, size.into())?);
    let parse = || {
        let flags = u32_at(&bytes, 8)?;
        let (raw, _) = next(&bytes).filter(|(raw, _)| &raw.kind == b"TES4")?;
        let masters = fields(raw.data)?;
        let masters = masters.iter().filter(|(kind, _)| kind == b"MAST");
        Some(Header {
            master: flags & MASTER != 0,
            light: flags & LIGHT != 0,
            localized: flags & LOCALIZED != 0,
            masters: masters.map(|(_, name)| text(name)).collect(),
        })
    };
    Ok(parse())
}

/// The contents of the wanted groups, after `header`. The others are skipped.
/// `false` if the file ends too early or a size is wrong. What came before is given anyway.
pub fn groups(file: &mut File, wanted: impl Fn(Kind) -> bool) -> io::Result<(Vec<Vec<u8>>, bool)> {
    let mut found = Vec::new();
    let end = file.metadata()?.len();
    let mut at = file.stream_position()?;
    while at < end {
        let head = read(file, HEAD as u64)?;
        let size = u32_at(&head, 4).unwrap_or(0).into();
        if head.len() < HEAD || !head.starts_with(b"GRUP") || size < HEAD as u64 || end - at < size
        {
            return Ok((found, false));
        }
        if wanted([head[8], head[9], head[10], head[11]]) {
            found.push(read(file, size - HEAD as u64)?);
        }
        at += size;
        file.seek(SeekFrom::Start(at))?;
    }
    Ok((found, true))
}
