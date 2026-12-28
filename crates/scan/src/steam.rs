//! Steam keeps a list of the files it installed, with size and SHA-1: one manifest for each depot
//! (part of a game). Everything unexpected in there ends in a failure, so that nobody takes a wrong
//! list for changed game files.
use crate::{
    key,
    list::{Entry, Listing},
    Failure, Result,
};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

/// The manifests of Skyrim have a few megabytes.
const MAX_MANIFEST: u64 = 64 * 1024 * 1024;
const MAX_FILES: usize = 1_000_000;
const MAX_DEPOTS: usize = 100;
const MAX_DEPTH: usize = 16;

const UPDATING: Failure = Failure::new(
    "GAME_UPDATING",
    "Steam has not finished installing or updating the game. Let Steam finish, then try again.",
);
const NO_LIST: Failure = Failure::new(
    "NO_ORIGINAL_LIST",
    "Steam's list of the original game files is missing. Verifying the game files in Steam creates it again, but also undoes changes to original files.",
);
const UNKNOWN_LIST: Failure = Failure::new(
    "UNKNOWN_ORIGINAL_LIST",
    "Atrium cannot read Steam's list of the original game files, so it cannot say which of them were changed. Start Steam and try again, or look for a newer Atrium.",
);

/// A file as Steam installed it.
#[derive(Clone, Debug, PartialEq)]
pub struct Original {
    /// Spelled as Steam does, but with `/` between folders.
    pub path: String,
    pub size: u64,
    /// None if the file may differ from the list, such as settings, so it is never compared.
    pub sha1: Option<[u8; 20]>,
}

/// An original file and what is in its place.
#[derive(Debug, PartialEq)]
pub struct Found<'a> {
    pub original: &'a Original,
    /// As spelled on disk.
    pub path: String,
    pub entry: &'a Entry,
}

#[derive(Debug, Default, PartialEq)]
pub struct Compared<'a> {
    pub missing: Vec<&'a Original>,
    /// Changed for certain.
    pub other_size: Vec<Found<'a>>,
    /// Only the SHA-1 of the contents tells whether these are still the original files.
    pub same_size: Vec<Found<'a>>,
    /// Files that may differ, are behind a link or in a folder that could not be read.
    pub unknown: Vec<&'a Original>,
    /// Files that Steam did not put there: mods, tools, and Creation Club content that the game
    /// downloads by itself.
    pub others: Vec<(String, &'a Entry)>,
}

/// Compares a listing of the game folder with what Steam installed there.
pub fn compare<'a>(originals: &'a [Original], listing: &'a Listing) -> Compared<'a> {
    let mut all = Compared::default();
    let mut wanted: HashMap<String, (&Original, bool)> = HashMap::new();
    for original in originals {
        let known = original.sha1.is_some();
        let same = wanted
            .entry(key(&original.path))
            .or_insert((original, known));
        // Several depots can bring the same file. If they disagree, any of them can have won.
        same.1 &= (same.0.size, same.0.sha1) == (original.size, original.sha1);
    }
    for (path, entry) in listing.files() {
        let Some((original, known)) = wanted.remove(&key(&path)) else {
            all.others.push((path, entry));
            continue;
        };
        let found = Found {
            original,
            path,
            entry,
        };
        if !known || entry.link {
            all.unknown.push(original);
        } else if entry.size == original.size {
            all.same_size.push(found);
        } else {
            all.other_size.push(found);
        }
    }
    let unseen = listing.unseen();
    for (original, known) in wanted.into_values() {
        if known && !unseen.covers(&original.path) {
            all.missing.push(original);
        } else {
            all.unknown.push(original);
        }
    }
    all.missing.sort_by(|a, b| a.path.cmp(&b.path));
    all.unknown.sort_by(|a, b| a.path.cmp(&b.path));
    all
}

