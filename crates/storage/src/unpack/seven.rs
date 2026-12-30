//! 7z archives. Many files share one compressed block there, so that whatever comes before a
//! file in its block has to be unpacked to reach it.
use super::{
    bomb, damaged, limit,
    pieces::{self, Piece, Pieces},
    pool::POOL,
    rar, report,
    threads::{self, lock, Shared, Work},
    unsafe_file, whole, Listed, Names, Part, Reader, Report, Take, LINK, SMALL,
};
use crate::{Failure, Result};
use sevenz_rust2::{Archive, Block, BlockDecoder, EncoderMethod, Error, Password};
use std::{
    collections::{BTreeSet, HashMap},
    fs::File,
    io::{self, Cursor, Read, Seek},
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering::Relaxed},
        mpsc::{sync_channel, Receiver, SyncSender},
        Arc, Mutex, OnceLock, RwLock,
    },
    thread,
};

pub(super) const SIGNATURE: &[u8] = b"7z\xBC\xAF\x27\x1C";
/// For the list of files. 500,000 names take a fraction of this.
const LIST_KB: usize = 512 * 1024;
/// For the dictionaries of a block, 1 GB and what the decoder adds. 7-Zip uses 64 MB for Ultra.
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
    /// Of each block, once somebody needs it.
    pub(super) pieces: Vec<OnceLock<Vec<Piece>>>,
}
/// What has to be done to get the wanted files out of a block.
struct Job {
    index: usize,
    /// The place of the last wanted file in the block, and where its contents end.
    last: usize,
    end: u64,
    files: Vec<Wanted>,
    /// The pieces that have them, if that is faster than to unpack the block from its start.
    pieces: Vec<Piece>,
    at_once: usize,
}
struct Wanted {
    number: usize,
    start: u64,
    bytes: u64,
    crc: u32,
}
impl Job {
    fn packed_apart(&self) -> bool {
        self.at_once > 0
    }
    /// How much of the block has to be unpacked.
    fn work(&self) -> u64 {
        match self.packed_apart() {
            true => self.pieces.iter().map(|piece| piece.bytes).sum(),
            false => self.end,
        }
    }
    /// How much is read of what was unpacked.
    fn read(&self) -> u64 {
        match self.packed_apart() {
            true => self.files.iter().map(|file| file.bytes).sum(),
            false => self.end,
        }
    }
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
            return Err(unsafe_file(&entry.name, LINK));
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
        pieces: archive.blocks.iter().map(|_| OnceLock::new()).collect(),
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

/// How much memory the dictionaries of a block take at most. The decoder never makes one larger than
/// what it unpacks.
fn dictionaries(block: &Block) -> u64 {
    let coders = block.coders.iter().enumerate();
    let sizes = coders.map(|(at, coder)| match coder.encoder_method_id() {
        EncoderMethod::ID_LZMA | EncoderMethod::ID_LZMA2 => {
            dictionary(coder.properties()).min(block.get_unpack_size_at_index(at))
        }
        _ => 0,
    });
    // What the decoder adds, with some room.
    sizes.sum::<u64>() + (8 << 20)
}

fn dictionary(properties: &[u8]) -> u64 {
    match *properties {
        // LZMA2 has half a power of two in a byte.
        [bits] => (2 | u64::from(bits & 1)) << (bits / 2 + 11).min(31),
        [_, a, b, c, d] => u32::from_le_bytes([a, b, c, d]).into(),
        _ => 0,
    }
}

/// Fails at the end of a file that does not have this checksum.
struct Checked<R> {
    input: R,
    hash: crc32fast::Hasher,
    crc: u32,
}
impl<R: Read> Read for Checked<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.input.read(buf)?;
        self.hash.update(&buf[..n]);
        if n == 0 && !buf.is_empty() && self.crc != self.hash.clone().finalize() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(n)
    }
}

/// The contents of a file on their way to the thread that takes them.
struct Parts {
    now: Cursor<Vec<u8>>,
    /// More of a large file, which is still being unpacked.
    rest: Option<Receiver<io::Result<Vec<u8>>>>,
}
impl Read for Parts {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let n = self.now.read(buf)?;
            let next = self.rest.as_ref().filter(|_| n == 0 && !buf.is_empty());
            match next.and_then(|rest| rest.recv().ok()) {
                Some(part) => self.now = Cursor::new(part?),
                None => return Ok(n),
            }
        }
    }
}
type Give = SyncSender<(usize, Parts)>;

