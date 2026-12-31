use super::*;
use crate::{plugins::tests::World, Inspect};
use flate2::{read::ZlibEncoder, Compression};
use std::{
    io::Cursor,
    path::PathBuf,
    time::{Duration, SystemTime},
};

const NONE: u16 = 0;
const ZLIB: u16 = 1;
const LZ4: u16 = 2;

fn put(out: &mut Vec<u8>, text: &str) {
    out.extend((text.len() as u16).to_le_bytes());
    out.extend(text.bytes());
}

/// A block that takes all bytes as they are, except that a long run of one byte is repeated.
fn pack(plain: &[u8]) -> Vec<u8> {
    let start = plain.iter().position(|&byte| byte == 0xAA);
    let (text, run) = plain.split_at(start.map_or(plain.len(), |at| at + 1));
    let length = |out: &mut Vec<u8>, mut rest: usize| {
        while rest >= 255 {
            out.push(255);
            rest -= 255;
        }
        out.push(rest as u8);
    };
    let mut out = vec![0xFF];
    length(&mut out, text.len() - 15);
    out.extend(text);
    if !run.is_empty() {
        out.extend([1, 0]);
        length(&mut out, run.len() - 4 - 15);
    }
    out
}

struct Made {
    version: u32,
    form_version: u8,
    compression: u16,
    /// Whether a save without compression has the two sizes.
    sizes: bool,
}
const USUAL: Made = Made {
    version: 12,
    form_version: 78,
    compression: LZ4,
    sizes: true,
};

fn save(made: &Made, number: u32, regular: &[&str], light: &[&str]) -> Vec<u8> {
    let mut head = Vec::new();
    head.extend(made.version.to_le_bytes());
    head.extend(number.to_le_bytes());
    put(&mut head, "Lydia");
    head.extend(31u32.to_le_bytes());
    for text in ["Whiterun", "012.34.56", "NordRace"] {
        put(&mut head, text);
    }
    head.extend([0; 18]);
    head.extend([4u32, 3].into_iter().flat_map(u32::to_le_bytes));
    let special = made.version >= 12;
    if special {
        head.extend(made.compression.to_le_bytes());
    }

    let mut lists = vec![regular.len() as u8];
    regular.iter().for_each(|name| put(&mut lists, name));
    if special && made.form_version >= 78 {
        lists.extend((light.len() as u16).to_le_bytes());
        light.iter().for_each(|name| put(&mut lists, name));
    }
    let mut body = vec![made.form_version];
    body.extend((lists.len() as u32).to_le_bytes());
    body.extend(lists);
    body.extend([0xAA; 1000]);
    let size = body.len() as u32;
    let body = match made.compression {
        ZLIB => {
            let mut packed = Vec::new();
            let mut encoder = ZlibEncoder::new(&body[..], Compression::default());
            encoder.read_to_end(&mut packed).unwrap();
            packed
        }
        LZ4 => pack(&body),
        _ => body,
    };

    let mut file = MAGIC.to_vec();
    file.extend((head.len() as u32).to_le_bytes());
    file.extend(head);
    file.extend([7; 4 * 3 * 4].iter().take(if special { 48 } else { 36 }));
    if special && made.sizes {
        file.extend(size.to_le_bytes());
        file.extend((body.len() as u32).to_le_bytes());
    }
    file.extend(body);
    file
}

fn look(bytes: &[u8], has: &[(&str, bool)]) -> Option<Details> {
    let has = has.iter().map(|&(name, on)| (fold(name), on)).collect();
    read(Cursor::new(bytes), &has)
}

#[test]
fn the_names_of_characters_are_known() {
    let library = tempfile::tempdir().unwrap();
    let folder = library.path().join("profiles/default/saves");
    assert!(characters(library.path(), "default").is_empty());
    fs::create_dir_all(&folder).unwrap();
    for number in 1..3 {
        let file = folder.join(format!("Save{number}.ess"));
        fs::write(file, save(&USUAL, number, &["Skyrim.esm"], &[])).unwrap();
    }
    fs::write(
        folder.join("Save1.skse"),
        "something else that is long enough",
    )
    .unwrap();
    fs::write(folder.join("Save3.ess"), MAGIC).unwrap();
    assert_eq!(characters(library.path(), "default"), ["Lydia"]);
}

