//! 7-Zip compresses a large block in pieces that do not need each other, so that it can use several
//! cores. They unpack side by side as well, and nobody has to unpack those without a wanted file.
//!
//! The package for 7z archives does that itself, but only without a limit on the memory, since an
//! archive decides how large its pieces are. So this looks at their sizes first. The package then
//! gets each piece as a small archive of its own.
use super::{
    damaged,
    pool::{Share, Wish, POOL, TICK},
    Part,
};
use crate::Result;
use sevenz_rust2::{Archive, BlockDecoder, Password};
use std::{
    collections::VecDeque,
    io::{self, BufReader, ErrorKind, Read, Seek, SeekFrom},
    sync::mpsc::{sync_channel, Receiver, RecvTimeoutError},
    thread::Scope,
};

/// Packers make steps of about 64 KB or more. With many smaller ones, it would take long to look at
/// all of them.
const STEP: u64 = 16 << 10;

/// A part of a stream of LZMA2 that starts without knowing anything about what is before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Piece {
    /// Where it is in the archive.
    at: u64,
    packed: u64,
    /// Where its contents start in the block.
    pub start: u64,
    pub bytes: u64,
}
impl Piece {
    pub fn end(&self) -> u64 {
        self.start + self.bytes
    }
    /// What it takes to unpack it. The decoder never makes a dictionary larger than the contents.
    fn memory(&self, dictionary: u64) -> u64 {
        self.bytes.saturating_add(self.bytes.min(dictionary))
    }
}

/// The pieces of the stream in this part of the file. It has to unpack to this size.
pub(super) fn find(file: &Part, at: u64, packed: u64, bytes: u64) -> io::Result<Vec<Piece>> {
    let wrong = || io::Error::from(ErrorKind::InvalidData);
    let mut file = file.clone();
    file.seek(SeekFrom::Start(at))?;
    // The headers are up to 64 KB apart.
    let mut input = BufReader::with_capacity(16, file);
    let mut pieces: Vec<Piece> = Vec::new();
    let (mut done, mut start) = (0, 0);
    let mut steps = 1000 + packed.saturating_add(bytes) / STEP;
    while done < packed {
        steps = steps.checked_sub(1).ok_or_else(wrong)?;
        let mut head = [0; 6];
        input.read_exact(&mut head[..1])?;
        let kind = head[0];
        let len = match kind {
            0 => break,
            // Not compressed.
            1 | 2 => 3,
            0x80..=0xBF => 5,
            0xC0.. => 6,
            _ => return Err(wrong()),
        };
        input.read_exact(&mut head[1..len])?;
        let two = |at: usize| u64::from(u16::from_be_bytes([head[at], head[at + 1]])) + 1;
        let (out, body) = match kind {
            1 | 2 => (two(1), two(1)),
            _ => ((u64::from(kind & 0x1F) << 16) + two(1), two(3)),
        };
        // These two begin with an empty dictionary.
        if kind == 1 || kind >= 0xE0 {
            pieces.push(Piece {
                at: at + done,
                packed: 0,
                start,
                bytes: 0,
            });
        }
        let piece = pieces.last_mut().ok_or_else(wrong)?;
        let size = len as u64 + body;
        (piece.packed, piece.bytes) = (piece.packed + size, piece.bytes + out);
        (done, start) = (done + size, start + out);
        input.seek_relative(body as i64)?;
    }
    if start != bytes || done >= packed {
        return Err(wrong());
    }
    Ok(pieces)
}

/// How many of these can be unpacked at once with this much memory, beside one that is being read.
pub(super) fn at_once(pieces: &[Piece], dictionary: u64, memory: u64, threads: usize) -> usize {
    let largest = pieces.iter().max_by_key(|piece| piece.bytes);
    let Some(largest) = largest else { return 0 };
    let each = largest.memory(dictionary).max(1);
    ((memory.saturating_sub(largest.bytes) / each) as usize).min(threads)
}

/// Unpacks a piece. `dictionary` is how the archive says the size of the dictionary.
fn unpack(
    file: Part,
    piece: Piece,
    dictionary: u8,
    memory_kb: usize,
    go_on: impl Fn() -> Result<()>,
) -> Result<Vec<u8>> {
    let mut small = Small::new(file, piece, dictionary);
    let password = Password::empty();
    let archive = Archive::read_with_memory_limit(&mut small, &password, memory_kb);
    let archive = archive.map_err(|_| damaged())?;
    let mut out = Vec::with_capacity(piece.bytes as usize);
    let mut stopped = Ok(());
    let decoder =
        BlockDecoder::new_with_memory_limit(1, memory_kb, 0, &archive, &password, &mut small);
    let done = decoder.for_each_entries(&mut |_, input| loop {
        stopped = go_on();
        if stopped.is_err() || input.take(1 << 20).read_to_end(&mut out)? == 0 {
            return Ok(false);
        }
    });
    stopped?;
    match done {
        Ok(_) if out.len() as u64 == piece.bytes => Ok(out),
        _ => Err(damaged()),
    }
}

