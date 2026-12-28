//! Archives are always unpacked into a fresh private directory. A member name is
//! catalogue metadata, never a destination passed to the OS.
mod rar;
mod seven;
#[cfg(test)]
mod tests;

use crate::{
    journal::{hand_over, retry},
    library::Progress,
    path_key::check_path,
    Failure, Result,
};
use md5::Md5;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs::{self, File},
    io::{self, BufReader, ErrorKind, Read, Seek, SeekFrom, Write},
    path::Path,
};
use zip::{CompressionMethod, ZipArchive};

const GIB: u64 = 1 << 30;
pub(crate) const MAX_ARCHIVE: u64 = 4 * GIB - 1;
pub(crate) const MAX_EXPANDED: u64 = 8 * GIB;
pub(crate) const MAX_ENTRIES: usize = 50_000;
const MAX_DIRECTORY: u64 = 32 * 1024 * 1024;
const CHUNK: usize = 128 * 1024;

/// A file in an archive. Its number is its place in the list.
pub(crate) struct Member {
    pub key: String,
    pub path: String,
    pub bytes: u64,
}

pub(crate) fn hex(hash: impl Digest) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(64);
    for b in hash.finalize() {
        write!(&mut s, "{b:02x}").unwrap();
    }
    s
}

pub(crate) fn damaged() -> Failure {
    Failure::new("BAD_ZIP", "The archive is damaged or unsupported. Download it again. A ZIP has to be unencrypted, with Store or Deflate compression.")
}
fn unsafe_file(name: &str) -> Failure {
    // Escaped and cut short, since such a name can hold anything.
    let name: String = name.chars().take(200).collect();
    Failure::new("UNSAFE_ENTRY", "The archive has a link, unsafe path, special file or conflicting name here. Nothing was installed.").about(format_args!("{name:?}"))
}
pub(crate) fn limit() -> Failure {
    Failure::new(
        "ZIP_LIMIT",
        "This archive exceeds the file count, size or expansion limits. Nothing was installed.",
    )
}

/// The extension that belongs to the contents, whatever the file is called.
fn kind(start: &[u8]) -> Result<&'static str> {
    if start.starts_with(seven::SIGNATURE) {
        Ok("7z")
    } else if start.starts_with(b"PK") {
        Ok("zip")
    } else if start.starts_with(b"Rar!\x1A\x07") {
        Ok("rar")
    } else {
        Err(Failure::new(
            "NOT_ZIP",
            "This is not a ZIP, 7z or RAR archive, or it is damaged. Choose another file or download it again.",
        ))
    }
}

pub(crate) type Report<'a> = dyn FnMut(Progress) -> bool + 'a;
pub(crate) fn report(f: &mut Report<'_>, stage: &'static str, done: u64, total: u64) -> Result<()> {
    let progress = Progress {
        stage,
        done,
        total,
        cancellable: true,
    };
    if f(progress) {
        Ok(())
    } else {
        Err(Failure::new("CANCELLED", "Cancelled. Nothing was changed."))
    }
}
/// For a part that has to finish once it has begun.
pub(crate) fn announce(f: &mut Report<'_>, stage: &'static str, done: u64, total: u64) {
    f(Progress {
        stage,
        done,
        total,
        cancellable: false,
    });
}

#[derive(Clone)]
pub(crate) struct Copied {
    pub digest: String,
    pub bytes: u64,
    pub extension: &'static str,
}

/// Reads an archive once, into `dest` if there is one.
pub(crate) fn copy_archive(
    source: &Path,
    dest: Option<&Path>,
    f: &mut Report<'_>,
) -> Result<Copied> {
    let info = source.symlink_metadata().map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            Failure::new(
                "MISSING_ZIP",
                "This archive was moved or deleted. Choose it again.",
            )
        } else {
            error.into()
        }
    })?;
    if !info.is_file() {
        return Err(Failure::new(
            "NOT_ZIP",
            "Choose a ZIP, 7z or RAR archive on this computer. Folders and links are unsupported.",
        ));
    }
    let size = info.len();
    if size > MAX_ARCHIVE {
        return Err(limit());
    }
    if size < 22 {
        return Err(damaged());
    }
    let stage = match dest {
        Some(_) => "Copying archive",
        None => "Checking archive",
    };
    let mut reader = File::open(source)?;
    let mut extension = "";
    let mut out = dest.map(File::create_new).transpose()?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; CHUNK];
    let mut done = 0;
    loop {
        report(f, stage, done, size)?;
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if done == 0 {
            extension = kind(&buf[..n])?;
        }
        done += n as u64;
        if done > size {
            return Err(damaged());
        }
        if let Some(out) = &mut out {
            out.write_all(&buf[..n])?;
        }
        hash.update(&buf[..n]);
    }
    if done != size {
        return Err(damaged());
    }
    if let Some(out) = out {
        out.sync_all()?;
    }
    Ok(Copied {
        digest: hex(hash),
        bytes: size,
        extension,
    })
}