#[test]
fn the_newest_save_says_whether_the_character_is_a_woman() {
    let library = tempfile::tempdir().unwrap();
    let folder = library.path().join("profiles/default/saves");
    let plays = || plays_woman(library.path(), "default");
    assert_eq!(plays(), None);
    fs::create_dir_all(&folder).unwrap();
    let write = |name: &str, bytes: &[u8], day: u64| {
        fs::write(folder.join(name), bytes).unwrap();
        let file = File::options().write(true).open(folder.join(name)).unwrap();
        let time = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(day * 86_400);
        file.set_modified(time).unwrap();
    };
    let man = save(&USUAL, 1, &["Skyrim.esm"], &[]);
    let mut woman = man.clone();
    // It comes right behind the race.
    let race = man.windows(8).position(|part| part == b"NordRace").unwrap();
    woman[race + 8] = 1;
    write("Man.ess", &man, 1);
    assert_eq!(plays(), Some(false));
    write("Woman.ESS", &woman, 2);
    assert_eq!(plays(), Some(true));
    // One that nobody can read does not count, and neither does another file.
    write("Damaged.ess", MAGIC, 3);
    write("Man.ess.bak", &man, 4);
    assert_eq!(plays(), Some(true));
}

#[test]
fn reads_every_kind_of_save() {
    let has = [("skyrim.esm", true), ("Off.esp", false)];
    let regular = ["Skyrim.esm", "OFF.esp", "Gone.esp"];
    let missing = |name: &str, light, off| Missing {
        name: name.into(),
        light,
        off,
    };
    let kinds = [
        (12, 78, LZ4, true),
        (12, 78, ZLIB, true),
        (12, 78, NONE, true),
        (12, 78, NONE, false),
        (12, 79, LZ4, true),
        (12, 77, LZ4, true),
        (12, 74, ZLIB, true),
        (9, 74, NONE, false),
        (8, 78, NONE, false),
    ];
    for (version, form_version, compression, sizes) in kinds {
        let made = Made {
            version,
            form_version,
            compression,
            sizes,
        };
        let details = look(&save(&made, 7, &regular, &["Small.esl"]), &has).unwrap();
        let has_light = version == 12 && form_version >= 78;
        let mut expected = vec![
            missing("OFF.esp", false, true),
            missing("Gone.esp", false, false),
        ];
        expected.extend(has_light.then(|| missing("Small.esl", true, false)));
        let expected = Details {
            number: 7,
            character: "Lydia".into(),
            level: 31,
            place: "Whiterun".into(),
            race: "NordRace".into(),
            played: "012.34.56".into(),
            plugins: if has_light { 4 } else { 3 },
            missing: expected,
        };
        assert_eq!(details, expected, "{version} {form_version} {compression}");
    }
}

#[test]
fn unpacks_repeats_that_overlap_and_stops_at_the_limit() {
    // Three bytes, ten that repeat them, then five more bytes.
    let block = b"\x36abc\x03\x00\x50hello";
    let unpack = |bytes: &[u8], limit| {
        let mut out = Vec::new();
        lz4(&mut &bytes[..], limit, &mut out).map(|_| out)
    };
    assert_eq!(unpack(block, 18).unwrap(), b"abcabcabcabcahello");
    for limit in 0..18 {
        assert_eq!(
            unpack(block, limit).unwrap(),
            b"abcabcabcabcahello"[..limit]
        );
    }
    assert_eq!(unpack(block, 19), None);
    // Nothing comes before the first byte, and a distance of zero means nothing.
    assert_eq!(unpack(b"\x10a\x02\x00", 9), None);
    assert_eq!(unpack(b"\x10a\x00\x00", 9), None);
    // Long steps take no more than the limit, but have to be read up to their end.
    let long = [&b"\x1Fa\x01\x00"[..], &[255; 5000], &[0]].concat();
    assert_eq!(unpack(&long, 1000).unwrap(), [b'a'; 1000]);
    assert_eq!(unpack(&long[..5000], 1000), None);
    let long = [&b"\xF0\xFF\x00"[..], &[b'a'; 270]].concat();
    assert_eq!(unpack(&long, 5).unwrap(), b"aaaaa");
}

