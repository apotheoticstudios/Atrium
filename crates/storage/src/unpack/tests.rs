use super::*;
use sevenz_rust2::{
    encoder_options::Lzma2Options, ArchiveEntry, ArchiveWriter, EncoderConfiguration,
    EncoderMethod, SourceReader,
};
use std::{
    collections::BTreeMap,
    io::Cursor,
    sync::OnceLock,
    time::{Duration, SystemTime},
};
use tempfile::{tempdir, TempDir};

type Entry<'a> = (&'a str, &'a [u8]);

fn entry(name: &str) -> ArchiveEntry {
    ArchiveEntry::new_file(name)
}
/// Every file in one block, which is what 7-Zip does.
fn solid(entries: &[Entry], methods: Vec<EncoderConfiguration>) -> Vec<u8> {
    let mut writer = ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
    writer.set_content_methods(methods);
    let names = entries.iter().map(|(name, _)| entry(name)).collect();
    let bodies = entries.iter().map(|(_, body)| SourceReader::new(*body));
    writer
        .push_archive_entries(names, bodies.collect())
        .unwrap();
    writer.finish().unwrap().into_inner()
}
/// Blocks in pieces of 256 KB, which are the smallest that the package makes.
fn pieces() -> Vec<EncoderConfiguration> {
    vec![Lzma2Options::from_level_mt(0, 2, 1).into()]
}
fn single(entries: Vec<(ArchiveEntry, Option<&[u8]>)>) -> Vec<u8> {
    let mut writer = ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
    for (entry, body) in entries {
        writer.push_archive_entry(entry, body).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

struct Lab(TempDir);
impl Lab {
    fn new() -> Self {
        Self(tempdir().unwrap())
    }
    fn open(&self, bytes: &[u8]) -> Result<(Vec<Member>, Contents)> {
        let path = self.0.path().join("archive");
        fs::write(&path, bytes).unwrap();
        open(&path, self.0.path(), &mut |_| true)
    }
    /// Unpacks everything and returns names with contents.
    fn all(&self, bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
        let (files, contents) = self.open(bytes)?;
        let out = tempdir().unwrap();
        let wanted = (0..files.len()).collect();
        let digests = contents.extract(&wanted, out.path(), &mut |_| true)?;
        assert_eq!(digests.len(), files.len());
        let read = |at| fs::read(out.path().join(&digests[&at])).unwrap();
        let files = files.into_iter().enumerate();
        Ok(files.map(|(at, file)| (file.path, read(at))).collect())
    }
    /// Reads everything without writing it, for tests that do this thousands of times.
    fn read(&self, bytes: &[u8]) -> Result<Vec<Vec<u8>>> {
        let (files, contents) = self.open(bytes)?;
        let wanted = (0..files.len()).collect();
        let found = contents.load(&wanted, &mut |_| true)?;
        Ok(found
            .into_iter()
            .collect::<BTreeMap<_, _>>()
            .into_values()
            .collect())
    }
    fn code(&self, bytes: &[u8]) -> &'static str {
        self.all(bytes).unwrap_err().code
    }
}

/// How long the list of files is. It is the end of an archive.
fn size(archive: &[u8]) -> usize {
    u64::from_le_bytes(archive[20..28].try_into().unwrap()) as usize
}
/// Puts another list of files into an archive, with checksums that fit again.
fn with_list(archive: &[u8], change: impl Fn(&mut Vec<u8>)) -> Vec<u8> {
    let start = archive.len() - size(archive);
    let mut list = archive[start..].to_vec();
    change(&mut list);
    let mut bytes = archive[..start].to_vec();
    bytes[20..28].copy_from_slice(&(list.len() as u64).to_le_bytes());
    bytes[28..32].copy_from_slice(&crc(&list).to_le_bytes());
    let sum = crc(&bytes[12..32]);
    bytes[8..12].copy_from_slice(&sum.to_le_bytes());
    bytes.extend(list);
    bytes
}
fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |sum, byte| {
        (0..8).fold(sum ^ *byte as u32, |sum, _| {
            (sum >> 1) ^ (0xEDB8_8320 & (sum & 1).wrapping_neg())
        })
    })
}