/// The MD5 of a file, by which Nexus Mods and Vortex know it. Proves nothing about who made it.
pub(crate) fn md5(path: &Path, f: &mut Report<'_>) -> Result<String> {
    let mut file = File::open(path)?;
    let total = file.metadata()?.len();
    let (mut done, mut stopped) = (0, None);
    let mut input = Watched {
        input: &mut file,
        stage: "Checking archive",
        done: &mut done,
        total,
        report: f,
        stopped: &mut stopped,
    };
    match read_md5(&mut input, &mut vec![0; CHUNK]) {
        Ok((md5, _)) => Ok(md5),
        Err(error) => Err(stopped.unwrap_or_else(|| error.into())),
    }
}
/// Also returns how much there was to read.
fn read_md5(input: &mut dyn Read, buf: &mut [u8]) -> io::Result<(String, u64)> {
    let mut hash = Md5::new();
    let mut done = 0;
    loop {
        match input.read(buf)? {
            0 => return Ok((hex(hash), done)),
            n => {
                hash.update(&buf[..n]);
                done += n as u64;
            }
        }
    }
}

/// Collects the names in an archive and refuses the ones that cannot be told apart or could
/// lead somewhere else.
#[derive(Default)]
struct Names {
    seen: HashSet<String>,
    files: Vec<Member>,
    folders: HashSet<String>,
    total: u64,
}
impl Names {
    fn add(&mut self, names: &[&str], folder: bool, bytes: u64) -> Result<()> {
        let (path, key) = names
            .iter()
            .find_map(|name| check_path(name, folder))
            .ok_or_else(|| unsafe_file(names[0]))?;
        if !self.seen.insert(key.clone()) {
            return Err(unsafe_file(names[0]));
        }
        if !folder {
            self.total = self.total.checked_add(bytes).ok_or_else(limit)?;
            if self.total > MAX_EXPANDED || bytes > MAX_ARCHIVE {
                return Err(limit());
            }
            self.files.push(Member { key, path, bytes });
        } else {
            self.folders.insert(key);
        }
        Ok(())
    }
    /// The files, and the keys of all folders that the archive lists.
    fn finish(self) -> Result<Listed> {
        if self.files.is_empty() {
            return Err(damaged());
        }
        let regular: HashSet<_> = self.files.iter().map(|file| file.key.as_str()).collect();
        for key in &self.seen {
            if key
                .match_indices('/')
                .any(|(i, _)| regular.contains(&key[..i]))
            {
                return Err(unsafe_file(key));
            }
        }
        Ok((self.files, self.folders))
    }
}

/// Whether the packed size of something this large is too small to be true.
fn bomb(bytes: u64, packed: u64) -> bool {
    bytes > 16 * 1024 * 1024 && bytes > packed.saturating_mul(1000)
}

/// An open archive whose list of files is checked.
pub(crate) struct Contents {
    /// The size of each file.
    sizes: Vec<u64>,
    /// The keys of the folders that it lists. Many archives only list the files in them.
    pub folders: HashSet<String>,
    reader: Reader,
}
enum Reader {
    /// Where each file is in the ZIP.
    Zip(Box<ZipArchive<BufReader<File>>>, Vec<usize>),
    Seven(Box<seven::Seven>),
    Rar(rar::Unpacked),
}
/// Gets the number of a file and its data.
type Take<'a> = dyn FnMut(usize, &mut dyn Read) -> Result<()> + 'a;

/// Reports what is read through it, and stops when the user cancels.
struct Watched<'a, 'b> {
    input: &'a mut dyn Read,
    stage: &'static str,
    done: &'a mut u64,
    total: u64,
    report: &'a mut Report<'b>,
    stopped: &'a mut Option<Failure>,
}
impl Read for Watched<'_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Err(failure) = report(self.report, self.stage, *self.done, self.total) {
            *self.stopped = Some(failure);
            return Err(ErrorKind::Other.into());
        }
        let n = self.input.read(buf)?;
        *self.done += n as u64;
        Ok(n)
    }
}

/// Checks an archive and lists its files. Nothing is unpacked yet.
pub(crate) fn open(path: &Path, f: &mut Report<'_>) -> Result<(Vec<Member>, Contents)> {
    let mut file = File::open(path)?;
    let mut start = Vec::new();
    (&mut file).take(8).read_to_end(&mut start)?;
    let ((files, folders), reader) = match kind(&start)? {
        "7z" => {
            let (listed, seven) = seven::open(file, f)?;
            (listed, Reader::Seven(Box::new(seven)))
        }
        "rar" => {
            let (listed, unpacked) = rar::open(path, f)?;
            (listed, Reader::Rar(unpacked))
        }
        _ => {
            let (listed, zip, places) = open_zip(BufReader::new(file), f)?;
            (listed, Reader::Zip(Box::new(zip), places))
        }
    };
    let contents = Contents {
        sizes: files.iter().map(|file| file.bytes).collect(),
        folders,
        reader,
    };
    Ok((files, contents))
}