/// Gives a file to a thread that takes it. What is in a block has to be unpacked in order, and to
/// hash and write it here would only delay the next file.
fn hand(number: usize, bytes: u64, input: &mut dyn Read, give: &Give) -> Result<()> {
    // Nothing here fails because the others are gone. If they are, they said why.
    if bytes <= SMALL {
        let now = Cursor::new(whole(input, bytes)?);
        let _ = give.send((number, Parts { now, rest: None }));
        return Ok(());
    }
    let (send, rest) = sync_channel(4);
    let (now, rest) = (Cursor::default(), Some(rest));
    let _ = give.send((number, Parts { now, rest }));
    loop {
        let mut part = Vec::with_capacity(SMALL as usize);
        match (&mut *input).take(SMALL).read_to_end(&mut part) {
            Ok(0) => return Ok(()),
            Ok(_) => drop(send.send(Ok(part))),
            Err(error) => {
                drop(send.send(Err(error.kind().into())));
                return Err(damaged());
            }
        }
    }
}

impl Seven {
    /// How many bytes have to be unpacked for these files.
    pub(super) fn work(&self, wanted: &BTreeSet<usize>) -> u64 {
        self.jobs(&self.names(wanted)).iter().map(Job::work).sum()
    }
    /// How many bytes there are in their blocks up to these files.
    pub(super) fn before(&self, wanted: &BTreeSet<usize>) -> u64 {
        self.jobs(&self.names(wanted))
            .iter()
            .map(|job| job.end)
            .sum()
    }
    fn names(&self, wanted: &BTreeSet<usize>) -> HashMap<&str, usize> {
        // Names are different from each other, since their keys are.
        let files = wanted
            .iter()
            .map(|&i| (&self.archive.files[self.places[i]], i));
        let files = files.filter(|(file, _)| file.has_stream);
        files.map(|(file, i)| (file.name.as_str(), i)).collect()
    }

    /// The pieces of a block. None if it has another compression, or if anything about it is odd.
    fn pieces(&self, index: usize) -> &[Piece] {
        let find = || {
            let (password, mut file) = (Password::empty(), self.file.clone());
            let decoder = block(&self.archive, index, &password, &mut file);
            let files = decoder.entries().iter();
            let known = files.clone().all(|file| file.has_crc || !file.has_stream);
            let bytes = files.fold(0u64, |sum, file| sum.saturating_add(file.size));
            let block = &self.archive.blocks[index];
            let ([coder], true) = (&block.coders[..], known) else {
                return None;
            };
            let lzma2 = coder.encoder_method_id() == EncoderMethod::ID_LZMA2;
            if !lzma2 || coder.properties().len() != 1 || bytes != block.get_unpack_size() {
                return None;
            }
            let map = &self.archive.stream_map;
            let stream = *map.block_first_pack_stream_index().get(index)?;
            let at = self.archive.pack_pos().checked_add(32)?;
            let at = at.checked_add(*map.pack_stream_offsets().get(stream)?)?;
            let packed = *self.archive.pack_sizes().get(stream)?;
            pieces::find(&self.file, at, packed, bytes).ok()
        };
        self.pieces[index].get_or_init(|| find().unwrap_or_default())
    }

    /// The blocks that have these files.
    fn jobs(&self, names: &HashMap<&str, usize>) -> Vec<Job> {
        let password = Password::empty();
        let mut file = self.file.clone();
        let mut jobs = Vec::new();
        for index in 0..self.archive.blocks.len() {
            let decoder = block(&self.archive, index, &password, &mut file);
            let (mut end, mut last, mut files) = (0u64, 0, Vec::new());
            for (entry, at) in decoder.entries().iter().zip(0..) {
                let start = end;
                end = end.saturating_add(entry.size);
                if let Some(&number) = names.get(entry.name.as_str()) {
                    last = at;
                    files.push(Wanted {
                        number,
                        start,
                        bytes: entry.size,
                        crc: entry.crc as u32,
                    });
                }
            }
            let Some(file) = files.last() else { continue };
            jobs.push(Job {
                index,
                last,
                end: file.start.saturating_add(file.bytes),
                files,
                pieces: Vec::new(),
                at_once: 0,
            });
        }
        let (threads, memory) = (threads::count(), POOL.most());
        let across = jobs.len().min(threads) as u64;
        for job in &mut jobs {
            let all = self.pieces(job.index);
            if all.len() < 2 {
                continue;
            }
            let mut files = job.files.iter().peekable();
            let needed = all.iter().copied().filter(|piece| {
                while files
                    .next_if(|file| file.start + file.bytes <= piece.start)
                    .is_some()
                {}
                files.peek().is_some_and(|file| file.start < piece.end())
            });
            let needed: Vec<_> = needed.collect();
            let properties = self.archive.blocks[job.index].coders[0].properties();
            let at_once = pieces::at_once(&needed, dictionary(properties), memory, threads);
            let work = needed.iter().map(|piece| piece.bytes).sum::<u64>();
            let side_by_side = at_once.min(needed.len()) as u64;
            // Blocks are unpacked side by side too, but those with pieces go one after another.
            if u128::from(work) * u128::from(across)
                < u128::from(job.end) * u128::from(side_by_side)
            {
                (job.pieces, job.at_once) = (needed, at_once);
            }
        }
        jobs
    }