#[test]
fn any_change_to_a_save_is_harmless() {
    for compression in [NONE, ZLIB, LZ4] {
        let made = Made {
            compression,
            ..USUAL
        };
        let sample = save(&made, 7, &["Skyrim.esm"], &["Small.esl"]);
        // What follows the names is not needed, so that cutting it off can still work.
        for length in 0..sample.len() {
            look(&sample[..length], &[]);
        }
        assert!(look(&sample[..150], &[]).is_none());
        let mut changed = sample.clone();
        for at in 0..sample.len() {
            for value in [0, 1, 0x7F, 0x80, 0xFF, sample[at] ^ 1] {
                changed[at] = value;
                look(&changed, &[]);
            }
            changed[at] = sample[at];
        }
    }
}

#[test]
fn lists_the_saves_of_a_profile_newest_first() {
    let mut world = World::new();
    let plugin = b"TES4\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x2C\0\0\0";
    world.add("Mod", &[("Mod.esp", plugin)]);
    let id = world.target().id;
    // It is in the library, but not in the profile.
    let zip = world.zip("Gone.zip", &[("Gone.esp", plugin)]);
    let gone = world
        .store
        .import_zip(&zip, World::details("Gone", "1"), |_| true)
        .unwrap()
        .variant_id;
    let folder = profile_data::folder(&world.store.1, &id, Group::Saves).unwrap();
    let write = |name: &str, bytes: &[u8], day: u64| {
        let path: PathBuf = folder.join(name);
        fs::write(&path, bytes).unwrap();
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(day * 86_400);
        let file = File::options().write(true).open(path).unwrap();
        file.set_modified(time).unwrap();
    };
    let good = save(&USUAL, 1, &["Skyrim.esm", "mod.ESP"], &[]);
    let bad = save(&USUAL, 2, &["Skyrim.esm", "Gone.esp"], &[]);
    write("Old.ess", &good, 1);
    write("New.ESS", &bad, 3);
    write("new.skse", b"made up", 3);
    write("Damaged.ess", b"TESV_SAVEGAME", 2);
    write("Empty.ess", b"", 0);
    write("Old.ess.bak", &good, 5);
    fs::create_dir(folder.join("Folder.ess")).unwrap();

    let request = Inspect {
        target: world.target(),
        draft: None,
    };
    let analysis = world.store.inspect(request, None).unwrap().analysis;
    let analysis = analysis.unwrap();
    let needed = world
        .store
        .needed_by_save(&world.target(), &analysis, "New.ESS")
        .unwrap();
    assert_eq!(needed.len(), 1);
    assert_eq!(
        (needed[0].plugin.name.as_str(), &needed[0].mods),
        ("Gone.esp", &vec![gone])
    );
    let saves = world.store.saves(&world.target(), &analysis).unwrap();
    let shown: Vec<_> = saves
        .iter()
        .map(|save| {
            let missing = save.details.as_ref().map(|details| {
                let names = details.missing.iter().map(|m| m.name.as_str());
                names.collect::<Vec<_>>()
            });
            let day = save.time / 86_400;
            (save.file.as_str(), day, save.co_save, missing)
        })
        .collect();
    let expected = [
        ("New.ESS", 3, true, Some(vec!["Gone.esp"])),
        ("Damaged.ess", 2, false, None),
        ("Old.ess", 1, false, Some(vec![])),
        ("Empty.ess", 0, false, None),
    ];
    assert_eq!(shown, expected);
    assert_eq!(saves[1].problem, Some(DAMAGED));
    assert_eq!(saves[0].problem, None);
    let page = serde_json::to_value(&saves[0]).unwrap();
    assert_eq!(page["coSave"], true);
    assert_eq!(page["details"]["missing"][0]["off"], false);
}
