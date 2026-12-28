//! 7z archives. Many files share one compressed block there, so that whatever comes before a
//! file in its block has to be unpacked to reach it.
use super::{
    bomb, damaged, limit, rar, report, unsafe_file, Listed, Names, Reader, Report, Take, Watched,
};
use crate::{Failure, Result};
use sevenz_rust2::{Archive, BlockDecoder, EncoderMethod, Error, Password};
use std::{
    collections::{BTreeSet, HashMap},
    fs::File,
    io::{self, Seek},
    path::Path,
};

pub(super) const SIGNATURE: &[u8] = b"7z\xBC\xAF\x27\x1C";
/// For the list of files. 50,000 long names take a fraction of this.
const LIST_KB: usize = 128 * 1024;
/// For the dictionary of a block, 1 GB and what the decoder adds. 7-Zip uses 64 MB for Ultra.
const DECODER_KB: usize = 1025 * 1024;
/// What Atrium reads itself. 7-Zip only uses the last two if the user picks them by hand.
const METHODS: [&[u8]; 14] = [
    EncoderMethod::ID_COPY,
    EncoderMethod::ID_LZMA,
    EncoderMethod::ID_LZMA2,
    EncoderMethod::ID_BCJ_X86,
    EncoderMethod::ID_BCJ2,
    EncoderMethod::ID_DELTA,
    EncoderMethod::ID_BCJ_ARM,
    EncoderMethod::ID_BCJ_ARM64,
    EncoderMethod::ID_BCJ_ARM_THUMB,
    EncoderMethod::ID_BCJ_PPC,
    EncoderMethod::ID_BCJ_IA64,
    EncoderMethod::ID_BCJ_SPARC,
    EncoderMethod::ID_BZIP2,
    EncoderMethod::ID_DEFLATE,
];
/// What another program has to unpack: PPMd, Deflate64, and Zstandard, Brotli and LZ4 of the
/// versions of 7-Zip that have them.
const FOREIGN: [&[u8]; 5] = [
    &[3, 4, 1],
    &[4, 1, 9],
    &[4, 0xF7, 0x11, 1],
    &[4, 0xF7, 0x11, 2],
    &[4, 0xF7, 0x11, 4],
];

pub(super) struct Seven {
    file: File,
    archive: Archive,
    /// Where each file is in the archive's own list.
    places: Vec<usize>,
}

fn refused(error: Error) -> Failure {
    match error {
        Error::UnsupportedCompressionMethod(_)
        | Error::Unsupported(_)
        | Error::PasswordRequired
        | Error::MaxMemLimited { .. } => unsupported(),
        _ => damaged(),
    }
}
fn unsupported() -> Failure {
    Failure::new(
        "UNSUPPORTED_7Z",
        "This 7z archive has a password or a compression that Atrium cannot read. Extract it with 7-Zip, pack the files as a ZIP archive, and import that.",
    )
}

pub(super) fn open(mut file: File, path: &Path, f: &mut Report<'_>) -> Result<(Listed, Reader)> {
    report(f, "Checking files", 0, 0)?;
    file.rewind()?;
    let packed = file.metadata()?.len();
    let archive =
        Archive::read_with_memory_limit(&mut file, &Password::empty(), LIST_KB).map_err(refused)?;
    if archive.files.len() > super::MAX_ENTRIES {
        return Err(limit());
    }
    let coders = archive.blocks.iter().flat_map(|block| &block.coders);
    let mut methods = coders.map(|coder| coder.encoder_method_id());
    let foreign = methods.clone().any(|method| FOREIGN.contains(&method));
    if methods.any(|method| !METHODS.contains(&method) && !FOREIGN.contains(&method)) {
        return Err(unsupported());
    }
    let mut names = Names::default();
    let mut places = Vec::new();
    for (i, entry) in archive.files.iter().enumerate() {
        let folder = entry.is_directory;
        let attributes = entry.windows_attributes;
        // 7-Zip keeps the Unix mode in the upper half and marks that with a bit.
        let mode = match attributes & 0x8000 {
            0 => 0,
            _ => (attributes >> 16) & 0o170000,
        };
        // An anti-item asks to delete a file, and the other bit is for links on Windows.
        if entry.is_anti_item
            || attributes & 0x400 != 0
            || (mode != 0 && mode != if folder { 0o040000 } else { 0o100000 })
            || (folder && entry.has_stream)
        {
            return Err(unsafe_file(&entry.name));
        }
        names.add(&[&entry.name], folder, entry.size)?;
        if !folder {
            places.push(i);
        }
    }
    if bomb(names.total, packed) {
        return Err(limit());
    }
    let listed = names.finish()?;
    if foreign {
        let promised = places.iter().map(|&at| {
            let file = &archive.files[at];
            // An empty file has no checksum.
            let known = file.has_crc || file.size == 0;
            (file.size, known.then_some(file.crc as u32))
        });
        let (listed, unpacked) = rar::unpack(path, promised.collect(), f)?;
        return Ok((listed, Reader::Unpacked(unpacked)));
    }
    let seven = Seven {
        file,
        archive,
        places,
    };
    Ok((listed, Reader::Seven(Box::new(seven))))
}