/// Reads what Steam installed for a game. `acf` is the text of its `appmanifest_<number>.acf`.
/// `caches` are the folders where Steam may keep manifests: `depotcache` in the folder of Steam, in
/// that of the library, and in its `steamapps`.
///
/// The Creation Kit has its own `.acf` and installs into the folder of the game. Its files can
/// simply be added to those of the game.
pub fn originals(acf: &str, caches: &[PathBuf]) -> Result<Vec<Original>> {
    let (state, depots) = installed(acf).ok_or(UNKNOWN_LIST)?;
    if !is_settled(state) {
        return Err(UPDATING);
    }
    let mut files = Vec::new();
    for (depot, manifest) in depots {
        let name = format!("{depot}_{manifest}.manifest");
        let mut failure = NO_LIST;
        let found = caches.iter().find_map(|cache| {
            let bytes = read(&cache.join(&name));
            if !matches!(&bytes, Err(error) if error.kind() == io::ErrorKind::NotFound) {
                failure = UNKNOWN_LIST;
            }
            read_manifest(&bytes.ok()?, depot, manifest)
        });
        files.extend(found.ok_or(failure)?);
        if files.len() > MAX_FILES {
            return Err(UNKNOWN_LIST);
        }
    }
    Ok(files)
}

/// Whether the game is installed completely, and Steam is not working on its files.
fn is_settled(state: u64) -> bool {
    const INSTALLED: u64 = 4;
    /// An update that has not begun, or files that Steam itself found missing or damaged.
    const WAITING: u64 = 2 | 8 | 16 | 32 | 128;
    /// 64 in older versions of Steam.
    const RUNNING: u64 = 64 | 0x2000;
    state & !WAITING & !RUNNING == INSTALLED
}

/// The state of the game and the manifest of each depot. None if the text is not as expected.
fn installed(acf: &str) -> Option<(u64, Vec<(u64, u64)>)> {
    let (mut state, mut depots) = (None, Vec::new());
    let mut place: Vec<&str> = Vec::new();
    let mut name = None;
    let mut rest = acf.trim();
    while let Some(first) = rest.chars().next() {
        let used = match (first, name.take()) {
            ('{', Some(name)) if place.len() < MAX_DEPTH => {
                place.push(name);
                1
            }
            ('}', None) => {
                place.pop()?;
                1
            }
            ('"', before) => {
                let text = quoted(&rest[1..])?;
                if let Some(name) = before {
                    let is = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
                    match place[..] {
                        [app] if is(app, "AppState") && is(name, "StateFlags") => {
                            state = Some(text.parse().ok()?);
                        }
                        [app, list, depot]
                            if is(app, "AppState")
                                && is(list, "InstalledDepots")
                                && is(name, "manifest") =>
                        {
                            depots.push((depot.parse().ok()?, text.parse().ok()?));
                        }
                        _ => {}
                    }
                } else {
                    name = Some(text);
                }
                text.len() + 2
            }
            _ => return None,
        };
        rest = rest[used..].trim_start();
    }
    let whole = place.is_empty() && name.is_none();
    (whole && (1..=MAX_DEPOTS).contains(&depots.len())).then_some((state?, depots))
}