#[test]
fn a_solid_7z_archive_gives_up_only_the_wanted_files() {
    let lab = Lab::new();
    let long = vec![b'x'; 300_000];
    let entries: [Entry; 4] = [
        ("Data/a.txt", b"one"),
        ("Data/Größe.dds", &long),
        ("Data/b.txt", b"two"),
        ("Data/last.bin", &long),
    ];
    for methods in [
        vec![Lzma2Options::from_level(5).into()],
        vec![EncoderMethod::LZMA.into()],
        vec![
            EncoderMethod::BCJ_X86_FILTER.into(),
            EncoderMethod::LZMA2.into(),
        ],
        vec![EncoderMethod::COPY.into()],
        vec![EncoderMethod::BZIP2.into()],
        vec![EncoderMethod::DEFLATE.into()],
    ] {
        let archive = solid(&entries, methods);
        let all = lab.all(&archive).unwrap();
        let expected: Vec<_> = entries
            .map(|(name, body)| (name.into(), body.into()))
            .into();
        assert_eq!(all, expected);

        let (_, contents) = lab.open(&archive).unwrap();
        let out = tempdir().unwrap();
        let mut most = 0;
        let mut progress = |p: Progress| {
            most = most.max(p.done);
            assert!(p.done <= p.total);
            true
        };
        let found = contents.extract(&BTreeSet::from([2]), out.path(), &mut progress);
        let digest = &found.unwrap()[&2];
        assert_eq!(fs::read(out.path().join(digest)).unwrap(), b"two");
        assert_eq!(fs::read_dir(out.path()).unwrap().count(), 1);
        assert_eq!(most, 300_006, "nothing behind the wanted file is unpacked");
        let small = contents.load(&BTreeSet::from([0, 2]), &mut |_| true);
        assert_eq!(small.unwrap()[&0], b"one");

        // A long way to a file can be stopped.
        let mut stop = |p: Progress| p.done < 200_000;
        let stopped = contents.extract(&BTreeSet::from([2]), out.path(), &mut stop);
        assert_eq!(stopped.unwrap_err().code, "CANCELLED");
    }
}

