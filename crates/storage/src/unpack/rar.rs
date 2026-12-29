//! RAR archives, unpacked by 7-Zip if it is installed, or else by the `tar` that comes with
//! Windows and macOS, which reads them too. ZIP and 7z archives with a compression that Atrium
//! cannot read itself go the same way.
//!
//! That `tar` says nothing when an archive is cut short or a file does not fit its checksum. So
//! what came out is compared with the sizes and checksums in the archive.
use super::{
    bomb, damaged, limit, pool::POOL, report, threads::Shared, Listed, Names, Report, Room,
    MAX_ENTRIES,
};
use crate::{journal::is_link, logs, Failure, Result};
use std::{
    fs::{self, File},
    io::{BufReader, ErrorKind, Read, Seek, SeekFrom},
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
    let tar = match std::env::var_os("SystemRoot") {
        Some(root) if cfg!(windows) => PathBuf::from(root).join("System32\\tar.exe"),
        _ => PathBuf::from("/usr/bin/bsdtar"),
    };
    // It does not understand every character in the path of an archive.
    if let Ok(input) = File::open(archive) {
        let mut tar = Command::new(tar);
        tar.args(["-x", "-f", "-"]).stdin(input);
        all.push(tar);
    }
    all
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
                return Err(super::unsafe_file(&path.to_string_lossy()));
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

/// The size of each file that the archive says it has, with its CRC-32 if there is one.
fn promised(archive: &Path) -> Result<Vec<(u64, Option<u32>)>> {
    let end = archive.metadata()?.len();
    let mut from = BufReader::new(File::open(archive)?);
    let mut files = Vec::new();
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
            }
            (kind, next.checked_add(data))
        } else {
            let head: [u8; 7] = bytes(&mut from)?;
            let short = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
            let (kind, flags, size) = (head[2], short(3), short(5));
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
            } else if flags & 0x8000 != 0 {
                data = u32::from_le_bytes(bytes(&mut from)?).into();
            }
            if kind == 0x73 && flags & 0x81 != 0 {
                return Err(PARTS);
            }
            let kind = if kind == 0x7B { 5 } else { 0 };
            (kind, (start + u64::from(size)).checked_add(data))
        };
        if kind == 5 {
            return Ok(files);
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
    unpack(archive, promised(archive)?, f)
}

/// Unpacks an archive whose files have to come out with these sizes and checksums.
pub(super) fn unpack(
    archive: &Path,
    mut promised: Vec<(u64, Option<u32>)>,
    f: &mut Report<'_>,
) -> Result<(Listed, Unpacked)> {
    let bytes = archive.metadata()?.len();
    let sizes = promised.iter().map(|(size, _)| *size);
    let most = sizes.fold(0, u64::saturating_add);
    if bomb(most, bytes) {
        return Err(limit());
    }
    let _room = Room::new(&std::env::temp_dir(), most)?;
    let programs = programs(archive);
    let failed = match programs.len() {
        0 | 1 => NEEDS_SEVEN,
        _ => FAILED,
    };
    for program in programs {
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
        let slashes = |path: &Path| {
            let parts = path.iter().map(|part| part.to_string_lossy());
            parts.collect::<Vec<_>>().join("/")
        };
        for folder in folders.iter().skip(1) {
            names.add(&[&slashes(folder)], true, 0)?;
        }
        for (path, bytes) in &found {
            names.add(&[&slashes(path)], false, *bytes)?;
        }
        let files = found.into_iter().map(|(path, _)| path).collect();
        return Ok((names.finish()?, Unpacked { dir, files }));
    }
    Err(failed)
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
        old.extend([0xC4, 0x3D, 0x7B, 0, 0x40, 7, 0]);
        fs::write(&path, &old).unwrap();
        assert_eq!(promised(&path).unwrap(), [(9, Some(0xABCD))]);
    }
}