/// The text up to the next quotation mark. A backslash takes away the meaning of what follows.
fn quoted(text: &str) -> Option<&str> {
    let mut bytes = text.bytes().enumerate();
    while let Some((at, byte)) = bytes.next() {
        match byte {
            b'"' => return Some(&text[..at]),
            b'\\' => {
                bytes.next();
            }
            _ => {}
        }
    }
    None
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    let info = path.symlink_metadata()?;
    let mut bytes = Vec::new();
    if info.is_file() {
        File::open(path)?
            .take(MAX_MANIFEST + 1)
            .read_to_end(&mut bytes)?;
    }
    if bytes.is_empty() || bytes.len() as u64 > MAX_MANIFEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

/// The files of one manifest. None if anything about it is not as expected.
///
/// It has sections, each with its kind, length and a protobuf message:
/// <https://github.com/SteamDatabase/Protobufs/blob/master/steam/content_manifest.proto>
fn read_manifest(mut rest: &[u8], depot: u64, manifest: u64) -> Option<Vec<Original>> {
    let (mut files, mut about) = (None, None);
    loop {
        let (kind, after) = rest.split_first_chunk()?;
        if *kind == END {
            break;
        }
        let (length, after) = after.split_first_chunk()?;
        let (body, after) = after.split_at_checked(u32::from_le_bytes(*length) as usize)?;
        let twice = match *kind {
            FILES => files.replace(body),
            ABOUT => about.replace(body),
            SIGNATURE => None,
            _ => return None,
        };
        if twice.is_some() {
            return None;
        }
        rest = after;
    }
    let (files, about) = (files?, about?);
    let (mut id, mut encrypted, mut checksum) = ((0, 0), 0, 0);
    for field in Fields(about) {
        match field? {
            (1, Value::Number(number)) => id.0 = number,
            (2, Value::Number(number)) => id.1 = number,
            (4, Value::Number(number)) => encrypted = number,
            (9, Value::Number(number)) => checksum = number,
            _ => {}
        }
    }
    // Names are encrypted on their way from Steam. The local copy has them in clear.
    if id != (depot, manifest) || encrypted != 0 {
        return None;
    }
    // Some programs that write manifests leave it out.
    if checksum != 0 && checksum != crc32(&[&(files.len() as u32).to_le_bytes(), files]).into() {
        return None;
    }
    let mut originals = Vec::new();
    for field in Fields(files) {
        if let (1, value) = field? {
            let Value::Bytes(file) = value else {
                return None;
            };
            originals.extend(original(file)?);
        }
        if originals.len() > MAX_FILES {
            return None;
        }
    }
    Some(originals)
}

const FILES: [u8; 4] = 0x71F6_17D0u32.to_le_bytes();
const ABOUT: [u8; 4] = 0x1F48_12BEu32.to_le_bytes();
const SIGNATURE: [u8; 4] = 0x1B81_B817u32.to_le_bytes();
const END: [u8; 4] = 0x32C4_15ABu32.to_le_bytes();

/// One file of a manifest. The inner None stands for a folder.
fn original(mapping: &[u8]) -> Option<Option<Original>> {
    const FOLDER: u64 = 64;
    /// Read-only, hidden, executable, install script. Any other mark is for files that can differ,
    /// such as settings.
    const SAME_FOR_ALL: u64 = 8 | 16 | 32 | 256;
    /// Of a file without contents.
    const NOTHING: [u8; 20] = [
        0xda, 0x39, 0xa3, 0xee, 0x5e, 0x6b, 0x4b, 0x0d, 0x32, 0x55, 0xbf, 0xef, 0x95, 0x60, 0x18,
        0x90, 0xaf, 0xd8, 0x07, 0x09,
    ];
    let (mut name, mut size, mut marks, mut digest, mut target) = (&[][..], 0, 0, &[][..], &[][..]);
    for field in Fields(mapping) {
        match field? {
            (1, Value::Bytes(bytes)) => name = bytes,
            (2, Value::Number(number)) => size = number,
            (3, Value::Number(number)) => marks = number,
            (5, Value::Bytes(bytes)) => digest = bytes,
            (7, Value::Bytes(bytes)) => target = bytes,
            (1..=3 | 5 | 7, _) => return None,
            _ => {}
        }
    }
    if marks & FOLDER != 0 {
        return Some(None);
    }
    let sha1 = match <[u8; 20]>::try_from(digest) {
        _ if marks & !SAME_FOR_ALL != 0 || !target.is_empty() => None,
        _ if size == 0 => Some(NOTHING),
        Ok(digest) => Some(digest).filter(|digest| *digest != [0; 20]),
        Err(_) if digest.is_empty() => None,
        Err(_) => return None,
    };
    let path = path(std::str::from_utf8(name).ok()?)?;
    Some(Some(Original { path, size, sha1 }))
}

/// The path with `/` between folders. None if no file on Windows can have it.
fn path(name: &str) -> Option<String> {
    let path = name
        .trim_end_matches(['\0', ' ', '\r', '\n'])
        .replace('\\', "/");
    let is_name = |part: &str| {
        !part.is_empty()
            && !part.ends_with(['.', ' '])
            && !part.contains(['<', '>', ':', '"', '|', '?', '*'])
            && !part.contains(char::is_control)
    };
    path.split('/').all(is_name).then_some(path)
}

/// Goes through the fields of a protobuf message. None stands for one that makes no sense.
struct Fields<'a>(&'a [u8]);
enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    /// Four or eight bytes. Nothing that is needed here has this form.
    Fixed,
}

