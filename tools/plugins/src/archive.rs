//! The files in archives (`.bsa`) of the game and of mods.
use crate::file::{text, u32_at};
use crate::{Data, Game};
use flate2::read::ZlibDecoder;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The files directly in this folder of an archive, such as `interface\translations`, whose names
/// are `wanted`. The names are in lower case. There are none if the archive is damaged or does not
/// have the folder, and a damaged file is left out.
pub fn read(archive: &Path, folder: &str, wanted: impl Fn(&str) -> bool) -> Vec<(String, Vec<u8>)> {
    let folder = folder.to_lowercase();
    let Some((mut archive, files)) = Archive::open(archive, |name| name == folder) else {
        return Vec::new();
    };
    let files = files.into_iter().filter_map(|(path, place)| {
        let name = &path[folder.len() + 1..];
        Some((wanted(name).then(|| name.to_string())?, place))
    });
    files
        .filter_map(|(name, place)| Some((name, archive.unpack(place, usize::MAX)?)))
        .collect()
}

/// The files of all archives in Data, as the game sees them: the one of the last plugin wins.
pub struct Packed {
    archives: Vec<PathBuf>,
    files: HashMap<String, (usize, Place)>,
}

impl Packed {
    /// Those below this folder, such as `meshes`. A damaged archive has none.
    pub fn read(game: &Game, data: &Data, folder: &str) -> io::Result<Self> {
        let mut archives = data.files("")?;
        archives.retain(|(name, _)| name.to_lowercase().ends_with(".bsa"));
        // `Mod.bsa` and `Mod - Textures.bsa` belong to `Mod.esp`.
        let stem = |name: &str| {
            name.rsplit_once('.')
                .map_or("", |(stem, _)| stem)
                .to_lowercase()
        };
        let plugins: Vec<_> = game
            .plugins
            .iter()
            .map(|plugin| stem(&plugin.name))
            .collect();
        archives.sort_by_cached_key(|(name, _)| {
            let own = stem(name);
            let first = own.split_once(" - ").map_or(&*own, |(first, _)| first);
            let place = |name: &str| plugins.iter().position(|plugin| plugin == name);
            (place(&own).or_else(|| place(first)), own.clone())
        });
        let below = format!("{folder}\\");
        let mut files = HashMap::new();
        for (at, (_, path)) in archives.iter().enumerate() {
            let is_wanted = |name: &str| name == folder || name.starts_with(&below);
            let found = Archive::open(path, is_wanted).map(|(_, files)| files);
            let found = found.into_iter().flatten();
            files.extend(found.map(|(file, place)| (file, (at, place))));
        }
        let archives = archives.into_iter().map(|(_, path)| path).collect();
        Ok(Self { archives, files })
    }

    /// The archive with this file and its place in there, which are others if the file is another.
    /// The path is in lower case with backslashes.
    pub fn find(&self, file: &str) -> Option<(&Path, Place)> {
        let (archive, place) = self.files.get(file)?;
        Some((&self.archives[*archive], *place))
    }
}

/// `None` if it is damaged or larger than this.
pub fn unpack(archive: &Path, place: Place, most: usize) -> Option<Vec<u8>> {
    // It has no folder with this name, so this only reads the first lists.
    let (mut archive, _) = Archive::open(archive, |_| false)?;
    archive.unpack(place, most)
}

/// Its size with a flag, and where it is.
pub type Place = [u32; 2];

pub(crate) struct Archive {
    file: File,
    version: u32,
    flags: u32,
}

impl Archive {
    const NAMES: u32 = 0x3;
    const COMPRESSED: u32 = 0x4;
    const NAME_BEFORE_DATA: u32 = 0x100;
    /// In the size of a file: compressed, if the others are not, or the other way round.
    const OTHER: u32 = 0x4000_0000;

    /// The files in the `wanted` folders, with these, all in lower case. Only reads the lists, and
    /// without such a folder not even the names of the files. `None` if the archive is damaged.
    pub(crate) fn open(
        path: &Path,
        wanted: impl Fn(&str) -> bool,
    ) -> Option<(Self, Vec<(String, Place)>)> {
        let mut archive = Self {
            file: File::open(path).ok()?,
            version: 0,
            flags: 0,
        };
        let head = archive.next(36)?;
        let number = |at| u32_at(&head, at);
        (archive.version, archive.flags) = (number(4)?, number(12)?);
        let record = match archive.version {
            104 => 16,
            105 => 24,
            _ => return None,
        };
        if !head.starts_with(b"BSA\0") || archive.flags & Self::NAMES != Self::NAMES {
            return None;
        }
        let [folders, files, folder_names, file_names] = [16, 20, 24, 28].map(number);
        let (folders, files) = (folders? as usize, files? as usize);
        let records = archive.next(folders * record)?;
        // Each folder name has one byte more than its length says.
        let list = archive.next(folder_names? as usize + folders + files * 16)?;

        let (mut rest, mut before, mut found) = (&list[..], 0, Vec::new());
        for record in records.chunks(record) {
            let (length, after) = rest.split_first()?;
            let (name, after) = after.split_at_checked(usize::from(*length))?;
            let count = u32_at(record, 8)? as usize;
            let (entries, after) = after.split_at_checked(count * 16)?;
            let folder = text(name).to_lowercase();
            if wanted(&folder) {
                found.push((folder, before, entries));
            }
            rest = after;
            before += count;
        }
        if found.is_empty() {
            return Some((archive, Vec::new()));
        }
        let names = archive.next(file_names? as usize)?;
        let names: Vec<_> = names.split(|byte| *byte == 0).collect();
        let mut files = Vec::new();
        for (folder, before, entries) in found {
            for (name, entry) in names.get(before..)?.iter().zip(entries.chunks(16)) {
                let place = [u32_at(entry, 8)?, u32_at(entry, 12)?];
                files.push((format!("{folder}\\{}", text(name).to_lowercase()), place));
            }
        }
        Some((archive, files))
    }