/// Sizes around the limits, and some contents twice.
fn mixed() -> Vec<(String, Vec<u8>)> {
    let small = SMALL as usize;
    let sizes = [
        0,
        1,
        small,
        small + 1,
        3 * small,
        7,
        small - 1,
        0,
        1,
        small + 1,
    ];
    let body = |at: usize, size: usize| {
        let mut state = size as u32 | 1;
        let mut next = |_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            // Some of it can be packed.
            (state >> 24) as u8 & 0x3F
        };
        (
            format!("textures/f{at}.dds"),
            (0..size).map(&mut next).collect(),
        )
    };
    let sizes = sizes.iter().chain(&[300; 40]).enumerate();
    sizes.map(|(at, size)| body(at, *size)).collect()
}
fn zip_of(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in files {
        let options = zip::write::SimpleFileOptions::default();
        writer.start_file(name.as_str(), options).unwrap();
        writer.write_all(body).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn several_threads_unpack_the_same_as_one() {
    let files = mixed();
    let some: Vec<Entry> = files.iter().map(|(n, b)| (n.as_str(), &b[..])).collect();
    let blocks = files
        .iter()
        .map(|(n, b)| (entry(n), Some(&b[..])))
        .collect();
    let lzma = || vec![Lzma2Options::from_level(1).into()];
    for archive in [
        zip_of(&files),
        single(blocks),
        solid(&some, lzma()),
        solid(&some, pieces()),
    ] {
        let lab = Lab::new();
        let mut all = lab.all(&archive).unwrap();
        all.sort_unstable();
        let mut expected = files.clone();
        expected.sort_unstable();
        assert!(all == expected);

        // The same contents have one file, and nothing else stays behind.
        let (list, contents) = lab.open(&archive).unwrap();
        let out = tempdir().unwrap();
        let wanted = (0..list.len()).collect();
        let digests = contents
            .extract(&wanted, out.path(), &mut |_| true)
            .unwrap();
        let names: BTreeSet<_> = digests.into_values().collect();
        let there = fs::read_dir(out.path()).unwrap();
        let there = there.map(|file| file.unwrap().file_name().into_string().unwrap());
        assert_eq!(there.collect::<BTreeSet<_>>(), names);

        // Which of them counts must not depend on the threads.
        let known = contents.by_md5(&mut |_| true).unwrap();
        for (md5, at) in known {
            let body = |at: usize| &files.iter().find(|f| f.0 == list[at].path).unwrap().1;
            let same = (0..list.len()).filter(|&other| body(other) == body(at));
            assert_eq!(same.max(), Some(at), "{md5}");
        }
    }
}

#[test]
fn the_pieces_of_a_7z_block_unpack_to_the_same_as_the_block() {
    let files = mixed();
    let some: Vec<Entry> = files.iter().map(|(n, b)| (n.as_str(), &b[..])).collect();
    let archive = solid(&some, pieces());
    let total = files.iter().map(|file| file.1.len() as u64).sum::<u64>();
    let lab = Lab::new();
    // The new way, and the one for blocks without pieces.
    let both = |bytes: &[u8]| {
        let mut both = [lab.open(bytes).unwrap().1, lab.open(bytes).unwrap().1];
        let Reader::Seven(old) = &mut both[1].reader else {
            panic!("not a 7z archive");
        };
        old.pieces = vec![OnceLock::from(Vec::new())];
        both
    };
    let work = |contents: &Contents, wanted: &BTreeSet<usize>| match &contents.reader {
        Reader::Seven(seven) => (seven.work(wanted), seven.before(wanted)),
        _ => unreachable!(),
    };
    let [new, old] = both(&archive);
    let all: BTreeSet<_> = (0..files.len()).collect();
    assert_eq!(work(&new, &all), (total, total));
    // One of each size, and some that are far apart.
    let sets: [&[usize]; 7] = [&[0], &[1], &[2], &[4], &[9], &[3, 7, 30], &[48, 49]];
    let sets = sets.map(|set| set.iter().copied().collect());
    for wanted in sets.into_iter().chain([all.clone()]) {
        let [a, b] = [&new, &old].map(|contents| {
            let out = tempdir().unwrap();
            let digests = contents.extract(&wanted, out.path(), &mut |p| p.done <= p.total);
            digests.unwrap()
        });
        assert_eq!(a, b);
        assert_eq!(work(&new, &wanted).1, work(&old, &wanted).1);
    }
    // Nobody needs what is before the last file.
    let last = BTreeSet::from([files.len() - 1]);
    assert!(work(&new, &last).0 <= 512 << 10);
    assert_eq!(work(&old, &last), (total, total));

    // A damaged piece is found if a wanted file is in it.
    let mut damaged = archive.clone();
    damaged[200_000] ^= 1;
    for contents in both(&damaged) {
        let out = tempdir().unwrap();
        let failure = contents.extract(&all, out.path(), &mut |_| true);
        assert_eq!(failure.unwrap_err().code, "BAD_ZIP");
    }
    let [new, _] = both(&damaged);
    assert!(new.load(&last, &mut |_| true).unwrap()[&(files.len() - 1)] == files.last().unwrap().1);
}

/// Two files in one block with a piece each, both without compression.
fn two_pieces() -> Vec<u8> {
    let bodies: [Entry; 2] = [("a", b"one"), ("b", b"two two two")];
    let whole = solid(&bodies, vec![EncoderMethod::LZMA2.into()]);
    let old = b"\x01\0\x0Donetwo two two\0";
    assert_eq!(whole[32..whole.len() - size(&whole)], old[..]);
    let new = b"\x01\0\x02one\x01\0\x0Atwo two two\0";
    let changed = with_list(&whole, |list| {
        // The size of the stream.
        let at = list.windows(2).position(|w| w == [9, old.len() as u8]);
        list[at.unwrap() + 1] = new.len() as u8;
    });
    let mut bytes = [&changed[..32], new, &changed[32 + old.len()..]].concat();
    bytes[12..20].copy_from_slice(&(new.len() as u64).to_le_bytes());
    let sum = crc(&bytes[12..32]);
    bytes[8..12].copy_from_slice(&sum.to_le_bytes());
    bytes
}

#[test]
fn pieces_do_not_need_more_memory_than_allowed() {
    let lab = Lab::new();
    let (_, contents) = lab.open(&two_pieces()).unwrap();
    let Reader::Seven(seven) = &contents.reader else {
        panic!("not a 7z archive");
    };
    let bytes = [3, 11];
    assert_eq!(seven.work(&BTreeSet::from([1])), bytes[1]);
    let found = seven.pieces[0].get().unwrap();
    assert_eq!([found[0].bytes, found[1].bytes], bytes);
    // Pieces and dictionaries as 7-Zip makes them.
    let at_once = |piece: u64, dictionary: u64, memory: u64| {
        let mut pieces = found.clone();
        pieces[0].bytes = piece << 20;
        pieces::at_once(&pieces, dictionary << 20, memory << 20, 8)
    };
    assert_eq!(at_once(64, 16, 1536), 8);
    assert_eq!(at_once(256, 64, 1536), 4);
    assert_eq!(at_once(256, 64, 600), 1);
    assert_eq!(at_once(256, 64, 500), 0);
    assert_eq!(at_once(1000, 256, 1536), 0);
    assert_eq!(at_once(1 << 40, 1 << 30, 1536), 0);
}

#[test]
fn one_thread_that_fails_ends_the_others() {
    let files = mixed();
    let blocks = files
        .iter()
        .map(|(n, b)| (entry(n), Some(&b[..])))
        .collect();
    let some: Vec<Entry> = files.iter().map(|(n, b)| (n.as_str(), &b[..])).collect();
    let whole = solid(&some, vec![Lzma2Options::from_level(1).into()]);
    let pieces = solid(&some, pieces());
    for archive in [zip_of(&files), single(blocks), whole, pieces] {
        let lab = Lab::new();
        let (list, contents) = lab.open(&archive).unwrap();
        let wanted = (0..list.len()).collect();
        // All of them fail, small and large ones, as on a full drive.
        let full = |_: usize, _: &mut dyn Read| Err(crate::DISK_FULL);
        let failure = contents.read(&wanted, "Test", &full, &mut |_| true);
        assert_eq!(failure.unwrap_err().code, crate::DISK_FULL.code);
        // Only one does.
        let one = |i: usize, input: &mut dyn Read| match i {
            20 => Err(crate::DISK_FULL),
            _ => Ok(io::copy(input, &mut io::sink()).map(drop)?),
        };
        let failure = contents.read(&wanted, "Test", &one, &mut |_| true);
        assert_eq!(failure.unwrap_err().code, crate::DISK_FULL.code);
        // The user cancels while a thread is busy.
        let slow = |_: usize, _: &mut dyn Read| {
            std::thread::sleep(std::time::Duration::from_millis(120));
            Ok(())
        };
        let mut told = 0;
        let mut cancel = |_: Progress| {
            told += 1;
            told < 2
        };
        let stopped = contents.read(&wanted, "Test", &slow, &mut cancel);
        assert_eq!(stopped.unwrap_err().code, "CANCELLED");
        assert_eq!(told, 2, "nobody is asked again after that");
    }
}

#[test]
fn empty_files_and_folders_in_a_7z_archive_are_fine() {
    let archive = single(vec![
        (ArchiveEntry::new_directory("textures"), None),
        (entry("textures/empty.txt"), None),
        (entry("textures/a.dds"), Some(b"a")),
        (entry("b.dds"), Some(b"b")),
    ]);
    let found = Lab::new().all(&archive).unwrap();
    let found: Vec<_> = found
        .iter()
        .map(|(name, body)| (&**name, &**body))
        .collect();
    let expected: [Entry; 3] = [
        ("textures/empty.txt", b""),
        ("textures/a.dds", b"a"),
        ("b.dds", b"b"),
    ];
    assert_eq!(found, expected);
}

/// 7-Zip packs programs this way without being asked, and SKSE plugins are programs.
#[test]
fn four_streams_for_one_program_are_joined() {
    // Without a jump in the program, one stream has it all, and the last is only a start.
    let program = b"MZ a very small plugin";
    let mut list = vec![1, 4, 6, 0, 4, 9, program.len() as u8, 0, 0, 5, 0];
    list.extend([7, 0x0B, 1, 0, 1, 0x14, 3, 3, 1, 0x1B, 4, 1, 0, 1, 2, 3]);
    list.extend([0x0C, program.len() as u8, 0, 8, 0, 0]);
    let name: Vec<_> = "Oak.dll\0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    list.extend([5, 1, 0x11, name.len() as u8 + 1, 0]);
    list.extend(name);
    list.extend([0, 0]);
    let mut archive = seven::SIGNATURE.to_vec();
    archive.resize(32, 0);
    archive[7] = 4;
    archive.extend(program);
    archive.extend([0; 5]);
    archive[12] = program.len() as u8 + 5;
    let archive = with_list(&archive, |empty| *empty = list.clone());
    let found = Lab::new().all(&archive).unwrap();
    assert_eq!(found, [("Oak.dll".into(), program.to_vec())]);
}

#[test]
fn unsafe_names_and_links_in_a_7z_archive_are_refused() {
    let lab = Lab::new();
    for name in [
        "../a",
        "/a",
        "C:\\a",
        "a/../b",
        "a//b",
        "NUL",
        "a\u{202E}b",
        "",
        "a/.. /b",
        "a/.../b",
        "nul ./b",
        " ",
    ] {
        let archive = single(vec![(entry(name), Some(b"x"))]);
        assert_eq!(lab.code(&archive), "UNSAFE_ENTRY", "{name}");
    }
    for names in [["a", "A"], ["a/b", "a"], ["a", "a/b"], ["a", "A. "]] {
        let archive = single(names.map(|name| (entry(name), Some(b"x" as &[u8]))).into());
        assert_eq!(lab.code(&archive), "UNSAFE_ENTRY", "{names:?}");
    }
    // The same folder in two ways, and names that begin with the packed folder.
    let folder = |name| (ArchiveEntry::new_directory(name), None);
    let file = |name| (entry(name), Some(b"x" as &[u8]));
    let entries = vec![
        folder("."),
        folder("Textures"),
        folder("textures"),
        file("./Textures/a"),
        file("textures/b"),
    ];
    let found = lab.all(&single(entries)).unwrap();
    let names: Vec<_> = found.iter().map(|(name, _)| &**name).collect();
    assert_eq!(names, ["Textures/a", "textures/b"]);
    // What Windows leaves out of a name.
    let entries = vec![folder("Oak 1. "), file("Oak 1. /Textures /a.dds .")];
    let found = lab.all(&single(entries)).unwrap();
    assert_eq!(found[0].0, "Oak 1/Textures/a.dds");
    let marked = |attributes: u32| {
        let mut link = entry("link");
        link.has_windows_attributes = true;
        link.windows_attributes = attributes;
        single(vec![(link, Some(b"target"))])
    };
    assert_eq!(
        lab.code(&marked(0x420)),
        "UNSAFE_ENTRY",
        "a link on Windows"
    );
    assert_eq!(
        lab.code(&marked(0xA1FF_8000)),
        "UNSAFE_ENTRY",
        "a link on Unix"
    );
    assert_eq!(lab.code(&marked(0x21FF_8000)), "UNSAFE_ENTRY", "a device");
    assert!(lab.all(&marked(0x81A4_8020)).is_ok());
    let mut gone = entry("gone");
    gone.is_anti_item = true;
    let archive = single(vec![(gone, None), (entry("a"), Some(b"a"))]);
    assert_eq!(lab.code(&archive), "UNSAFE_ENTRY");
}

#[test]
fn a_7z_archive_cannot_expand_or_allocate_without_bounds() {
    let lab = Lab::new();
    let small = solid(&[("a", b"a")], vec![EncoderMethod::LZMA2.into()]);
    // The size of the block, one byte so far, becomes 20 MB.
    let bomb = |list: &mut Vec<u8>| {
        let at = list.windows(2).position(|w| w == [0x0C, 1]).unwrap();
        list.splice(at + 1..at + 2, [0xE1, 0, 0, 0x40]);
    };
    assert_eq!(lab.code(&with_list(&small, bomb)), "ZIP_LIMIT");
    assert_eq!(lab.code(&single(Vec::new())), "BAD_ZIP");

    // The property of LZMA2 is the size of its dictionary, and 40 means 4 GB.
    let dictionary = |list: &mut Vec<u8>| {
        let at = list.windows(3).position(|w| w == [0x21, 0x21, 1]).unwrap();
        list[at + 3] = 40;
    };
    let small = with_list(&small, dictionary);
    assert!(lab.all(&small).is_ok(), "one byte needs no 4 GB");
    // The same for a file that claims to have 2.5 GB, in an archive that is large enough for it.
    let mut large = with_list(&small, |list| {
        let at = list.windows(2).position(|w| w == [0x0C, 1]).unwrap();
        list.splice(at + 1..at + 2, [0xF0, 0, 0xF9, 0x02, 0x95]);
    });
    let list = large.split_off(large.len() - size(&large));
    let offset = large.len() as u64 - 32 + (3 << 20);
    large[12..20].copy_from_slice(&offset.to_le_bytes());
    let sum = crc(&large[12..32]);
    large[8..12].copy_from_slice(&sum.to_le_bytes());
    large.resize(large.len() + (3 << 20), 0);
    large.extend(list);
    assert!(lab.open(&large).is_ok());
    assert_eq!(lab.code(&large), "UNSUPPORTED_7Z");
    // Any other method, here the one for passwords.
    let locked = |list: &mut Vec<u8>| {
        let at = list.windows(3).position(|w| w == [0x21, 0x21, 1]).unwrap();
        list.splice(at..at + 4, [0x24, 0x06, 0xF1, 0x07, 0x01, 1, 0]);
    };
    assert_eq!(lab.code(&with_list(&small, locked)), "UNSUPPORTED_7Z");
}

#[test]
fn no_change_to_an_archive_makes_it_panic() {
    let bodies: [Entry; 3] = [("a", b"one"), ("b", b"two two two"), ("c", b"")];
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in bodies {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(name, options).unwrap();
        zip.write_all(body).unwrap();
    }
    let zip = zip.finish().unwrap().into_inner();
    let seven = solid(
        &bodies[..2],
        vec![
            EncoderMethod::BCJ_X86_FILTER.into(),
            EncoderMethod::LZMA2.into(),
        ],
    );
    let blocks = single(bodies.map(|(name, body)| (entry(name), Some(body))).into());
    // A longer list of files gets packed like a file.
    let names: Vec<_> = (0..12).map(|i| format!("textures/tree {i}.dds")).collect();
    let names: Vec<Entry> = names.iter().map(|name| (&**name, b"x" as &[u8])).collect();
    let packed = solid(&names, vec![EncoderMethod::LZMA2.into()]);
    let pieces = two_pieces();
    let first = |sample: &[u8]| sample[sample.len() - size(sample)];
    assert_eq!(
        [&seven, &blocks, &packed].map(|s| first(s)),
        [0x01, 0x01, 0x17]
    );
    std::thread::scope(|scope| {
        for sample in [&zip, &seven, &packed, &pieces] {
            scope.spawn(move || {
                let lab = Lab::new();
                let good = lab.read(sample).unwrap();
                for end in 0..sample.len() {
                    assert!(lab.read(&sample[..end]).is_err());
                    let mut changed = sample.clone();
                    for byte in [0, 0xFF, sample[end] ^ 1, sample[end] ^ 0x80] {
                        changed[end] = byte;
                        // Whatever still opens has the right contents.
                        assert!(lab.read(&changed).map_or(true, |found| found == good));
                    }
                }
            });
        }
        // The checksum over the list hides all that. An attacker would just correct it.
        for sample in [&seven, &blocks, &packed, &pieces] {
            scope.spawn(move || {
                let lab = Lab::new();
                assert!(lab.read(&with_list(sample, |_| ())).is_ok());
                for at in 0..size(sample) {
                    let _ = lab.read(&with_list(sample, |list| list.truncate(at)));
                    for byte in [0, 1, 0x7F, 0x80, 0xFF, 0x40] {
                        let _ = lab.read(&with_list(sample, |list| list[at] ^= byte));
                        let _ = lab.read(&with_list(sample, |list| list[at] = byte));
                        let _ = lab.read(&with_list(sample, |list| list.insert(at, byte)));
                    }
                }
            });
        }
    });
}

#[test]
fn the_contents_decide_what_an_archive_is() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("Oak.zip");
    let copy = |bytes: &[u8]| {
        fs::write(&path, bytes).unwrap();
        copy_archive(&path, None, None, &mut |_| true)
    };
    let seven = solid(&[("a", b"a")], vec![EncoderMethod::LZMA2.into()]);
    assert_eq!(copy(&seven).unwrap().extension, "7z");
    let rar = b"Rar!\x1A\x07\x01\0 and what follows it";
    assert_eq!(copy(rar).unwrap().extension, "rar");
    let failure = copy(&[b'x'; 100]).err().unwrap();
    assert_eq!(failure.code, "NOT_ZIP");
    let folder = copy_archive(dir.path(), None, None, &mut |_| true)
        .err()
        .unwrap();
    assert_eq!(folder.code, "NOT_ZIP");
}

/// A program with one section, which has the start of a 7z archive in it like the real ones.
fn program(behind: &[u8]) -> Vec<u8> {
    let mut all = vec![0; 0x200];
    all[..2].copy_from_slice(b"MZ");
    all[0x3C] = 0x80;
    all[0x80..0x84].copy_from_slice(b"PE\0\0");
    all[0x86] = 1;
    all[0x94] = 0x10;
    all[0xB8..0xC0].copy_from_slice(&[0, 1, 0, 0, 0, 2, 0, 0]);
    all.resize(0x300, 0);
    all[0x210..0x216].copy_from_slice(seven::SIGNATURE);
    all.extend(behind);
    all
}

#[test]
fn a_program_that_unpacks_itself_gives_its_archive() {
    let lab = Lab::new();
    let files: [Entry; 2] = [("Oak.esp", b"plugin"), ("textures/oak.dds", b"wood")];
    let archive = solid(&files, vec![EncoderMethod::LZMA2.into()]);
    let settings = b";!@Install@!UTF-8!\nTitle=\"Oak\"\n;!@InstallEnd@!";
    let whole = program(&[&settings[..], &archive].concat());
    let expected = files.map(|(name, body)| (name.into(), body.into()));
    assert_eq!(lab.all(&whole).unwrap(), expected);

    // The library gets the archive without the program, whichever of the two was there first.
    let copy = |bytes: &[u8]| {
        let path = lab.0.path().join("Oak.exe");
        let out = lab.0.path().join("copy");
        let _ = fs::remove_file(&out);
        fs::write(&path, bytes).unwrap();
        let copied = copy_archive(&path, Some(&out), None, &mut |_| true)?;
        Ok::<_, Failure>((copied.digest, copied.extension, fs::read(out).unwrap()))
    };
    let kept = copy(&whole).unwrap();
    assert_eq!((kept.1, &kept.2), ("7z", &archive));
    assert_eq!(copy(&archive).unwrap().0, kept.0);

    for other in [program(b""), program(&[b'x'; 100]), whole[..0x90].to_vec()] {
        assert_eq!(lab.code(&other), "PROGRAM");
        assert_eq!(copy(&other).unwrap_err().code, "PROGRAM");
    }
    // Getting the archive out can take long, and stops at once.
    let large = vec![7; 3 * CHUNK];
    let archive = solid(&[("Oak.bsa", &large)], vec![EncoderMethod::COPY.into()]);
    let path = lab.0.path().join("Large.exe");
    fs::write(&path, program(&archive)).unwrap();
    let mut copied = 0;
    let stopped = open(&path, lab.0.path(), &mut |step| {
        assert_eq!(step.stage, "Copying archive");
        copied = step.done;
        copied == 0
    });
    assert_eq!(stopped.err().unwrap().code, "CANCELLED");
    assert_eq!(copied, CHUNK as u64);
    // Everything in the header that Atrium reads.
    for at in (0..2).chain(0x3C..0x40).chain(0x80..0xC0) {
        for byte in [0, 1, 0x7F, 0x80, 0xFF] {
            let mut changed = whole.clone();
            changed[at] = byte;
            // The archive is found or not, but nothing else can come out.
            assert!(lab.all(&changed).map_or(true, |found| found == expected));
        }
    }
}

#[test]
fn checksums_count_as_long_as_the_file_stays_the_same() {
    let dir = tempdir().unwrap();
    let [source, dest] = ["source", "dest"].map(|name| dir.path().join(name));
    let copy = |dest: Option<&Path>, known: Option<Known<'_>>| {
        let mut read = 0;
        let copied = copy_archive(&source, dest, known, &mut |progress| {
            read = progress.done;
            true
        });
        (copied, read)
    };
    let archive = solid(&[("a", b"one")], vec![EncoderMethod::LZMA2.into()]);
    let sum = hex(Sha256::new_with_prefix(&archive));
    fs::write(&source, &archive).unwrap();
    let new = copy(None, None).0.unwrap();
    assert_eq!((&new.digest, new.seen), (&sum, None), "it can still change");
    let old = SystemTime::now() - Duration::from_secs(9);
    let set = |time| {
        File::options()
            .write(true)
            .open(&source)?
            .set_modified(time)
    };
    set(old).unwrap();
    let copied = copy(None, None).0.unwrap();
    assert_eq!((&copied.digest, copied.extension), (&sum, "7z"));

    // Any other digest shows where it comes from.
    let known = ("known", copied.seen.unwrap());
    let (again, read) = copy(None, Some(known));
    let again = again.unwrap();
    assert_eq!((&*again.digest, read), ("known", 0), "not read again");
    assert_eq!((again.bytes, again.extension), (copied.bytes, "7z"));
    assert_eq!(copy(Some(&dest), Some(known)).0.unwrap().digest, "known");
    assert_eq!(fs::read(&dest).unwrap(), archive);
    fs::remove_file(&dest).unwrap();
    set(old + Duration::from_secs(1)).unwrap();
    assert_eq!(copy(None, Some(known)).0.unwrap().digest, sum);
    // It changes while it is copied.
    let known = copied
        .known()
        .map(|known| (known.0, seen(&source.metadata().unwrap()).unwrap()));
    let changed = copy_archive(&source, Some(&dest), known, &mut |_| {
        set(old).unwrap();
        true
    });
    assert_eq!(changed.err().unwrap().code, "ARCHIVE_CHANGED");

    // The digest of a program is not that of the archive in it.
    fs::write(&source, program(&archive)).unwrap();
    set(old).unwrap();
    let known = ("known", seen(&source.metadata().unwrap()).unwrap());
    assert_eq!(copy(None, Some(known)).0.unwrap().digest, sum);
    fs::write(&source, "no archive, but long enough to be one").unwrap();
    set(old).unwrap();
    let known = ("known", seen(&source.metadata().unwrap()).unwrap());
    assert_eq!(copy(None, Some(known)).0.err().unwrap().code, "NOT_ZIP");
}