impl<'a> Iterator for Fields<'a> {
    type Item = Option<(u64, Value<'a>)>;
    fn next(&mut self) -> Option<Self::Item> {
        (!self.0.is_empty()).then(|| self.field())
    }
}
impl<'a> Fields<'a> {
    fn field(&mut self) -> Option<(u64, Value<'a>)> {
        let kind = self.number()?;
        let value = match kind & 7 {
            0 => Value::Number(self.number()?),
            1 => self.take(8).map(|_| Value::Fixed)?,
            2 => {
                let length = self.number()?;
                Value::Bytes(self.take(length)?)
            }
            5 => self.take(4).map(|_| Value::Fixed)?,
            _ => return None,
        };
        Some((kind >> 3, value))
    }

    fn take(&mut self, length: u64) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(length.try_into().ok()?)?;
        self.0 = rest;
        Some(taken)
    }

    /// Seven bits in each byte, beginning with the lowest. The eighth says that more follow.
    fn number(&mut self) -> Option<u64> {
        let mut all = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.take(1)?[0];
            let bits = u64::from(byte & 0x7F);
            if bits << shift >> shift != bits {
                return None;
            }
            all |= bits << shift;
            if byte & 0x80 == 0 {
                return Some(all);
            }
        }
        None
    }
}

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut all = !0;
    for byte in parts.iter().copied().flatten() {
        all ^= u32::from(*byte);
        for _ in 0..8 {
            all = (all >> 1) ^ (0xEDB8_8320 & (all & 1).wrapping_neg());
        }
    }
    !all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Gap;
    use std::fs;

    const DEPOT: u64 = 489833;
    const ID: u64 = 6076914130128153183;

    // Writes manifests as Steam does.
    fn varint(mut value: u64) -> Vec<u8> {
        let mut all = Vec::new();
        while value > 0x7F {
            all.push(value as u8 | 0x80);
            value >>= 7;
        }
        all.push(value as u8);
        all
    }
    fn number(field: u64, value: u64) -> Vec<u8> {
        [varint(field << 3), varint(value)].concat()
    }
    fn bytes(field: u64, value: &[u8]) -> Vec<u8> {
        [
            &varint((field << 3) | 2)[..],
            &varint(value.len() as u64),
            value,
        ]
        .concat()
    }
    fn file(name: &str, size: u64, marks: u64, sha1: &[u8]) -> Vec<u8> {
        let checksum = [&varint((2 << 3) | 5)[..], &[1, 2, 3, 4]].concat();
        let chunk = [bytes(1, &[7; 20]), checksum, number(3, 0), number(4, size)].concat();
        [
            bytes(1, name.as_bytes()),
            number(2, size),
            number(3, marks),
            bytes(4, &[9; 20]),
            bytes(5, sha1),
            bytes(6, &chunk),
        ]
        .concat()
    }
    fn section(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        [&kind, &(body.len() as u32).to_le_bytes(), body].concat()
    }
    fn about(depot: u64, id: u64, encrypted: u64, checksum: u32) -> Vec<u8> {
        [
            number(1, depot),
            number(2, id),
            number(3, 1_700_000_000),
            number(4, encrypted),
            number(9, checksum.into()),
        ]
        .concat()
    }
    fn checksum(files: &[u8]) -> u32 {
        crc32(&[&(files.len() as u32).to_le_bytes(), files])
    }
    fn manifest(depot: u64, id: u64, files: &[Vec<u8>]) -> Vec<u8> {
        let files: Vec<u8> = files.iter().flat_map(|file| bytes(1, file)).collect();
        let about = about(depot, id, 0, checksum(&files));
        [
            section(FILES, &files),
            section(ABOUT, &about),
            section(SIGNATURE, &bytes(1, &[5; 128])),
            END.to_vec(),
        ]
        .concat()
    }
    fn acf(state: u64, depots: &[(u64, u64)]) -> String {
        let depots: String = depots
            .iter()
            .map(|(depot, id)| format!("\t\t\"{depot}\"\n\t\t{{\n\t\t\t\"manifest\"\t\t\"{id}\"\n\t\t\t\"size\"\t\t\"1\"\n\t\t}}\n"))
            .collect();
        format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"489830\"\n\t\"name\"\t\t\"a \\\"b\\\" }}\\\\\"\n\t\"StateFlags\"\t\t\"{state}\"\n\t\"InstalledDepots\"\n\t{{\n{depots}\t}}\n\t\"SharedDepots\"\n\t{{\n\t\t\"228988\"\t\t\"228980\"\n\t}}\n\t\"UserConfig\"\n\t{{\n\t\t\"language\"\t\t\"english\"\n\t}}\n}}\n")
    }
    fn original(path: &str, size: u64, sha1: Option<u8>) -> Original {
        let sha1 = sha1.map(|byte| [byte; 20]);
        Original {
            path: path.into(),
            size,
            sha1,
        }
    }

    #[test]
    fn the_list_of_a_game_is_read() {
        let lab = tempfile::tempdir().unwrap();
        let caches = [
            lab.path().join("none"),
            lab.path().join("damaged"),
            lab.path().join("good"),
        ];
        fs::create_dir(&caches[1]).unwrap();
        fs::create_dir(&caches[2]).unwrap();
        let first = manifest(
            DEPOT,
            ID,
            &[
                file("Data", 0, 64, &[0; 20]),
                file("Data\\Skyrim - Textures0.bsa", 5_000_000_000, 0, &[1; 20]),
                file("Data\\Skyrim.esm\0", 249_753_351, 8, &[2; 20]),
                file("Data/empty.txt", 0, 0, &[0; 20]),
                file("Skyrim\\SkyrimPrefs.ini", 7, 1, &[3; 20]),
                file("no digest", 7, 0, &[]),
                file("no digest either", 7, 0, &[0; 20]),
                [file("a link", 7, 0, &[4; 20]), bytes(7, b"to")].concat(),
            ],
        );
        let second = manifest(
            489831,
            1,
            &[file("SkyrimSE.exe", 36_544_512, 32 | 256, &[6; 20])],
        );
        let name = format!("{DEPOT}_{ID}.manifest");
        fs::write(caches[1].join(&name), &first[1..]).unwrap();
        fs::write(caches[2].join(&name), &first).unwrap();
        fs::write(caches[2].join("489831_1.manifest"), second).unwrap();
        let read = |state, depots: &[_]| originals(&acf(state, depots), &caches);

        let mut expected = vec![
            original("Data/Skyrim - Textures0.bsa", 5_000_000_000, Some(1)),
            original("Data/Skyrim.esm", 249_753_351, Some(2)),
            original("Data/empty.txt", 0, None),
            original("Skyrim/SkyrimPrefs.ini", 7, None),
            original("no digest", 7, None),
            original("no digest either", 7, None),
            original("a link", 7, None),
            original("SkyrimSE.exe", 36_544_512, Some(6)),
        ];
        // The digest of nothing: `printf "" | shasum`
        let nothing = expected[2].sha1.insert([0; 20]);
        let hex = "da39a3ee5e6b4b0d3255bfef95601890afd80709";
        for (at, byte) in nothing.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[2 * at..][..2], 16).unwrap();
        }
        // An update that waits, missing files and the running game are no obstacle.
        for state in [4, 6, 4 | 8 | 16, 4 | 32 | 128, 4 | 64, 4 | 0x2000] {
            assert_eq!(read(state, &[(DEPOT, ID), (489831, 1)]).unwrap(), expected);
        }
        for state in [
            0,
            1,
            2,
            1026,
            1030,
            1542,
            4 | 0x100,
            4 | 0x800,
            4 | 0x100000,
            4 | 1 << 40,
        ] {
            assert_eq!(
                read(state, &[(DEPOT, ID)]).unwrap_err().code,
                "GAME_UPDATING",
                "{state}"
            );
        }
        assert_eq!(
            read(4, &[(DEPOT, ID), (489831, 2)]).unwrap_err().code,
            "NO_ORIGINAL_LIST"
        );
        fs::remove_file(caches[2].join(&name)).unwrap();
        assert_eq!(
            read(4, &[(DEPOT, ID)]).unwrap_err().code,
            "UNKNOWN_ORIGINAL_LIST"
        );
        fs::write(caches[1].join(&name), "").unwrap();
        fs::create_dir(caches[2].join(&name)).unwrap();
        assert_eq!(
            read(4, &[(DEPOT, ID)]).unwrap_err().code,
            "UNKNOWN_ORIGINAL_LIST"
        );
    }

    #[test]
    fn an_unexpected_state_file_is_unknown() {
        let good = acf(4, &[(DEPOT, ID)]);
        assert_eq!(installed(&good), Some((4, vec![(DEPOT, ID)])));
        assert_eq!(installed(&good.to_uppercase()), installed(&good));
        for end in 0..good.trim_end().len() {
            assert_eq!(installed(&good[..end]), None, "{end}");
        }
        let many: Vec<_> = (1..=101).map(|at| (at, at)).collect();
        for bad in [
            acf(4, &[]),
            acf(4, &many),
            good.replace("StateFlags", "State"),
            good.replace("\"4\"", "\"four\""),
            good.replace("489833", "x"),
            good.replace(&ID.to_string(), "99999999999999999999"),
            good.replace("\"manifest\"", "manifest"),
            format!("{good}}}"),
            format!("{good}\"more\""),
            format!("{good}{}", "\"a\"{".repeat(100_000)),
        ] {
            assert_eq!(installed(&bad), None, "{}", &bad[..bad.len().min(2000)]);
        }
    }

    #[test]
    fn an_unexpected_manifest_is_unknown() {
        assert_eq!(crc32(&[b"12345", b"6789"]), 0xCBF4_3926);
        let good = file("SkyrimSE.exe", 7, 0, &[1; 20]);
        let read = |bytes: &[u8]| read_manifest(bytes, DEPOT, ID);
        let whole = manifest(DEPOT, ID, std::slice::from_ref(&good));
        let expected = Some(vec![original("SkyrimSE.exe", 7, Some(1))]);
        assert_eq!(read(&whole), expected);
        for end in 0..whole.len() {
            assert_eq!(read(&whole[..end]), None, "{end}");
        }
        // Damage in the list of files does not get past the checksum.
        for at in 0..good.len() + 10 {
            let mut bytes = whole.clone();
            bytes[at] ^= 0x10;
            assert_eq!(read(&bytes), None, "{at}");
        }

        let files = bytes(1, &good);
        let parts = |files: &[u8], about: &[u8]| {
            [section(FILES, files), section(ABOUT, about), END.to_vec()].concat()
        };
        let right = checksum(&files);
        assert_eq!(read(&parts(&files, &about(DEPOT, ID, 0, right))), expected);
        assert_eq!(read(&parts(&files, &about(DEPOT, ID, 0, 0))), expected);
        for about in [
            about(DEPOT + 1, ID, 0, right),
            about(DEPOT, 1, 0, right),
            about(DEPOT, ID, 1, right),
            about(DEPOT, ID, 0, right + 1),
            vec![],
        ] {
            assert_eq!(read(&parts(&files, &about)), None);
        }
        let about = about(DEPOT, ID, 0, 0);
        let twice = [section(FILES, &files), parts(&files, &about)].concat();
        let old = [&0x1634_9781u32.to_le_bytes()[..], &whole].concat();
        let zipped = [b"PK\x03\x04", &whole[..]].concat();
        for bytes in [twice, old, zipped, section(FILES, &files), END.to_vec()] {
            assert_eq!(read(&bytes), None);
        }
        for wrong in [
            file("..\\outside", 7, 0, &[1; 20]),
            file("C:\\Windows\\file", 7, 0, &[1; 20]),
            file("\\rooted", 7, 0, &[1; 20]),
            file("a\\\\b", 7, 0, &[1; 20]),
            file("a\nb", 7, 0, &[1; 20]),
            file("", 7, 0, &[1; 20]),
            file("short digest", 7, 0, &[1; 19]),
            [good.clone(), number(1, 7)].concat(),
            [good.clone(), bytes(1, b"\xFF")].concat(),
            [good.clone(), vec![0x0B]].concat(),
            [good.clone(), [&[0x10][..], &[0xFF; 9], &[2]].concat()].concat(),
        ] {
            assert_eq!(read(&parts(&bytes(1, &wrong), &about)), None, "{wrong:?}");
        }
        assert_eq!(read(&parts(&number(1, 7), &about)), None);

        // Without a checksum, damage must at least not do harm.
        let whole = parts(&files, &about);
        for at in 0..whole.len() {
            for byte in [0, 0x7F, 0x80, 0xFF] {
                let mut bytes = whole.clone();
                bytes[at] = byte;
                let _ = read(&bytes);
            }
        }
    }

    #[test]
    fn a_folder_is_compared_with_the_list() {
        let mut listing = Listing::default();
        let mut add = |folder: &str, name: &str, size, link| {
            let entry = Entry {
                name: name.into(),
                size,
                written: 0,
                changed: None,
                number: None,
                link,
            };
            listing
                .folders
                .entry(folder.into())
                .or_default()
                .push(entry);
        };
        add("", "skyrimse.exe", 10, false);
        add("Data", "Skyrim.esm", 20, false);
        add("Data", "Mod.esp", 5, false);
        add("Data", "link.bsa", 5, true);
        add("Data", "folder", 0, true);
        add("Data", "both.bsa", 5, false);
        add("", "settings.ini", 99, false);
        listing.gaps.push(Gap {
            path: "data/locked".into(),
            error: None,
        });
        let originals = [
            original("SkyrimSE.exe", 10, Some(1)),
            original("Data/Skyrim.esm", 21, Some(2)),
            original("Data/Update.esm", 30, Some(3)),
            original("Data/link.bsa", 5, Some(4)),
            original("Data/Folder/file", 5, Some(5)),
            original("Data/Locked/deep/file", 5, Some(6)),
            original("Data/both.bsa", 5, Some(7)),
            original("Data/Both.bsa", 5, Some(8)),
            original("Data/again.bsa", 5, Some(9)),
            original("Data/again.bsa", 5, Some(9)),
            original("settings.ini", 5, None),
            original("other settings.ini", 5, None),
        ];
        let found = compare(&originals, &listing);
        let paths = |found: &[Found]| -> Vec<_> {
            found
                .iter()
                .map(|found| {
                    (
                        found.original.path.clone(),
                        found.path.clone(),
                        found.entry.size,
                    )
                })
                .collect()
        };
        let names = |found: &[&Original]| -> Vec<_> {
            found.iter().map(|found| found.path.clone()).collect()
        };
        assert_eq!(names(&found.missing), ["Data/Update.esm", "Data/again.bsa"]);
        assert_eq!(
            paths(&found.other_size),
            [("Data/Skyrim.esm".into(), "Data/Skyrim.esm".into(), 20)]
        );
        assert_eq!(
            paths(&found.same_size),
            [("SkyrimSE.exe".into(), "skyrimse.exe".into(), 10)]
        );
        let unknown = [
            "Data/Folder/file",
            "Data/Locked/deep/file",
            "Data/both.bsa",
            "Data/link.bsa",
            "other settings.ini",
            "settings.ini",
        ];
        assert_eq!(names(&found.unknown), unknown);
        let others: Vec<_> = found.others.iter().map(|(path, _)| &**path).collect();
        assert_eq!(others, ["Data/Mod.esp", "Data/folder"]);
    }
}
