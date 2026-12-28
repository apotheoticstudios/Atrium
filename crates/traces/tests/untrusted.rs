//! None of these files can be trusted. Whatever is in them, a reader must not panic, and it must
//! not take long.
use atrium_traces::{clean, crash, dump, log, skse, steam, wer};
use std::{fs, io::Cursor, path::Path, sync::LazyLock, thread};

/// The readers of whole files. Each tells whether it knows the file.
const READERS: [fn(&[u8]) -> bool; 8] = [
    |bytes| crash::read(bytes).is_some_and(|crash| crash.signature().is_some()),
    |bytes| crash::previous_session(bytes).is_some(),
    |bytes| dump::read(bytes).is_some(),
    |bytes| skse::read(bytes).is_some(),
    |bytes| skse::read_loader(bytes).is_some(),
    |bytes| !steam::game_runs(bytes).is_empty(),
    |bytes| steam::manifest(bytes).is_some(),
    |bytes| wer::read(bytes).is_some(),
];

fn read_log(bytes: &[u8]) {
    let mut file = Cursor::new(bytes);
    let end = log::Position::of(&mut file).unwrap();
    assert_eq!(end.end, bytes.len() as u64);
    assert_eq!(log::read(&mut file, Some(&end)).unwrap().entries, 0);
    log::read(&mut file, None).unwrap();
}
fn clean(bytes: &[u8]) {
    static CLEANER: LazyLock<clean::Cleaner> = LazyLock::new(|| {
        clean::Cleaner::new(&clean::Private {
            secrets: &["secret"],
            home: Some(r"C:\Users\Jane"),
            names: &["Jane"],
            folders: &[(r"C:\Games", "<game>")],
        })
    });
    CLEANER.clean(&String::from_utf8_lossy(bytes));
}
fn everything(bytes: &[u8]) {
    for reader in READERS {
        reader(bytes);
    }
    read_log(bytes);
    clean(bytes);
}

/// Runs a test on all fixtures at the same time.
fn for_all(test: impl Fn(&[u8], Random) + Sync) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let files = fs::read_dir(folder).unwrap();
    let mut files: Vec<_> = files
        .map(|file| fs::read(file.unwrap().path()).unwrap())
        .collect();
    assert_eq!(files.len(), 13);
    // For the same random numbers each time.
    files.sort();
    thread::scope(|threads| {
        for (seed, bytes) in files.iter().enumerate() {
            let random = Random(seed as u64 + 1);
            let test = &test;
            threads.spawn(move || test(bytes, random));
        }
    });
}
fn wide(text: &str) -> Vec<u8> {
    let units = std::iter::once(0xFEFF).chain(text.encode_utf16());
    units.flat_map(u16::to_le_bytes).collect()
}

struct Random(u64);
impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % end
    }
}
/// What the formats are made of.
const SIGNS: &[u8] = b"\n\t []{}()<>\"'`:=+-.,|/\\@#*0123456789abcdefFE\0\r\x80\xC3\xFF";

#[test]
fn cut_at_every_length() {
    for_all(|bytes, _| {
        let known: Vec<_> = READERS.into_iter().filter(|reader| reader(bytes)).collect();
        for length in 0..bytes.len() {
            for reader in &known {
                reader(&bytes[..length]);
            }
            if known.is_empty() {
                read_log(&bytes[..length]);
            }
        }
    });
}

#[test]
fn damaged() {
    for_all(|bytes, mut random| {
        for _ in 0..30 {
            let mut bytes = bytes.to_vec();
            for _ in 0..=random.below(40) {
                let at = random.below(bytes.len());
                let to = (at + random.below(60)).min(bytes.len());
                match random.below(4) {
                    0 => bytes[at] = random.below(256) as u8,
                    1 => bytes[at] = SIGNS[random.below(SIGNS.len())],
                    // Something is missing, or there twice.
                    2 if bytes.len() > 100 => drop(bytes.drain(at..to)),
                    _ => bytes.extend_from_within(at..to),
                }
            }
            everything(&bytes);
            everything(&wide(&String::from_utf8_lossy(&bytes)));
        }
    });
}

#[test]
fn random_bytes() {
    let mut random = Random(1);
    for round in 0..100 {
        let length = random.below(3000);
        let any = |random: &mut Random| random.below(256) as u8;
        let signs = |random: &mut Random| SIGNS[random.below(SIGNS.len())];
        let bytes: Vec<u8> = (0..length)
            .map(|_| {
                if round % 2 == 0 {
                    any(&mut random)
                } else {
                    signs(&mut random)
                }
            })
            .collect();
        everything(&bytes);
    }
}

#[test]
fn lines_without_end() {
    // Longer than what is read of a line.
    for_all(|bytes, mut random| {
        let mut long = Vec::new();
        for line in bytes.split_inclusive(|byte| *byte == b'\n') {
            let at = random.below(line.len());
            long.extend(&line[..at]);
            let sign = SIGNS[random.below(SIGNS.len())];
            long.resize(long.len() + 9000, sign);
            long.extend(&line[at..]);
        }
        everything(&long);
    });
    for sign in ["a", "é", "[", "\0", "{", "\"", "1.", "a:", "\\Users\\"] {
        everything(sign.repeat(100_000).as_bytes());
    }
}