#[test]
fn rare_compressions_open_too() {
    let lab = Lab::new();
    let expected = [
        ("Oak.esp".to_owned(), b"plugin".to_vec()),
        ("empty.txt".to_owned(), Vec::new()),
        ("textures/oak.dds".to_owned(), b"wood wood wood".to_vec()),
    ];
    let ppmd = include_bytes!("ppmd.7z");
    for archive in [
        &ppmd[..],
        include_bytes!("lzma.zip"),
        include_bytes!("bzip2.zip"),
    ] {
        let mut all = lab.all(archive).unwrap();
        all.sort_unstable();
        assert_eq!(all, expected);
    }
    // Another program unpacks this one, and what it does with damage must not get through.
    let (_, contents) = lab.open(ppmd).unwrap();
    assert!(matches!(contents.reader, Reader::Unpacked(_)));
    let mut damaged = ppmd.to_vec();
    damaged[40] ^= 1;
    assert!(["BAD_ZIP", "RAR"].contains(&lab.code(&damaged)));
}

#[test]
fn a_zip_with_records_for_large_archives_opens() {
    let lab = Lab::new();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in [("a", b"one"), ("b", b"two")] {
        let options = zip::write::SimpleFileOptions::default().large_file(true);
        zip.start_file(name, options).unwrap();
        zip.write_all(body).unwrap();
    }
    let plain = zip.finish().unwrap().into_inner();
    let end = plain.len() - 22;
    let number = |at: usize| u32::from_le_bytes(plain[at..at + 4].try_into().unwrap());
    let (span, offset) = (number(end + 12), number(end + 16));
    // Like a program that always writes the new record, and only points to it in the old one.
    let mut large = plain[..end].to_vec();
    large.extend(b"PK\x06\x06");
    large.extend(44u64.to_le_bytes());
    large.extend([45, 0, 45, 0]);
    large.extend([0; 8]);
    for number in [2, 2, span.into(), offset.into(), end as u64] {
        // The last one already belongs to the locator.
        if number == end as u64 {
            large.extend(b"PK\x06\x07\0\0\0\0");
        }
        large.extend(number.to_le_bytes());
    }
    large.extend([1, 0, 0, 0]);
    let old = large.len();
    large.extend(&plain[end..]);
    large[old + 8..old + 20].fill(0xFF);
    let expected = lab.all(&plain).unwrap();
    assert_eq!(lab.all(&large).unwrap(), expected);

    for at in end..large.len() {
        for byte in [0, 1, 0x7F, 0xFF] {
            let mut changed = large.clone();
            changed[at] = byte;
            assert!(lab.all(&changed).map_or(true, |found| found == expected));
        }
    }
    let mut many = large.clone();
    for at in [24, 32] {
        many[end + at..end + at + 8].copy_from_slice(&(MAX_ENTRIES as u64 + 1).to_le_bytes());
    }
    assert_eq!(lab.code(&many), "ZIP_LIMIT");
    // The two records must not mean different files.
    large[old + 8..old + 12].copy_from_slice(&[1, 0, 1, 0]);
    assert_eq!(lab.code(&large), "BAD_ZIP");
}