    fn next(&mut self, size: usize) -> Option<Vec<u8>> {
        // Large textures would move many times while they are read. A damaged file can say any size.
        let most = usize::try_from(self.file.metadata().ok()?.len()).ok()?;
        let mut bytes = Vec::with_capacity(size.min(most));
        let mut part = self.file.by_ref().take(size as u64);
        part.read_to_end(&mut bytes).ok()?;
        (bytes.len() == size).then_some(bytes)
    }

    /// The older Skyrim (104) uses zlib, the Special Edition (105) LZ4.
    pub(crate) fn unpack(&mut self, [size, at]: Place, most: usize) -> Option<Vec<u8>> {
        self.file.seek(SeekFrom::Start(at.into())).ok()?;
        let packed = (size & !Self::OTHER) as usize;
        let bytes = self.next(Some(packed).filter(|size| *size <= most)?)?;
        let mut data = &bytes[..];
        if self.flags & Self::NAME_BEFORE_DATA != 0 {
            data = data.get(1 + usize::from(*data.first()?)..)?;
        }
        if (self.flags & Self::COMPRESSED != 0) == (size & Self::OTHER != 0) {
            return Some(data.to_vec());
        }
        let size = Some(u32_at(data, 0)? as usize).filter(|size| *size <= most)?;
        let data = &data[4..];
        let mut unpacked = Vec::with_capacity(size.min(data.len() * 4));
        if self.version == 105 {
            unlz4(data, size, &mut unpacked)?;
        } else {
            let limited = &mut ZlibDecoder::new(data).take(size as u64);
            limited.read_to_end(&mut unpacked).ok()?;
        }
        (unpacked.len() == size).then_some(unpacked)
    }
}

/// The LZ4 frame format, without its checksums. It never writes more than `size`.
/// <https://github.com/lz4/lz4/blob/dev/doc/lz4_Frame_format.md>
fn unlz4(data: &[u8], size: usize, out: &mut Vec<u8>) -> Option<()> {
    let flags = *data.get(4)?;
    if !data.starts_with(&0x184D_2204_u32.to_le_bytes()) {
        return None;
    }
    let has = |bit: u8, size: usize| if flags & bit != 0 { size } else { 0 };
    // The flags, the size of a block, the size of all, the number of a dictionary, a checksum.
    let mut rest = data.get(7 + has(0x8, 8) + has(0x1, 4)..)?;
    loop {
        let block = u32_at(rest, 0)?;
        if block == 0 {
            return Some(());
        }
        let length = (block & 0x7FFF_FFFF) as usize;
        let bytes = rest.get(4..length.checked_add(4)?)?;
        if block >> 31 == 1 {
            out.extend(bytes);
        } else {
            unlz4_block(bytes, size, out)?;
        }
        if out.len() > size {
            return None;
        }
        rest = rest.get(4 + length + has(0x10, 4)..)?;
    }
}

/// <https://github.com/lz4/lz4/blob/dev/doc/lz4_Block_format.md>
fn unlz4_block(mut bytes: &[u8], size: usize, out: &mut Vec<u8>) -> Option<()> {
    let next = |bytes: &mut &[u8]| {
        let (first, rest) = bytes.split_first()?;
        *bytes = rest;
        Some(*first)
    };
    let length = |bytes: &mut &[u8], start: u8| {
        let mut length = usize::from(start);
        let mut more = start == 15;
        while more {
            let next = next(bytes)?;
            length += usize::from(next);
            more = next == 255;
        }
        Some(length)
    };
    while let Some(token) = next(&mut bytes) {
        let literals = length(&mut bytes, token >> 4)?;
        let (part, rest) = bytes.split_at_checked(literals)?;
        out.extend(part);
        bytes = rest;
        // The last part has nothing to repeat.
        let Some(low) = next(&mut bytes) else {
            return Some(());
        };
        let back = usize::from(u16::from_le_bytes([low, next(&mut bytes)?]));
        let count = length(&mut bytes, token & 15)? + 4;
        let from = out.len().checked_sub(back).filter(|_| back > 0)?;
        if out.len() + count > size {
            return None;
        }
        let end = out.len() + count;
        // It can repeat what it is just writing.
        while out.len() < end {
            let part = (end - out.len()).min(out.len() - from);
            out.extend_from_within(from..from + part);
        }
    }
    Some(())
}
