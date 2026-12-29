//! 7z archives. Many files share one compressed block there, so that whatever comes before a
//! file in its block has to be unpacked to reach it.
use super::{
    bomb, damaged, limit, rar, report,
    threads::{self, lock, Shared, Work},
    unsafe_file, whole, Listed, Names, Part, Reader, Report, Take, SMALL,
};
use crate::{Failure, Result};
use sevenz_rust2::{Archive, Block, BlockDecoder, EncoderMethod, Error, Password};
use std::{
    collections::{BTreeSet, HashMap},
    fs::File,
    io::{self, Seek},
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering::Relaxed},
        mpsc::{sync_channel, SyncSender},
        Arc, Mutex,
    },
};

pub(super) const SIGNATURE: &[u8] = b"7z\xBC\xAF\x27\x1C";
/// For the list of files. 500,000 names take a fraction of this.
const LIST_KB: usize = 512 * 1024;
/// For the dictionaries of all blocks that are unpacked at once, 1 GB and what the decoder adds.
/// 7-Zip uses 64 MB for Ultra.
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
    file: Part,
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
        file: Part::new(file)?,
        archive,
        places,
    };
    Ok((listed, Reader::Seven(Box::new(seven))))
}

fn block<'a>(
    archive: &'a Archive,
    index: usize,
    password: &'a Password,
    file: &'a mut Part,
) -> BlockDecoder<'a, Part> {
    BlockDecoder::new_with_memory_limit(1, DECODER_KB, index, archive, password, file)
}

/// The blocks that have these files, each with the place of the last one. Also returns how many
/// bytes have to be unpacked for them.
fn blocks(
    archive: &Archive,
    file: &mut Part,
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

/// How much memory the dictionaries of a block take at most. The decoder never makes one larger than
/// what it unpacks.
fn dictionaries(block: &Block) -> usize {
    let size = |properties: &[u8]| match *properties {
        // LZMA2 has half a power of two in a byte.
        [bits] => (2 | u64::from(bits & 1)) << (bits / 2 + 11).min(31),
        [_, a, b, c, d] => u32::from_le_bytes([a, b, c, d]).into(),
        _ => 0,
    };
    let coders = block.coders.iter().enumerate();
    let sizes = coders.map(|(at, coder)| match coder.encoder_method_id() {
        EncoderMethod::ID_LZMA | EncoderMethod::ID_LZMA2 => {
            size(coder.properties()).min(block.get_unpack_size_at_index(at))
        }
        _ => 0,
    });
    // What the decoder adds, with some room.
    (sizes.sum::<u64>() / 1024) as usize + 8 * 1024
}

impl Seven {
    /// How many bytes have to be unpacked to get to these files.
    pub(super) fn work(&self, wanted: &BTreeSet<usize>) -> u64 {
        let name = |&i: &usize| (self.archive.files[self.places[i]].name.as_str(), i);
        let names = wanted.iter().map(name).collect();
        blocks(&self.archive, &mut self.file.clone(), &names).1
    }

    pub(super) fn read(
        &self,
        wanted: &BTreeSet<usize>,
        stage: &'static str,
        take: &Take<'_>,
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
        let (blocks, total) = blocks(&self.archive, &mut self.file.clone(), &names);
        // Blocks do not need each other. What is in one has to be unpacked in order, so other
        // threads take the small files from there, which can take longer to write than to unpack.
        let threads = threads::count();
        let memory = blocks.iter().map(|(at, _)| &self.archive.blocks[*at]);
        let memory = memory.map(dictionaries).max().unwrap_or(1);
        let readers = threads.min(blocks.len()).min(DECODER_KB / memory).max(1);
        let next = AtomicUsize::new(0);
        let (give, get) = sync_channel::<(usize, Vec<u8>)>(2 * threads);
        // Only the threads that take have it, so that nobody waits for them once they are gone.
        let get = Arc::new(Mutex::new(get));
        let (blocks, names, next) = (&blocks, &names, &next);
        let mut work: Vec<Work<'_>> = Vec::new();
        for _ in 0..readers {
            let give = give.clone();
            work.push(Box::new(move |shared| {
                while let Some(&block) = blocks.get(next.fetch_add(1, Relaxed)) {
                    self.unpack(block, names, &give, take, shared)?;
                }
                Ok(())
            }));
        }
        drop(give);
        for _ in 0..threads.min(names.len()) {
            let get = get.clone();
            work.push(Box::new(move |shared| {
                loop {
                    let Ok((i, bytes)) = lock(&get).recv() else {
                        return Ok(());
                    };
                    // After a failure, this only empties the queue.
                    if !shared.has_ended() {
                        take(i, &mut &bytes[..]).unwrap_or_else(|failure| shared.fail(failure));
                    }
                }
            }));
        }
        drop(get);
        Shared::default().run(work, stage, total, f)
    }

    /// Unpacks one block up to its last wanted file.
    fn unpack(
        &self,
        (index, last): (usize, usize),
        names: &HashMap<&str, usize>,
        give: &SyncSender<(usize, Vec<u8>)>,
        take: &Take<'_>,
        shared: &Shared,
    ) -> Result<()> {
        let password = Password::empty();
        let mut file = self.file.clone();
        let decoder = block(&self.archive, index, &password, &mut file);
        let (mut at, mut failure) = (0, None);
        let result = decoder.for_each_entries(&mut |entry, input| {
            let mut input = shared.watch(input);
            let taken = match names.get(entry.name.as_str()) {
                Some(&i) if entry.size <= SMALL => whole(&mut input, entry.size).map(|bytes| {
                    // This only fails if the others are gone, and then they said why.
                    let _ = give.send((i, bytes));
                }),
                Some(&i) => take(i, &mut input),
                None => Ok(()),
            };
            // The next file comes after the rest of this one.
            let rest =
                taken.and_then(|()| io::copy(&mut input, &mut io::sink()).map_err(|_| damaged()));
            failure = rest.err();
            at += 1;
            Ok(failure.is_none() && at <= last)
        });
        match failure {
            Some(failure) => Err(failure),
            None => result.map(drop).map_err(refused),
        }
    }
}
