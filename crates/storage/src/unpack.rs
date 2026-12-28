//! ZIPs are always unpacked into a fresh private directory. A member name is
//! catalogue metadata, never a destination passed to the OS.
use crate::{
    journal::{hand_over, retry},
    library::Progress,
    path_key::check_path,
    Failure, Result,
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{BufReader, ErrorKind, Read, Seek, SeekFrom, Write},
    path::Path,
};
use zip::{CompressionMethod, ZipArchive};

const GIB: u64 = 1 << 30;
pub(crate) const MAX_ARCHIVE: u64 = 4 * GIB - 1;
pub(crate) const MAX_EXPANDED: u64 = 8 * GIB;
pub(crate) const MAX_ENTRIES: usize = 50_000;
const MAX_DIRECTORY: u64 = 32 * 1024 * 1024;
const CHUNK: usize = 128 * 1024;

pub(crate) struct Member {
    pub key: String,
    pub path: String,
    pub bytes: u64,
    pub digest: String,
}

/// A file or folder that a ZIP lists. It can also have files in folders that it does not list.
#[derive(Debug, PartialEq)]
pub(crate) struct Entry {
    pub key: String,
    pub path: String,
    pub bytes: u64,
    pub folder: bool,
    /// Its place in the ZIP.
    at: usize,
}

pub(crate) fn hex(hash: Sha256) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(64);
    for b in hash.finalize() {
        write!(&mut s, "{b:02x}").unwrap();
    }
    s
}

pub(crate) fn damaged() -> Failure {
    Failure::new("BAD_ZIP","The ZIP is damaged or unsupported. Use a standard, unencrypted ZIP with Store or Deflate compression.")
}
pub(crate) fn unsafe_file(name: &str) -> Failure {
    // Escaped and cut short, since such a name can hold anything.
    let name: String = name.chars().take(200).collect();
    Failure::new("UNSAFE_ENTRY","The ZIP has a link, unsafe path, special file or conflicting name here. Nothing was installed.").about(format_args!("{name:?}"))
}
pub(crate) fn limit() -> Failure {
    Failure::new(
        "ZIP_LIMIT",
        "This ZIP exceeds the file count, size or expansion limits. Nothing was installed.",
    )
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

/// Checks a file that the user chose and returns its size.
fn chosen(source: &Path) -> Result<u64> {
    let info = source.symlink_metadata().map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            Failure::new(
                "MISSING_ZIP",
                "This ZIP was moved or deleted. Choose it again.",
            )
        } else {
            error.into()
        }
    })?;
    if !info.is_file()
        || !source
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        return Err(Failure::new(
            "NOT_ZIP",
            "Choose a local .zip file. Folders and links are unsupported.",
        ));
    }
    let size = info.len();
    if size > MAX_ARCHIVE {
        return Err(limit());
    }
    if size < 22 {
        return Err(damaged());
    }
    Ok(size)
}

pub(crate) fn copy_archive(
    source: &Path,
    dest: &Path,
    f: &mut Report<'_>,
) -> Result<(String, u64)> {
    let size = chosen(source)?;
    let mut reader = File::open(source)?;
    let mut out = File::create_new(dest)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; CHUNK];
    let mut done = 0;
    loop {
        report(f, "Copying archive", done, size)?;
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > size {
            return Err(damaged());
        }
        out.write_all(&buf[..n])?;
        hash.update(&buf[..n]);
    }
    if done != size {
        return Err(damaged());
    }
    out.sync_all()?;
    Ok((hex(hash), size))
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

pub(crate) struct Zip {
    archive: ZipArchive<BufReader<File>>,
    pub entries: Vec<Entry>,
}

/// Opens a ZIP and checks everything that it lists, before anything in it is used.
pub(crate) fn open(source: &Path, f: &mut Report<'_>) -> Result<Zip> {
    chosen(source)?;
    let mut reader = BufReader::new(File::open(source)?);
    let (count, offset) = directory(&mut reader)?;
    let mut zip = ZipArchive::new(reader).map_err(|_| damaged())?;
    if zip.len() != count || zip.central_directory_start() != offset || zip.offset() != 0 {
        return Err(damaged());
    }
    let mut seen = HashSet::new();
    let mut regular = HashSet::new();
    let mut ranges = Vec::new();
    let mut entries = Vec::with_capacity(count);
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
        // Earlier versions garbled such names, and their ZIPs still have to repair the library.
        let (path, key) = check_path(name, folder)
            .or_else(|| check_path(file.name(), folder))
            .ok_or_else(|| unsafe_file(name))?;
        if !seen.insert(key.clone()) {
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
        let size = file.size();
        if size > MAX_ARCHIVE
            || (size > 16 * 1024 * 1024 && size > file.compressed_size().saturating_mul(1000))
        {
            return Err(limit());
        }
        if !folder {
            regular.insert(key.clone());
        }
        entries.push(Entry {
            key,
            path,
            bytes: size,
            folder,
            at: i,
        });
    }
    ranges.sort_unstable();
    if ranges.windows(2).any(|r| r[0].1 > r[1].0) || regular.is_empty() {
        return Err(damaged());
    }
    for key in &seen {
        if key
            .match_indices('/')
            .any(|(i, _)| regular.contains(&key[..i]))
        {
            return Err(unsafe_file(key));
        }
    }
    Ok(Zip {
        archive: zip,
        entries,
    })
}

impl Zip {
    /// Reads a file that is small enough to keep in memory, by its place in `entries`.
    pub(crate) fn read(&mut self, at: usize) -> Result<Vec<u8>> {
        let entry = &self.entries[at];
        let file = self.archive.by_index(entry.at).map_err(|_| damaged())?;
        let mut content = Vec::new();
        let read = file.take(entry.bytes + 1).read_to_end(&mut content);
        if read.map_err(|_| damaged())? as u64 != entry.bytes {
            return Err(damaged());
        }
        Ok(content)
    }

    /// For a file of any size, of which only the start matters.
    pub(crate) fn start(&mut self, entry: &Entry) -> Result<impl Read + '_> {
        self.archive.by_index(entry.at).map_err(|_| damaged())
    }

    /// Unpacks the wanted files into `dir`. Each gets its digest for a name there.
    pub(crate) fn extract(
        mut self,
        dir: &Path,
        wanted: impl Fn(&str) -> bool,
        f: &mut Report<'_>,
    ) -> Result<Vec<Member>> {
        let mut files = self.entries;
        files.retain(|entry| !entry.folder && wanted(&entry.key));
        let total = files.iter().map(|entry| entry.bytes).sum();
        if total > MAX_EXPANDED {
            return Err(limit());
        }
        let mut members = Vec::with_capacity(files.len());
        let mut buf = vec![0; CHUNK];
        let mut done = 0;
        for entry in files {
            let mut input = self.archive.by_index(entry.at).map_err(|_| damaged())?;
            let mut hash = Sha256::new();
            let tmp = dir.join("member.tmp");
            let mut out = File::create_new(&tmp)?;
            let mut written = 0;
            loop {
                report(f, "Extracting files", done, total)?;
                let n = input.read(&mut buf).map_err(|_| damaged())?;
                if n == 0 {
                    break;
                }
                written += n as u64;
                if written > entry.bytes {
                    return Err(damaged());
                }
                hash.update(&buf[..n]);
                out.write_all(&buf[..n])?;
                done += n as u64;
            }
            if written != entry.bytes {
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
            members.push(Member {
                key: entry.key,
                path: entry.path,
                bytes: entry.bytes,
                digest,
            });
        }
        report(f, "Extracting files", done, total)?;
        Ok(members)
    }
}