/// `cargo test -p atrium-storage --release -- --ignored`
#[test]
#[ignore = "slow without optimisation"]
fn a_7z_archive_can_have_very_many_files() {
    let lab = Lab::new();
    let many = |count: usize| {
        let files = (0..count).map(|i| (entry(&format!("sound/voice/a mod/{i}.fuz")), None));
        single(files.collect())
    };
    assert_eq!(lab.open(&many(MAX_ENTRIES)).unwrap().0.len(), MAX_ENTRIES);
    assert_eq!(lab.code(&many(MAX_ENTRIES + 1)), "ZIP_LIMIT");
}

#[test]
fn several_threads_answer_in_order_and_stop_at_a_failure() {
    let items: Vec<_> = (0..1000).collect();
    let mut last = None;
    let double = |n: &u64| Ok(n * 2);
    let mut note = |now: crate::Progress| {
        last = Some((now.done, now.total));
        true
    };
    let answers = threads::look(&items, double, "Looking", &mut note).unwrap();
    assert!(answers.into_iter().eq(items.iter().map(|n| n * 2)));
    assert_eq!(last, Some((1000, 1000)));

    let fail = |n: &u64| if *n == 700 { Err(damaged()) } else { Ok(()) };
    let failure = threads::look(&items, fail, "Looking", &mut |_| true).unwrap_err();
    assert_eq!(failure.code, damaged().code);
    let failure = threads::look(&items, double, "Looking", &mut |_| false).unwrap_err();
    assert_eq!(failure.code, "CANCELLED");
}

#[test]
fn a_zip_with_a_password_is_not_a_damaged_one() {
    let lab = Lab::new();
    let mut zip = zip_of(&[("Oak.esp".into(), b"oak".to_vec())]);
    let list = zip.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    // The lowest bit of these says so.
    zip[6] |= 1;
    zip[list + 8] |= 1;
    assert_eq!(lab.code(&zip), "ZIP_PASSWORD");
    zip.truncate(list);
    assert_eq!(lab.code(&zip), "BAD_ZIP");
    let path = lab.0.path().join("archive");
    assert!(is_archive(&path).unwrap());
    for no in [&b"MZ and an archive"[..], b"<html>", b""] {
        fs::write(&path, no).unwrap();
        assert!(!is_archive(&path).unwrap());
    }
}