    pub(super) fn read(
        &self,
        wanted: &BTreeSet<usize>,
        stage: &'static str,
        take: &Take<'_>,
        f: &mut Report<'_>,
    ) -> Result<()> {
        for &i in wanted {
            if !self.archive.files[self.places[i]].has_stream {
                take(i, &mut io::empty())?;
            }
        }
        let names = self.names(wanted);
        let mut jobs = self.jobs(&names);
        let total = jobs.iter().map(Job::read).sum();
        jobs.sort_by_key(|job| !job.packed_apart());
        // Blocks do not need each other. Other threads take the files from there.
        let threads = threads::count();
        let readers = threads.min(jobs.len());
        // One that is unpacked in pieces uses all threads and most of the memory.
        let turn = RwLock::new(());
        let next = AtomicUsize::new(0);
        let (give, get) = sync_channel::<(usize, Parts)>(2 * threads);
        // Only the threads that take have it, so that nobody waits for them once they are gone.
        let get = Arc::new(Mutex::new(get));
        let (jobs, names, next, turn) = (&jobs, &names, &next, &turn);
        let mut work: Vec<Work<'_>> = Vec::new();
        for _ in 0..readers {
            let give = give.clone();
            work.push(Box::new(move |shared| {
                while let Some(job) = jobs.get(next.fetch_add(1, Relaxed)) {
                    if job.packed_apart() {
                        let _alone = turn.write();
                        self.unpack_pieces(job, &give, shared)?;
                    } else {
                        let _together = turn.read();
                        let memory = dictionaries(&self.archive.blocks[job.index]);
                        let _share = POOL.share(memory, shared.turn, || shared.go_on())?;
                        self.unpack(job, names, &give, shared)?;
                    }
                }
                Ok(())
            }));
        }
        drop(give);
        for _ in 0..threads.min(names.len()) {
            let get = get.clone();
            work.push(Box::new(move |shared| {
                loop {
                    let Ok((i, mut parts)) = lock(&get).recv() else {
                        return Ok(());
                    };
                    // After a failure, this only empties the queue.
                    if !shared.has_ended() {
                        take(i, &mut parts).unwrap_or_else(|failure| shared.fail(failure));
                    }
                }
            }));
        }
        drop(get);
        Shared::default().run(work, stage, total, f)
    }

    /// Unpacks the pieces of a block that have the wanted files, several at once.
    fn unpack_pieces(&self, job: &Job, give: &Give, shared: &Shared) -> Result<()> {
        let properties = self.archive.blocks[job.index].coders[0].properties();
        thread::scope(|scope| {
            let mut pieces = Pieces {
                scope,
                file: self.file.clone(),
                dictionary: (dictionary(properties), properties[0]),
                memory_kb: DECODER_KB,
                at_once: job.at_once,
                left: job.pieces.iter().copied().collect(),
                turn: shared.turn,
                go_on: || shared.go_on(),
                running: Default::default(),
                wish: None,
                now: None,
                at: 0,
            };
            let mut unpack = |file: &Wanted| {
                pieces.at = file.start;
                let mut input = Checked {
                    input: shared.watch((&mut pieces).take(file.bytes)),
                    hash: Default::default(),
                    crc: file.crc,
                };
                hand(file.number, file.bytes, &mut input, give)
            };
            // The threads of the pieces only end early if they know about a failure.
            let done = job.files.iter().try_for_each(&mut unpack);
            done.unwrap_or_else(|failure| shared.fail(failure));
            shared.go_on()
        })
    }

    /// Unpacks one block from its start up to its last wanted file.
    fn unpack(
        &self,
        &Job { index, last, .. }: &Job,
        names: &HashMap<&str, usize>,
        give: &Give,
        shared: &Shared,
    ) -> Result<()> {
        let password = Password::empty();
        let mut file = self.file.clone();
        let decoder = block(&self.archive, index, &password, &mut file);
        let (mut at, mut failure) = (0, None);
        let result = decoder.for_each_entries(&mut |entry, input| {
            let mut input = shared.watch(input);
            let taken = match names.get(entry.name.as_str()) {
                Some(&i) => hand(i, entry.size, &mut input, give),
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
