//! RAR archives, unpacked by 7-Zip if it is installed, or else by the `tar` that comes with
//! Windows and macOS, which reads them too. ZIP and 7z archives with a compression that Atrium
//! cannot read itself go the same way.
//!
//! That `tar` says nothing when an archive is cut short or a file does not fit its checksum. So
//! what came out is compared with the sizes and checksums in the archive.
use super::{
    bomb, damaged, limit, pool::POOL, report, threads::Shared, unsafe_file, Listed, Names, Report,
    Room, LINK, MAX_ENTRIES,
};
use crate::{journal::is_link, logs, Failure, Result};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, BufReader, ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};
use tempfile::TempDir;

const NEEDS_SEVEN: Failure = Failure::new(
    "RAR",
    "Windows cannot open this archive. Install 7-Zip and try again, or extract it with another program and pack the files as a ZIP.",
);
const FAILED: Failure = Failure::new(
    "RAR",
    "Neither 7-Zip nor Windows can open this archive. Download it again, or extract it with another program and pack the files as a ZIP.",
);
/// How much of what a program says goes into the log.
const SAID: u64 = 1000;

const PARTS: Failure = Failure::new(
    "RAR",
    "This RAR archive needs a password or has several parts. Extract it with 7-Zip or WinRAR and pack the files as a ZIP.",
);

/// An unpacked archive. The folder goes away with it.
pub(super) struct Unpacked {
    dir: TempDir,
    files: Vec<PathBuf>,
}
impl Unpacked {
    pub fn open(&self, at: usize) -> Result<File> {
        Ok(File::open(self.dir.path().join(&self.files[at]))?)
    }
}