fn block<'a>(
    archive: &'a Archive,
    index: usize,
    password: &'a Password,
    file: &'a mut File,
) -> BlockDecoder<'a, File> {
    BlockDecoder::new_with_memory_limit(1, DECODER_KB, index, archive, password, file)
}

/// The blocks that have these files, each with the place of the last one. Also returns how many
/// bytes have to be unpacked for them.
fn blocks(
    archive: &Archive,
    file: &mut File,
    names: &HashMap<&str, usize>,
) -> (Vec<(usize, usize)>, u64) {
    let password = Password::empty();
    let mut blocks = Vec::new();
    let mut total = 0;
    for index in 0..archive.blocks.len() {
        let decoder = block(archive, index, &password, file);
        let entries = decoder.entries();
        let last = entries
            .iter()
            .rposition(|entry| names.contains_key(entry.name.as_str()));
        if let Some(last) = last {
            blocks.push((index, last));
            total += entries[..=last].iter().map(|entry| entry.size).sum::<u64>();
        }
    }
    (blocks, total)
}

impl Seven {
    /// How many bytes have to be unpacked to get to these files.
    pub(super) fn work(&mut self, wanted: &BTreeSet<usize>) -> u64 {
        let name = |&i: &usize| (self.archive.files[self.places[i]].name.as_str(), i);
        let names = wanted.iter().map(name).collect();
        blocks(&self.archive, &mut self.file, &names).1
    }

    pub(super) fn read(
        &mut self,
        wanted: &BTreeSet<usize>,
        stage: &'static str,
        take: &mut Take<'_>,
        f: &mut Report<'_>,
    ) -> Result<()> {
        // Names are different from each other, since their keys are.
        let mut names = HashMap::new();
        for &i in wanted {
            let entry = &self.archive.files[self.places[i]];
            if entry.has_stream {
                names.insert(entry.name.as_str(), i);
            } else {
                take(i, &mut io::empty())?;
            }
        }
        let password = Password::empty();
        let (blocks, total) = blocks(&self.archive, &mut self.file, &names);
        let mut done = 0;
        for (index, last) in blocks {
            let mut at = 0;
            let mut failure = None;
            let decoder = block(&self.archive, index, &password, &mut self.file);
            let result = decoder.for_each_entries(&mut |entry, input| {
                let mut stopped = None;
                let mut input = Watched {
                    input,
                    stage,
                    done: &mut done,
                    total,
                    report: &mut *f,
                    stopped: &mut stopped,
                };
                let taken = match names.get(entry.name.as_str()) {
                    Some(&i) => take(i, &mut input),
                    None => Ok(()),
                };
                // The next file comes after the rest of this one.
                let rest = taken
                    .and_then(|()| io::copy(&mut input, &mut io::sink()).map_err(|_| damaged()));
                let result = rest.map(drop);
                failure = result.err().map(|failure| stopped.unwrap_or(failure));
                at += 1;
                Ok(failure.is_none() && at <= last)
            });
            if let Some(failure) = failure {
                return Err(failure);
            }
            result.map_err(refused)?;
        }
        report(f, stage, done, total)
    }
}