impl Contents {
    /// Reads the wanted files, in the order that is quickest.
    fn read(
        &mut self,
        wanted: &BTreeSet<usize>,
        stage: &'static str,
        take: &mut Take<'_>,
        f: &mut Report<'_>,
    ) -> Result<()> {
        if let Reader::Seven(seven) = &mut self.reader {
            return seven.read(wanted, stage, take, f);
        }
        let total = wanted.iter().map(|&i| self.sizes[i]).sum();
        let mut done = 0;
        let mut stopped = None;
        for &i in wanted {
            let mut input: Box<dyn Read> = match &mut self.reader {
                Reader::Zip(zip, places) => {
                    Box::new(zip.by_index(places[i]).map_err(|_| damaged())?)
                }
                Reader::Rar(unpacked) => Box::new(unpacked.open(i)?),
                Reader::Seven(_) => unreachable!("read above"),
            };
            let mut input = Watched {
                input: &mut input,
                stage,
                done: &mut done,
                total,
                report: &mut *f,
                stopped: &mut stopped,
            };
            let result = take(i, &mut input);
            result.map_err(|failure| stopped.take().unwrap_or(failure))?;
        }
        report(f, stage, done, total)
    }

    /// Unpacks the wanted files into `dir`, each under its digest. Returns the digests.
    pub fn extract(
        &mut self,
        wanted: &BTreeSet<usize>,
        dir: &Path,
        f: &mut Report<'_>,
    ) -> Result<HashMap<usize, String>> {
        let sizes = self.sizes.clone();
        let mut digests = HashMap::with_capacity(wanted.len());
        let mut buf = vec![0; CHUNK];
        let mut take = |i: usize, input: &mut dyn Read| {
            digests.insert(i, unpack(input, sizes[i], dir, &mut buf)?);
            Ok(())
        };
        self.read(wanted, "Extracting files", &mut take, f)?;
        Ok(digests)
    }

    /// The number of a file with each MD5 that occurs in the archive.
    pub fn by_md5(&mut self, f: &mut Report<'_>) -> Result<HashMap<String, usize>> {
        let sizes = self.sizes.clone();
        let mut found = HashMap::with_capacity(sizes.len());
        let mut buf = vec![0; CHUNK];
        let mut take = |i: usize, input: &mut dyn Read| {
            let mut input = input.take(sizes[i] + 1);
            let (md5, bytes) = read_md5(&mut input, &mut buf).map_err(|_| damaged())?;
            if bytes != sizes[i] {
                return Err(damaged());
            }
            found.insert(md5, i);
            Ok(())
        };
        let all = (0..sizes.len()).collect();
        self.read(&all, "Checking files", &mut take, f)?;
        Ok(found)
    }

    /// What `look` finds at the start of each of these files. Leaves out all of them if it takes
    /// long to get there, since a 7z archive has to be unpacked up to them.
    pub fn starts<T>(
        &mut self,
        wanted: &BTreeSet<usize>,
        mut look: impl FnMut(&mut dyn Read) -> T,
        f: &mut Report<'_>,
    ) -> Result<HashMap<usize, T>> {
        const MOST: u64 = 256 << 20;
        let mut found = HashMap::new();
        if let Reader::Seven(seven) = &mut self.reader {
            if seven.work(wanted) > MOST {
                return Ok(found);
            }
        }
        let mut take = |i: usize, input: &mut dyn Read| {
            found.insert(i, look(input));
            Ok(())
        };
        self.read(wanted, "Reading installer", &mut take, f)?;
        Ok(found)
    }

    /// Loads small files. The caller checks how large they are.
    pub fn load(
        &mut self,
        wanted: &BTreeSet<usize>,
        f: &mut Report<'_>,
    ) -> Result<HashMap<usize, Vec<u8>>> {
        let sizes = self.sizes.clone();
        let mut loaded = HashMap::new();
        let mut take = |i: usize, input: &mut dyn Read| {
            let mut bytes = Vec::new();
            let mut input = input.take(sizes[i] + 1);
            input.read_to_end(&mut bytes).map_err(|_| damaged())?;
            if bytes.len() as u64 != sizes[i] {
                return Err(damaged());
            }
            loaded.insert(i, bytes);
            Ok(())
        };
        self.read(wanted, "Reading installer", &mut take, f)?;
        Ok(loaded)
    }
}