/// What the pieces unpack to, in their order. Reads as if everything in between was there.
pub(super) struct Pieces<'scope, 'env, G> {
    pub scope: &'scope Scope<'scope, 'env>,
    pub file: Part,
    /// Its size, and how the archive says that.
    pub dictionary: (u64, u8),
    pub memory_kb: usize,
    pub at_once: usize,
    /// Those that are still to come.
    pub left: VecDeque<Piece>,
    /// See `threads::in_turn`.
    pub turn: u64,
    pub go_on: G,
    pub running: VecDeque<Running>,
    /// For another piece beside those that run.
    pub wish: Option<Wish>,
    /// The one that is being read, and its contents.
    pub now: Option<(Piece, Unpacked)>,
    /// The place in the block.
    pub at: u64,
}
/// With the memory that it has from the pool.
type Unpacked = (Vec<u8>, Share<'static>);
type Running = (Piece, Receiver<Result<Unpacked>>);
impl<'scope, G> Pieces<'scope, '_, G>
where
    G: Fn() -> Result<()> + Copy + Send + 'scope,
{
    fn next(&mut self) -> Result<()> {
        // Frees the memory before another piece needs some.
        self.now = None;
        loop {
            self.start()?;
            let (piece, get) = self.running.front().ok_or_else(damaged)?;
            match get.recv_timeout(TICK) {
                Ok(contents) => {
                    self.now = Some((*piece, contents?));
                    self.running.pop_front();
                    return Ok(());
                }
                // Another one can have a share by now.
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(damaged()),
            }
        }
    }
    /// Unpacks as many pieces as there can be at once.
    fn start(&mut self) -> Result<()> {
        while self.running.len() < self.at_once {
            let Some(&piece) = self.left.front() else {
                break;
            };
            let (size, dictionary) = self.dictionary;
            let memory = piece.memory(size);
            // It has nothing else while it waits.
            let share = match self.running.is_empty() {
                true => {
                    self.wish = None;
                    POOL.share(memory, self.turn, self.go_on)?
                }
                false => match POOL.try_share(memory, self.turn, &mut self.wish) {
                    Some(share) => share,
                    None => break,
                },
            };
            self.left.pop_front();
            let (give, get) = sync_channel(1);
            let (file, go_on, memory_kb) = (self.file.clone(), self.go_on, self.memory_kb);
            self.scope.spawn(move || {
                let mut share = share;
                let contents = unpack(file, piece, dictionary, memory_kb, go_on);
                share.keep(piece.bytes);
                let _ = give.send(contents.map(|contents| (contents, share)));
            });
            self.running.push_back((piece, get));
        }
        Ok(())
    }
}
impl<'scope, G> Read for Pieces<'scope, '_, G>
where
    G: Fn() -> Result<()> + Copy + Send + 'scope,
{
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if let Some((piece, (contents, _))) = &self.now {
                if (piece.start..piece.end()).contains(&self.at) {
                    let from = (self.at - piece.start) as usize;
                    let n = (&contents[from..]).read(buf)?;
                    self.at += n as u64;
                    return Ok(n);
                }
            }
            // Why it ended is known already, or it is damage.
            self.next().map_err(|_| ErrorKind::InvalidData)?;
        }
    }
}

/// An archive with a single piece, which stays where it is.
struct Small {
    head: Vec<u8>,
    file: Part,
    piece: Piece,
    tail: Vec<u8>,
    at: u64,
}
impl Small {
    fn new(file: Part, piece: Piece, dictionary: u8) -> Self {
        // The piece needs an end of its own.
        let packed = piece.packed + 1;
        let number = |n: u64| [&[0xFF][..], &n.to_le_bytes()].concat();
        let list = [
            // One stream, at the start and of this size.
            &[1, 4, 6, 0, 1, 9][..],
            &number(packed),
            // One block with one coder, which is LZMA2.
            &[0, 7, 0x0B, 1, 0, 1, 0x21, 0x21, 1, dictionary, 0x0C],
            &number(piece.bytes),
            // It has one file with the name `a`.
            &[0, 8, 0, 0, 5, 1, 0x11, 5, 0, b'a', 0, 0, 0, 0, 0],
        ]
        .concat();
        let place = [
            &packed.to_le_bytes()[..],
            &(list.len() as u64).to_le_bytes(),
            &crc32fast::hash(&list).to_le_bytes(),
        ]
        .concat();
        let sum = crc32fast::hash(&place).to_le_bytes();
        Self {
            head: [super::seven::SIGNATURE, &[0, 4], &sum, &place].concat(),
            file,
            piece,
            tail: [&[0], &list[..]].concat(),
            at: 0,
        }
    }
}
impl Read for Small {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let (head, packed) = (self.head.len() as u64, self.piece.packed);
        let n = if self.at < head {
            (&self.head[self.at as usize..]).read(buf)?
        } else if self.at < head + packed {
            let at = self.at - head;
            self.file.seek(SeekFrom::Start(self.piece.at + at))?;
            (&mut self.file).take(packed - at).read(buf)?
        } else {
            let at = (self.at - head - packed).min(self.tail.len() as u64);
            (&self.tail[at as usize..]).read(buf)?
        };
        self.at += n as u64;
        Ok(n)
    }
}
impl Seek for Small {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let bytes = (self.head.len() + self.tail.len()) as u64 + self.piece.packed;
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => bytes.checked_add_signed(by),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        self.at = at.ok_or(ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}