/// The programs to try, each ready to unpack into its current folder.
fn programs(archive: &Path) -> Vec<Command> {
    let mut all = Vec::new();
    #[cfg(windows)]
    {
        use crate::launcher::registered;
        use windows_sys::{w, Win32::System::Registry::HKEY_LOCAL_MACHINE};
        let find = |name| registered(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\7-Zip"), name);
        if let Some(folder) = find(w!("Path64")).or_else(|| find(w!("Path"))) {
            let mut seven = Command::new(folder.join("7z.exe"));
            // It would ask for a password otherwise.
            seven.args(["x", "-y", "-bd", "-pnone", "--"]).arg(archive);
            seven.stdin(Stdio::null());
            all.push(seven);
        }
    }
    all.extend(File::open(archive).map(tar));
    all
}
/// It does not understand every character in the path of an archive, so it gets an open file.
fn tar(archive: File) -> Command {
    let mut tar = Command::new(match std::env::var_os("SystemRoot") {
        Some(root) if cfg!(windows) => PathBuf::from(root).join("System32\\tar.exe"),
        _ => PathBuf::from("/usr/bin/bsdtar"),
    });
    tar.args(["-x", "-f", "-"]).stdin(archive);
    tar
}

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Lists what is in the folder now, and refuses more than `most` bytes.
fn list(root: &Path, most: u64) -> Result<(Vec<(PathBuf, u64)>, Vec<PathBuf>)> {
    let (mut files, mut folders) = (Vec::new(), vec![PathBuf::new()]);
    let (mut at, mut total) = (0, 0u64);
    while let Some(folder) = folders.get(at).cloned() {
        at += 1;
        for entry in fs::read_dir(root.join(&folder))? {
            let entry = entry?;
            let path = folder.join(entry.file_name());
            let meta = entry.path().symlink_metadata()?;
            if meta.is_dir() && !is_link(&meta) {
                folders.push(path);
            } else if meta.is_file() && !is_link(&meta) {
                total += meta.len();
                files.push((path, meta.len()));
            } else {
                return Err(unsafe_file(&path.to_string_lossy(), LINK));
            }
            if total > most || files.len() + folders.len() > MAX_ENTRIES {
                return Err(limit());
            }
        }
    }
    Ok((files, folders))
}

/// Stops the program if it writes more than `most` bytes. The inner error is what went wrong with
/// it, for the log.
fn run(
    mut program: Command,
    dir: &Path,
    (bytes, most): (u64, u64),
    f: &mut Report<'_>,
) -> Result<std::result::Result<(), String>> {
    // A pipe could fill up while nobody reads it.
    let mut said = tempfile::tempfile()?;
    program
        .current_dir(dir)
        .stdout(Stdio::null())
        .stderr(said.try_clone()?);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut program, CREATE_NO_WINDOW);
    }
    // Most archives have a dictionary of 32 MB or less, and the program takes one thread.
    let _share = POOL.share(64 << 20, Shared::default().turn, || {
        report(f, "Unpacking archive", 0, bytes)
    })?;
    let name = program.get_program().to_string_lossy().into_owned();
    let mut child = match program.spawn() {
        Ok(child) => Running(child),
        Err(error) => return Ok(Err(format!("{name}: {error}"))),
    };
    let mut tick = 0u32;
    loop {
        if let Some(status) = child.0.try_wait()? {
            if status.success() {
                return Ok(Ok(()));
            }
            let mut text = Vec::new();
            said.seek(SeekFrom::Start(0))?;
            said.take(SAID).read_to_end(&mut text)?;
            let text = String::from_utf8_lossy(&text);
            let words: Vec<_> = text.split_whitespace().collect();
            return Ok(Err(format!("{name}: {status}: {}", words.join(" "))));
        }
        report(f, "Unpacking archive", 0, bytes)?;
        // A small archive can claim to hold more than any drive has.
        tick = tick.wrapping_add(1);
        if tick % 20 == 0 {
            match list(dir, most) {
                // Files come and go while they are written.
                Err(failure) if failure.code != "IO" => return Err(failure),
                _ => (),
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A number with seven bits in each byte.
fn vint(from: &mut impl Read) -> Result<u64> {
    let mut number = 0;
    for shift in (0..63).step_by(7) {
        let [byte] = bytes(from)?;
        number |= u64::from(byte & 0x7F) << shift;
        if byte < 0x80 {
            return Ok(number);
        }
    }
    Err(damaged())
}
fn bytes<const N: usize>(from: &mut impl Read) -> Result<[u8; N]> {
    let mut found = [0; N];
    from.read_exact(&mut found).map_err(|_| damaged())?;
    Ok(found)
}

/// An entry whose name has more than ASCII.
#[derive(Debug, PartialEq)]
struct Foreign {
    name: String,
    /// Where its block and its name are, both as the first byte and the one after the last.
    block: (u64, u64),
    place: (u64, u64),
}
/// The old format has such a name twice: with other characters in place of the unusual ones, and
/// then the real one in as few bytes as possible. Newer programs only write it once, as UTF-8.
fn old_name(raw: &[u8]) -> Option<String> {
    let Some(end) = raw.iter().position(|&byte| byte == 0) else {
        return String::from_utf8(raw.to_vec()).ok();
    };
    let (plain, mut rest) = (&raw[..end], raw[end + 1..].iter().copied());
    let high = u16::from(rest.next()?) << 8;
    let mut name = Vec::new();
    // Two bits for each step, the first one in the highest bits.
    'all: while let Some(steps) = rest.next() {
        for shift in [6, 4, 2, 0] {
            let Some(next) = rest.next() else { break 'all };
            let low = u16::from(next);
            match steps >> shift & 3 {
                0 => name.push(low),
                1 => name.push(low | high),
                2 => name.push(low | u16::from(rest.next()?) << 8),
                _ => {
                    let shifted = low & 0x80 != 0;
                    let by = if shifted { rest.next()? } else { 0 };
                    for _ in 0..(low & 0x7F) + 2 {
                        let same = u16::from(plain.get(name.len())?.wrapping_add(by));
                        name.push(if shifted { same | high } else { same });
                    }
                }
            }
        }
    }
    String::from_utf16(&name).ok()
}
/// A copy whose foreign names are plain numbers, as long as the names were, so that everything stays
/// in its place. Also returns which name each number stands for.
fn numbered(archive: &Path, foreign: &[Foreign]) -> Result<(File, HashMap<PathBuf, String>)> {
    let mut copy = tempfile::tempfile()?;
    io::copy(&mut File::open(archive)?, &mut copy)?;
    copy.rewind()?;
    let new = bytes::<7>(&mut copy)?[6] == 1;
    let mut names = HashMap::new();
    for (i, Foreign { name, block, place }) in foreign.iter().enumerate() {
        // No part of a path may be longer than 255 characters.
        let mut number = format!("{i:03x}").into_bytes();
        let length = place.1 - place.0;
        if number.len() as u64 > length {
            return Err(NEEDS_SEVEN);
        }
        for at in number.len() as u64..length {
            let ends = at % 100 == 99 && at + 1 < length;
            number.push(if ends { b'/' } else { b'0' });
        }
        copy.seek(SeekFrom::Start(place.0))?;
        copy.write_all(&number)?;
        // The checksum at the start of the block is for everything after it.
        let sum = if new { 4 } else { 2 };
        copy.seek(SeekFrom::Start(block.0 + sum))?;
        let mut rest = Vec::new();
        let block_left = block.1 - block.0 - sum;
        (&mut copy).take(block_left).read_to_end(&mut rest)?;
        copy.seek(SeekFrom::Start(block.0))?;
        copy.write_all(&crc32fast::hash(&rest).to_le_bytes()[..sum as usize])?;
        let number = String::from_utf8(number).unwrap();
        names.insert(number.split('/').collect(), name.clone());
    }
    copy.rewind()?;
    Ok((copy, names))
}

/// The size of each file that the archive says it has, with its CRC-32 if there is one.
type Promised = Vec<(u64, Option<u32>)>;
fn promised(archive: &Path) -> Result<(Promised, Vec<Foreign>)> {
    let end = archive.metadata()?.len();
    let mut from = BufReader::new(File::open(archive)?);
    let (mut files, mut foreign) = (Vec::new(), Vec::new());
    // Reads the name that comes next, and remembers it if it is not plain.
    let mut look = |from: &mut BufReader<File>, bytes, block: (u64, u64), new| -> Result<()> {
        let (mut raw, at) = (Vec::new(), from.stream_position()?);
        if at.saturating_add(bytes) > block.1 {
            return Err(damaged());
        }
        from.take(bytes).read_to_end(&mut raw)?;
        let name = match new {
            _ if raw.is_ascii() => None,
            true => String::from_utf8(raw).ok(),
            false => old_name(&raw).map(|name| name.replace('\\', "/")),
        };
        let place = (at, at + bytes);
        foreign.extend(name.filter(|name| !name.is_ascii()).map(|name| Foreign {
            name,
            block,
            place,
        }));
        Ok(())
    };
    let new = bytes::<7>(&mut from)?[6] == 1;
    if new {
        bytes::<1>(&mut from)?;
    }
    loop {
        if files.len() > MAX_ENTRIES {
            return Err(limit());
        }
        // Where the next block starts, and what follows the header of this one.
        let start = from.stream_position()?;
        let (kind, data) = if new {
            bytes::<4>(&mut from)?;
            let size = vint(&mut from)?;
            // The most that the format allows. Some of it goes into memory.
            if size > 2 << 20 {
                return Err(damaged());
            }
            let next = from.stream_position()? + size;
            let (kind, flags) = (vint(&mut from)?, vint(&mut from)?);
            if flags & 1 != 0 {
                vint(&mut from)?;
            }
            let data = if flags & 2 != 0 { vint(&mut from)? } else { 0 };
            if kind == 4 || flags & 0x18 != 0 {
                return Err(PARTS);
            }
            if kind == 2 {
                let (flags, size, _) = (vint(&mut from)?, vint(&mut from)?, vint(&mut from)?);
                if flags & 2 != 0 {
                    bytes::<4>(&mut from)?;
                }
                let crc = match flags & 4 {
                    0 => None,
                    _ => Some(u32::from_le_bytes(bytes(&mut from)?)),
                };
                if flags & 1 == 0 {
                    files.push((size, crc));
                }
                // How it is packed, and the system that did it.
                let (_, _, name) = (vint(&mut from)?, vint(&mut from)?, vint(&mut from)?);
                look(&mut from, name, (start, next), true)?;
            }
            (kind, next.checked_add(data))
        } else {
            let head: [u8; 7] = bytes(&mut from)?;
            let short = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
            let (kind, flags, size) = (head[2], short(3), short(5));
            let next = start + u64::from(size);
            // Files and what belongs to them.
            let is_file = matches!(kind, 0x74 | 0x7A);
            let mut data = 0;
            if is_file {
                let rest: [u8; 25] = bytes(&mut from)?;
                let long = |at: usize| u32::from_le_bytes(rest[at..at + 4].try_into().unwrap());
                let mut high = [0; 8];
                if flags & 0x100 != 0 {
                    high = bytes(&mut from)?;
                }
                let high = u64::from_le_bytes(high);
                data = u64::from(long(0)) | high << 32;
                let size = u64::from(long(4)) | high >> 32 << 32;
                if kind == 0x74 && flags & 7 != 0 {
                    return Err(PARTS);
                }
                if kind == 0x74 && flags & 0xE0 != 0xE0 {
                    files.push((size, Some(long(9))));
                }
                if kind == 0x74 {
                    let name = u16::from_le_bytes([rest[19], rest[20]]);
                    look(&mut from, name.into(), (start, next), false)?;
                }
            } else if flags & 0x8000 != 0 {
                data = u32::from_le_bytes(bytes(&mut from)?).into();
            }
            if kind == 0x73 && flags & 0x81 != 0 {
                return Err(PARTS);
            }
            let kind = if kind == 0x7B { 5 } else { 0 };
            (kind, next.checked_add(data))
        };
        if kind == 5 {
            return Ok((files, foreign));
        }
        let next = data.filter(|next| (start + 1..=end).contains(next));
        from.seek(SeekFrom::Start(next.ok_or_else(damaged)?))?;
    }
}
fn crc(path: &Path) -> Result<u32> {
    let (mut file, mut buffer) = (File::open(path)?, vec![0; 1 << 17]);
    let mut hash = crc32fast::Hasher::new();
    loop {
        match file.read(&mut buffer) {
            Ok(0) => return Ok(hash.finalize()),
            Ok(n) => hash.update(&buffer[..n]),
            Err(error) if error.kind() == ErrorKind::Interrupted => (),
            Err(error) => return Err(error.into()),
        }
    }
}

pub(super) fn open(archive: &Path, f: &mut Report<'_>) -> Result<(Listed, Unpacked)> {
    let (promised, foreign) = promised(archive)?;
    unpack_by(programs(archive), archive, promised, &foreign, f)
}

/// Unpacks an archive whose files have to come out with these sizes and checksums.
pub(super) fn unpack(
    archive: &Path,
    promised: Promised,
    f: &mut Report<'_>,
) -> Result<(Listed, Unpacked)> {
    unpack_by(programs(archive), archive, promised, &[], f)
}
fn unpack_by(
    programs: Vec<Command>,
    archive: &Path,
    mut promised: Promised,
    foreign: &[Foreign],
    f: &mut Report<'_>,
) -> Result<(Listed, Unpacked)> {
    let bytes = archive.metadata()?.len();
    let sizes = promised.iter().map(|(size, _)| *size);
    let most = sizes.fold(0, u64::saturating_add);
    if bomb(most, bytes) {
        return Err(limit());
    }
    let _room = Room::new(&std::env::temp_dir(), most)?;
    let failed = match programs.len() {
        0 | 1 => NEEDS_SEVEN,
        _ => FAILED,
    };
    let mut programs = programs.into_iter();
    // `tar` leaves out names that the language of Windows cannot write, and then fails.
    let mut foreign = Some(foreign).filter(|foreign| !foreign.is_empty());
    let (mut real, mut _copied) = (HashMap::new(), None);
    loop {
        let program = match (programs.next(), foreign) {
            (Some(program), _) => program,
            (None, None) => return Err(failed),
            (None, Some(names)) => {
                foreign = None;
                _copied = Some(Room::new(&std::env::temp_dir(), bytes)?);
                let (copy, names) = numbered(archive, names)?;
                real = names;
                tar(copy)
            }
        };
        let dir = tempfile::Builder::new().prefix("atrium-rar-").tempdir()?;
        if let Err(said) = run(program, dir.path(), (bytes, most), f)? {
            logs::error(format!("Unpacking: {said}"));
            continue;
        }
        let (mut found, folders) = list(dir.path(), most)?;
        // Drives list them in any order.
        found.sort_unstable();
        // Names can come out in another encoding, so they are not compared.
        let exact = promised.iter().all(|(_, crc)| crc.is_some());
        let mut came = Vec::new();
        for (path, bytes) in &found {
            let crc = exact.then(|| crc(&dir.path().join(path))).transpose()?;
            came.push((*bytes, crc));
        }
        if !exact {
            promised.iter_mut().for_each(|file| file.1 = None);
        }
        promised.sort_unstable();
        came.sort_unstable();
        if promised != came {
            logs::error("Unpacking: the files do not fit the sizes and checksums in the archive");
            return Err(damaged());
        }
        let mut names = Names::default();
        let slashes = |path: &Path| match real.get(path) {
            Some(name) => name.clone(),
            None => {
                let parts = path.iter().map(|part| part.to_string_lossy());
                parts.collect::<Vec<_>>().join("/")
            }
        };
        // A long number is in folders of its own.
        let made = |folder: &Path| real.keys().any(|at| at != folder && at.starts_with(folder));
        for folder in folders.iter().skip(1).filter(|folder| !made(folder)) {
            names.add(&[&slashes(folder)], true, 0)?;
        }
        for (path, bytes) in &found {
            names.add(&[&slashes(path)], false, *bytes)?;
        }
        let files = found.into_iter().map(|(path, _)| path).collect();
        return Ok((names.finish()?, Unpacked { dir, files }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every number here fits into seven bits.
    fn block(kind: u8, flags: u8, rest: &[u8]) -> Vec<u8> {
        let mut head = vec![2 + rest.len() as u8, kind, flags];
        head.extend(rest);
        let mut all = crc32fast::hash(&head).to_le_bytes().to_vec();
        all.extend(head);
        all
    }
    /// A RAR archive of version 5 that stores its files as they are.
    fn rar(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = b"Rar!\x1A\x07\x01\x00".to_vec();
        out.extend(block(1, 0, &[0]));
        for (name, data) in files {
            let size = data.len() as u8;
            let mut rest = vec![size, 4, size, 0x20];
            rest.extend(crc32fast::hash(data).to_le_bytes());
            rest.extend([0, 0, name.len() as u8]);
            rest.extend(name.as_bytes());
            out.extend(block(2, 2, &rest));
            out.extend(*data);
        }
        out.extend(block(5, 0, &[0]));
        out
    }
    /// The same in the old format, with every name in both ways.
    fn old_rar(files: &[(&str, &[u8])]) -> Vec<u8> {
        let block = |kind: u8, flags: u16, rest: &[u8]| {
            let mut head = vec![kind];
            head.extend(flags.to_le_bytes());
            head.extend((7 + rest.len() as u16).to_le_bytes());
            head.extend(rest);
            let sum = crc32fast::hash(&head).to_le_bytes();
            [&sum[..2], &head].concat()
        };
        let mut out = b"Rar!\x1A\x07\0".to_vec();
        out.extend(block(0x73, 0, &[0; 6]));
        for (name, data) in files {
            let wide: Vec<_> = name.replace('/', "\\").encode_utf16().collect();
            let plain = |&c: &u16| u8::try_from(c).ok().filter(u8::is_ascii).unwrap_or(b'_');
            let mut raw: Vec<_> = wide.iter().map(plain).collect();
            raw.extend([0, 0x7B]);
            // The first two are like the plain name, and the rest are whole.
            let (same, whole) = wide.split_at(2);
            assert!(same.iter().all(|&c| c < 128));
            let mut parts = vec![(3, vec![0])];
            parts.extend(whole.iter().map(|c| match c >> 8 {
                0 => (0, vec![*c as u8]),
                0x7B => (1, vec![*c as u8]),
                _ => (2, c.to_le_bytes().to_vec()),
            }));
            for four in parts.chunks(4) {
                let steps = four.iter().enumerate();
                raw.push(steps.map(|(i, (step, _))| step << (6 - 2 * i)).sum());
                raw.extend(four.iter().flat_map(|(_, bytes)| bytes));
            }
            let size = (data.len() as u32).to_le_bytes();
            let mut rest = [size, size].concat();
            rest.push(2);
            rest.extend(crc32fast::hash(data).to_le_bytes());
            rest.extend([0, 0, 0, 0, 29, 0x30]);
            rest.extend((raw.len() as u16).to_le_bytes());
            rest.extend([0; 4]);
            rest.extend(raw);
            out.extend(block(0x74, 0x8200, &rest));
            out.extend(*data);
        }
        out.extend(block(0x7B, 0x4000, &[]));
        out
    }

    /// Without another way than numbers for them, as on a Windows that speaks another language.
    #[test]
    fn names_in_another_language_do_not_need_another_program() {
        let long = format!(
            "textures/{}/{}.dds",
            "\u{6a39}".repeat(12),
            "\u{7b80}".repeat(10)
        );
        let files: [(&str, &[u8]); 4] = [
            ("Oak.esp", b"plugin"),
            ("lang/\u{7b80}\u{4f53}.txt", b"hello"),
            ("lang/\u{dc}ber \u{7b80}.txt", b"above"),
            (&long, b"wood"),
        ];
        let mut expected = files.map(|(name, data)| (name.to_owned(), data.to_vec()));
        expected.sort();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Oak.rar");
        for bytes in [rar(&files), old_rar(&files)] {
            fs::write(&path, bytes).unwrap();
            let (promised, foreign) = promised(&path).unwrap();
            let names: Vec<_> = foreign.iter().map(|foreign| &*foreign.name).collect();
            assert_eq!(names, [files[1].0, files[2].0, files[3].0]);
            let unpacked = unpack_by(vec![], &path, promised, &foreign, &mut |_| true);
            let ((members, _), unpacked) = unpacked.unwrap();
            let mut came: Vec<_> = (0..members.len())
                .map(|at| {
                    let mut data = Vec::new();
                    unpacked.open(at).unwrap().read_to_end(&mut data).unwrap();
                    (members[at].path.clone(), data)
                })
                .collect();
            came.sort();
            assert_eq!(came, expected);
        }
    }

    #[test]
    fn a_rar_archive_becomes_a_mod() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Oak-1-0.rar");
        let files: [(&str, &[u8]); 2] = [("textures/oak.dds", b"wood"), ("Oak.esp", b"plugin")];
        fs::write(&path, rar(&files)).unwrap();
        let mut store = crate::Store::open(&dir.path().join("local.sqlite3")).unwrap();
        let details = || crate::Metadata {
            name: "Oak".into(),
            version: "1".into(),
            category: "Models".into(),
            author: String::new(),
        };
        let done = store.import_zip(&path, details(), |_| true).unwrap();
        let list = store.list_files(&done.variant_id).unwrap();
        let names: Vec<_> = list.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(names, ["Oak.esp", "textures/oak.dds"]);
        assert_eq!(store.verify(|_| true).unwrap().damaged, []);
        assert!(
            store
                .import_zip(&path, details(), |_| true)
                .unwrap()
                .already_imported
        );

        // Cut anywhere, or with another letter in a file.
        let whole = rar(&files);
        let mut broken: Vec<_> = (22..whole.len())
            .step_by(3)
            .map(|at| whole[..at].to_vec())
            .collect();
        let at = whole.windows(4).position(|part| part == b"wood").unwrap();
        broken.push(whole.clone());
        broken.last_mut().unwrap()[at] = b'f';
        // A header that claims to be larger than any is.
        broken.push(
            [
                b"Rar!\x1A\x07\x01\x00....",
                &[0xFF, 0xFF, 0xFF, 0x7F][..],
                &[0; 99],
            ]
            .concat(),
        );
        for bytes in broken {
            fs::write(&path, bytes).unwrap();
            let failure = store.import_zip(&path, details(), |_| true).unwrap_err();
            assert_eq!(failure.code, "BAD_ZIP");
        }
    }

    #[test]
    fn a_program_that_fails_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let fails = |program: Command| {
            let result = run(program, dir.path(), (1, 1), &mut |_| true);
            result.unwrap().unwrap_err()
        };
        // The tests themselves refuse an option that they do not know.
        let mut program = Command::new(std::env::current_exe().unwrap());
        program.arg("--oak");
        let said = fails(program);
        assert!(said.contains("exit") && said.contains("oak"), "{said}");
        let said = fails(Command::new(dir.path().join("gone.exe")));
        assert!(said.contains("gone.exe"), "{said}");
    }

    #[test]
    fn the_old_format_says_what_is_in_it() {
        let mut old = b"Rar!\x1A\x07\0".to_vec();
        old.extend([0, 0, 0x73, 0, 0, 13, 0, 0, 0, 0, 0, 0, 0]);
        let mut file = vec![0, 0, 0x74, 0, 0x80, 33, 0];
        file.extend(4u32.to_le_bytes());
        file.extend(9u32.to_le_bytes());
        file.push(2);
        file.extend(0xABCDu32.to_le_bytes());
        file.extend([0, 0, 0, 0, 29, 0x33, 1, 0, 0, 0, 0, 0, b'a']);
        old.extend(file);
        old.extend(b"data");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.rar");
        fs::write(&path, &old).unwrap();
        assert_eq!(promised(&path).unwrap_err().code, "BAD_ZIP");
        // A name that does not fit into its block.
        let mut long = old.clone();
        long[20 + 26] = 9;
        fs::write(&path, &long).unwrap();
        assert_eq!(promised(&path).unwrap_err().code, "BAD_ZIP");
        old.extend([0xC4, 0x3D, 0x7B, 0, 0x40, 7, 0]);
        fs::write(&path, &old).unwrap();
        assert_eq!(promised(&path).unwrap(), (vec![(9, Some(0xABCD))], vec![]));
    }
}