/// Writes one file under its digest, unless there is one with the same contents.
pub(crate) fn unpack(
    input: &mut dyn Read,
    bytes: u64,
    dir: &Path,
    buf: &mut [u8],
) -> Result<String> {
    let mut hash = Sha256::new();
    let tmp = dir.join("member.tmp");
    let mut out = File::create_new(&tmp)?;
    let mut written = 0;
    loop {
        let n = input.read(buf).map_err(|_| damaged())?;
        if n == 0 {
            break;
        }
        written += n as u64;
        if written > bytes {
            return Err(damaged());
        }
        hash.update(&buf[..n]);
        out.write_all(&buf[..n])?;
    }
    if written != bytes {
        return Err(damaged());
    }
    hand_over(&out)?;
    drop(out);
    let digest = hex(hash);
    let dest = dir.join(&digest);
    let known = dest.try_exists()?;
    retry(|| {
        if known {
            fs::remove_file(&tmp)
        } else {
            fs::rename(&tmp, &dest)
        }
    })?;
    Ok(digest)
}

// Check the standard end record before allowing the decoder to allocate the
// directory. zip 4 stores entries by name, so compare its count with the
// original count to catch duplicate names that would otherwise disappear.
fn directory(input: &mut BufReader<File>) -> Result<(usize, u64)> {
    let len = input.seek(SeekFrom::End(0))?;
    let start = len.saturating_sub(22 + 65535);
    input.seek(SeekFrom::Start(start))?;
    let mut tail = vec![0; (len - start) as usize];
    input.read_exact(&mut tail)?;
    let pos = tail
        .windows(4)
        .rposition(|w| w == b"PK\x05\x06")
        .ok_or_else(damaged)?;
    let e = &tail[pos..];
    if e.len() < 22 {
        return Err(damaged());
    }
    let short = |i: usize| u16::from_le_bytes([e[i], e[i + 1]]) as usize;
    let long = |i: usize| u32::from_le_bytes([e[i], e[i + 1], e[i + 2], e[i + 3]]) as u64;
    let count = short(10);
    let offset = long(16);
    let span = long(12);
    if count > MAX_ENTRIES || span > MAX_DIRECTORY {
        return Err(limit());
    }
    if count == 0
        || short(4) != 0
        || short(6) != 0
        || short(8) != count
        || e.len() != 22 + short(20)
        || offset + span != start + pos as u64
        || span < 46 * count as u64
    {
        return Err(damaged());
    }
    // A ZIP64 locator can override the checked entry count.
    let end = start + pos as u64;
    if end >= 20 {
        input.seek(SeekFrom::Start(end - 20))?;
        let mut mark = [0; 4];
        input.read_exact(&mut mark)?;
        if mark == *b"PK\x06\x07" {
            return Err(damaged());
        }
    }
    input.rewind()?;
    Ok((count, offset))
}

type Listed = (Vec<Member>, HashSet<String>);
type Zip = ZipArchive<BufReader<File>>;
fn open_zip(mut reader: BufReader<File>, f: &mut Report<'_>) -> Result<(Listed, Zip, Vec<usize>)> {
    let (count, offset) = directory(&mut reader)?;
    let mut zip = ZipArchive::new(reader).map_err(|_| damaged())?;
    if zip.len() != count || zip.central_directory_start() != offset || zip.offset() != 0 {
        return Err(damaged());
    }
    let mut names = Names::default();
    let mut ranges = Vec::new();
    let mut places = Vec::new();
    for i in 0..count {
        if i % 64 == 0 {
            report(f, "Checking files", i as u64, count as u64)?
        }
        let file = zip.by_index_raw(i).map_err(|_| damaged())?;
        if file.encrypted()
            || !matches!(
                file.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            )
        {
            return Err(damaged());
        }
        // Finder writes UTF-8 without saying so, which would garble every accent.
        let name = std::str::from_utf8(file.name_raw()).unwrap_or(file.name());
        let folder = file.is_dir();
        let mode = file.unix_mode().unwrap_or(0) & 0o170000;
        if file.is_symlink()
            || (mode != 0 && mode != if folder { 0o040000 } else { 0o100000 })
            || (folder && file.size() != 0)
        {
            return Err(unsafe_file(name));
        }
        let end = file
            .data_start()
            .checked_add(file.compressed_size())
            .ok_or_else(damaged)?;
        if end > offset || file.header_start() >= file.data_start() {
            return Err(damaged());
        }
        ranges.push((file.header_start(), end));
        if bomb(file.size(), file.compressed_size()) {
            return Err(limit());
        }
        // Earlier versions garbled such names, and their ZIPs still have to repair the library.
        names.add(&[name, file.name()], folder, file.size())?;
        if !folder {
            places.push(i);
        }
    }
    ranges.sort_unstable();
    if ranges.windows(2).any(|r| r[0].1 > r[1].0) {
        return Err(damaged());
    }
    Ok((names.finish()?, zip, places))
}
