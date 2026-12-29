use super::*;
use crate::{
    archives::tests::bsa,
    launcher::{version::fixture, LaunchAction},
    plugins::tests::World,
};
use std::io::Cursor;

const LOADER: (&str, &[u8]) = ("skse64_loader.exe", b"made up");
const LIBRARY: &str = "SKSE/Plugins/versionlib-1-6-1170-0.bin";

/// A DLL with one section that has these exports and their contents.
fn dll(exports: &[(&str, &[u8])]) -> Vec<u8> {
    let count = exports.len() as u32;
    let names = 40 + 10 * count;
    let mut texts = Vec::new();
    let (mut addresses, mut places, mut numbers) = (Vec::new(), Vec::new(), Vec::new());
    let mut contents = names + exports.iter().map(|(n, _)| n.len() as u32 + 1).sum::<u32>();
    let length = contents;
    let mut data = Vec::new();
    for (at, (name, value)) in exports.iter().enumerate() {
        places.extend((0x1000 + names + texts.len() as u32).to_le_bytes());
        texts.extend(name.bytes().chain([0]));
        addresses.extend((0x1000 + contents).to_le_bytes());
        numbers.extend((at as u16).to_le_bytes());
        contents += value.len() as u32;
        data.extend_from_slice(value);
    }
    let mut table = vec![0; 20];
    let tables = [count, count, 0x1028, 0x1028 + 4 * count, 0x1028 + 8 * count];
    table.extend(tables.into_iter().flat_map(u32::to_le_bytes));
    let section = [table, addresses, places, numbers, texts, data].concat();
    let mut file = fixture()[..512].to_vec();
    for (at, value) in [
        (72, 1_600_000_000),
        (200, 0x1000),
        (204, length),
        (344, section.len() as u32),
    ] {
        file[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    [file, section].concat()
}

fn data(ways: u32, more: u32, versions: &[u32]) -> PluginData {
    let mut data = [0; 0x350];
    data[0] = 1;
    data[8] = b'A';
    let fields = [(0x304, more), (0x308, ways)].into_iter();
    let versions = versions.iter().zip((0x30C..).step_by(4));
    for (at, value) in fields.chain(versions.map(|(&v, at)| (at, v))) {
        data[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    data
}
fn new_dll(ways: u32, more: u32, versions: &[u32]) -> Vec<u8> {
    dll(&[
        ("SKSEPlugin_Load", b"code"),
        ("SKSEPlugin_Version", &data(ways, more, versions)),
    ])
}
fn old_dll() -> Vec<u8> {
    dll(&[("SKSEPlugin_Load", b"code"), ("SKSEPlugin_Query", b"code")])
}

fn mesh(types: &[&str]) -> Vec<u8> {
    let mut mesh = b"Gamebryo File Format, Version 20.2.0.7\n\x07\0\x02\x14\x01".to_vec();
    mesh.extend(
        [12, types.len() as u32, 83]
            .into_iter()
            .flat_map(u32::to_le_bytes),
    );
    mesh.extend(b"\x05Name\0\x01\0\x01\0");
    mesh.extend((types.len() as u16).to_le_bytes());
    for name in types {
        mesh.extend((name.len() as u32).to_le_bytes());
        mesh.extend(name.bytes());
    }
    mesh
}
fn plugin(form_version: u32, version: f32) -> Vec<u8> {
    let mut plugin = b"TES4".to_vec();
    plugin.extend(
        [18, 0, 0, 0, form_version]
            .into_iter()
            .flat_map(u32::to_le_bytes),
    );
    plugin.extend(b"HEDR\x0C\0");
    plugin.extend(version.to_le_bytes());
    plugin.extend([0; 8]);
    plugin
}

fn found(world: &mut World) -> Vec<(&'static str, Vec<String>)> {
    let target = Some(world.target());
    let state = world.store.launcher(target, LaunchAction::Check {}, None);
    let checks = state.unwrap().checks.into_iter();
    let found = checks.filter_map(|check| {
        let found = check.found?;
        assert_eq!(check.level, "warning");
        assert_eq!(found.count, found.files.len());
        assert!(check.detail.contains(&found.files[0]), "{}", check.detail);
        Some((found.code, found.files))
    });
    found.collect()
}

#[test]
fn a_healthy_setup_has_no_findings() {
    let mut world = World::new();
    world.choose_game(&[
        ("SkyrimSE.exe", &fixture()),
        LOADER,
        ("skse64_1_6_1170.dll", b"made up"),
        ("Data/Skyrim.esm", b"made up"),
        ("Data/Skyrim - Textures0.bsa", b"BSA\0\x69\0\0\0"),
        // Not from a mod, so somebody has it there for a reason.
        ("Data/Loose.bsa", b"made up"),
        ("Data/SKSE/Plugins/In Game.dll", &new_dll(7, 0, &[])),
    ]);
    world.add("Scripts of SKSE", &scripts(&SCRIPTS));
    world.add(
        "Healthy",
        &[
            ("Healthy.esp", &plugin(44, 1.71)),
            ("healthy.bsa", b"BSA\0\x69\0\0\0more"),
            ("Healthy - Textures.bsa", b"BSA\0\x69\0\0\0"),
            ("Skyrim - Textures0.bsa", b"BSA\0\x69\0\0\0"),
            ("Listed.bsa", b"BSA\0\x69\0\0\0"),
            (LIBRARY, b"made up"),
            ("SKSE/Plugins/New.dll", &new_dll(5, 0, &[])),
            (
                "SKSE/Plugins/One Version.dll",
                &new_dll(0, 0, &[0x0106_4920]),
            ),
            ("SKSE/Plugins/Helper.dll", &dll(&[("Other", b"code")])),
            ("SKSE/Plugins/No Exports.dll", &dll(&[])),
            ("SKSE/Plugins/Deeper/Old.dll", b"made up"),
            ("meshes/new.nif", &mesh(&["NiNode", "BSTriShape"])),
            // Strips in a collision shape are fine.
            ("meshes/old.nif", &mesh(&["NiTriShape", "NiTriStripsData"])),
            ("meshes/other.nif", b"made up"),
        ],
    );
    let id = world.target().id;
    let ini = profile_data::folder(&world.store.1, &id, Group::Ini).unwrap();
    fs::write(ini.join("Skyrim.ini"), "sResourceArchiveList2=LISTED.bsa").unwrap();
    assert_eq!(found(&mut world), []);
    let start = world.store.game_path(Some(world.target()), true, true);
    assert!(start.unwrap().ends_with("skse64_loader.exe"));
}

/// These files as a mod has them.
fn scripts(names: &[&'static str]) -> Vec<(&'static str, &'static [u8])> {
    let path = |name| &*format!("Scripts/{name}").leak();
    names
        .iter()
        .map(|name| (path(name), &b"made up"[..]))
        .collect()
}

#[test]
fn skse_needs_its_scripts() {
    let mut world = World::new();
    world.choose_game(&[
        ("SkyrimSE.exe", &fixture()),
        ("Data/Skyrim.esm", b"made up"),
        ("Data/Scripts/Other.pex", b"made up"),
    ]);
    world.add("Loose", &scripts(&SCRIPTS));
    let packed = bsa(0x69, &[("scripts", &SCRIPTS)]);
    world.add("Packed", &[("P.esp", &plugin(44, 1.7)), ("P.bsa", &packed)]);
    let on = |world: &mut World, on: [bool; 2]| {
        for (row, on) in world.rows.iter_mut().zip(on) {
            row.enabled = on;
        }
        world.save();
        found(world)
    };
    let data = world.dir.path().join("Skyrim Special Edition/Data");
    let put = |path: &str| fs::write(data.join(path), "made up").unwrap();
    let missing = |names: &[&str]| {
        let names = names.iter().map(|name| name.to_string()).collect();
        ("skse_scripts", names)
    };
    assert_eq!(on(&mut world, [false, false]), [], "without SKSE");
    put("../skse64_loader.exe");
    assert_eq!(
        on(&mut world, [false, false]),
        [],
        "it has a warning already"
    );

    put("../skse64_1_6_1170.dll");
    assert_eq!(on(&mut world, [false, false]), [missing(&SCRIPTS)]);
    // Skyrim starts all the same.
    let start = world.store.game_path(Some(world.target()), true, true);
    assert!(start.unwrap().ends_with("skse64_loader.exe"));
    assert_eq!(on(&mut world, [true, false]), []);
    assert_eq!(on(&mut world, [false, true]), []);

    put("Scripts/skse.PEX");
    assert_eq!(on(&mut world, [false, false]), [missing(&SCRIPTS[1..])]);
    for name in SCRIPTS {
        put(&format!("Scripts/{name}"));
    }
    assert_eq!(on(&mut world, [false, false]), []);
}

#[test]
fn names_what_does_not_fit_the_game() {
    let mut world = World::new();
    world.choose_game(&[
        ("SkyrimSE.exe", &fixture()),
        LOADER,
        ("Data/Skyrim.esm", b"made up"),
        ("Data/Loose.dll", b"made up"),
        ("Data/SKSE/Plugins/Replaced.dll", b"made up"),
        ("Data/SKSE/Plugins/Broken.dll", b"made up"),
    ]);
    let mut old = new_dll(5, 0, &[]);
    old[68] = 0x4C;
    old[69] = 1;
    world.add(
        "Unfit",
        &[
            ("Old.esp", &plugin(43, 1.7)),
            ("old.bsa", b"BSA\0\x68\0\0\0"),
            ("Old - Textures.bsa", b""),
            ("Alone.bsa", b"BSA\0\x69\0\0\0"),
            ("SKSE/Plugins/replaced.dll", &new_dll(6, 0, &[])),
            ("SKSE/Plugins/Unaided.dll", &new_dll(5, 0, &[])),
            ("SKSE/Plugins/Bits32.dll", &old),
            ("SKSE/Plugins/Query.dll", &old_dll()),
            ("SKSE/Plugins/Structures.dll", &new_dll(2, 0, &[])),
            ("Meshes/Strips.nif", &mesh(&["NiNode", "NiTriStrips"])),
        ],
    );
    let list = |code, files: &[&str]| (code, files.iter().map(|f| f.to_string()).collect());
    let expected: [(_, Vec<_>); 8] = [
        list("address_library", &["Unaided.dll"]),
        list("skse_version", &["Query.dll", "Structures.dll"]),
        list("skse_32_bit", &["Bits32.dll"]),
        list("skse_damaged", &["Broken.dll"]),
        list("plugin_old", &["Old.esp"]),
        list("archive_format", &["Old - Textures.bsa", "old.bsa"]),
        list("archive_unused", &["Alone.bsa"]),
        list("mesh_strips", &["Meshes/Strips.nif"]),
    ];
    assert_eq!(found(&mut world), expected);

    // Skyrim itself starts, but not through this SKSE.
    let target = Some(world.target());
    assert!(world.store.game_path(target.clone(), false, true).is_ok());
    let failure = world.store.game_path(target, true, false).unwrap_err();
    assert_eq!(failure.code, "LAUNCH_BLOCKED");
    assert_eq!(failure.message, "Skyrim was not started. SKSE: The one in the game folder is incomplete or for another version. Get SKSE for Skyrim 1.6.1170 from skse.silverlock.org, which has the file skse64_1_6_1170.dll.");

    let root = world.dir.path().join("Skyrim Special Edition");
    fs::remove_file(root.join("skse64_loader.exe")).unwrap();
    let codes: Vec<_> = found(&mut world)
        .into_iter()
        .map(|(code, _)| code)
        .collect();
    assert_eq!(codes[..3], ["skse_missing", "skse_32_bit", "skse_damaged"]);
}

#[test]
fn older_games_need_help_with_newer_files() {
    let mut world = World::new();
    let mut exe = fixture();
    exe[688..696].copy_from_slice(&[5, 0, 1, 0, 0, 0, 97, 0]);
    let two_ways = dll(&[
        ("SKSEPlugin_Load", b"code"),
        ("SKSEPlugin_Query", b"code"),
        ("SKSEPlugin_Version", &data(5, 0, &[])),
    ]);
    let game: [(&str, &[u8]); 7] = [
        ("SkyrimSE.exe", &exe),
        LOADER,
        ("skse64_1_5_97.dll", b"made up"),
        ("Data/Skyrim.esm", b"made up"),
        ("Data/SKSE/Plugins/Two Ways.dll", &two_ways),
        ("Data/SKSE/Plugins/Query.dll", &old_dll()),
        ("Data/SKSE/Plugins/New.dll", &new_dll(5, 0, &[])),
    ];
    world.choose_game(&game);
    world.add("Scripts of SKSE", &scripts(&SCRIPTS));
    let files: [(&str, &[u8]); 2] = [
        ("New.esp", &plugin(44, 1.71)),
        ("Usual.esp", &plugin(44, 1.7)),
    ];
    world.add("Mod", &files);
    let one = |code, file: &str| (code, vec![file.to_string()]);
    let refused = one("skse_version", "New.dll");
    let expected = [
        one("plugin_newer", "New.esp"),
        one("address_library", "Two Ways.dll"),
        refused.clone(),
    ];
    assert_eq!(found(&mut world), expected);

    world.choose_game(&[
        ("Data/SKSE/Plugins/version-1-5-97-0.bin", b"made up"),
        ("Data/SKSE/Plugins/BackportedESLSupport.dll", &old_dll()),
        ("SkyrimSE.exe", &exe),
    ]);
    assert_eq!(found(&mut world), [refused]);
}

#[test]
fn follows_the_rules_of_each_skse() {
    use Verdict::*;
    let (aged, ae, structs, now, latest) = (
        (1, 5, 97),
        (1, 6, 353),
        (1, 6, 640),
        (1, 6, 1170),
        (1, 7, 104),
    );
    let ask = |game, library, built, data: Option<PluginData>| {
        verdict(game, library, true, built, data.as_ref())
    };
    let judge = |game, ways, more, versions: &[u32]| {
        ask(game, true, 1_600_000_000, Some(data(ways, more, versions)))
    };
    // Plugins for 1.5.97 decide by themselves, and later ones have no use for them.
    assert_eq!(ask(aged, false, 0, None), Loads);
    assert_eq!(ask((1, 6, 317), false, 0, None), Loads);
    assert_eq!(ask(ae, true, 0, None), Refused);
    assert_eq!(ask(now, true, 0, None), Refused);
    assert_eq!(
        verdict(aged, true, false, 0, Some(&data(5, 0, &[]))),
        Refused
    );
    // The Address Library.
    for game in [aged, ae, structs, now, latest] {
        let ways = if game == ae { 1 } else { 5 };
        assert_eq!(ask(game, false, 0, Some(data(ways, 2, &[]))), NeedsLibrary);
        assert_eq!(judge(game, ways, 2, &[]), Loads);
    }
    // Structures.
    assert_eq!(judge(ae, 2, 0, &[]), Loads);
    assert_eq!(judge(ae, 6, 0, &[]), Refused);
    assert_eq!(judge(now, 2, 0, &[]), Refused);
    assert_eq!(judge(now, 2, 1, &[]), Loads);
    assert_eq!(judge(now, 8, 0, &[0x0106_4920]), Refused);
    // The list ends at the first zero. The last four bits are the store.
    assert_eq!(judge(now, 0, 0, &[0x0106_2800, 0x0106_4921]), Loads);
    assert_eq!(judge(now, 0, 0, &[0x0106_2800, 0, 0x0106_4920]), Refused);
    assert_eq!(judge(now, 4, 0, &[]), Refused);
    assert_eq!(judge(now, 0, 0, &[0x0106_4920; 16]), Loads);
    // The new Address Library: unless it says so, the plugin must be from after the change.
    assert_eq!(judge(now, 5, 0, &[]), Loads);
    assert_eq!(judge(latest, 5, 0, &[]), Refused);
    assert_eq!(judge(latest, 5, 0, &[0x0107_0680]), Loads);
    assert_eq!(
        ask(latest, true, 1_760_000_000, Some(data(5, 0, &[]))),
        Loads
    );
    // Neither a version nor a name.
    for at in [0, 8] {
        let mut broken = data(5, 0, &[]);
        broken[at] = 0;
        assert_eq!(ask(now, true, 0, Some(broken)), Refused);
    }
}

#[test]
fn any_change_to_a_file_is_harmless() {
    fn harm(sample: &[u8], look: impl Fn(&[u8])) {
        for length in 0..sample.len() {
            look(&sample[..length]);
        }
        let mut changed = sample.to_vec();
        for at in 0..sample.len() {
            for value in [0, 1, 0x7F, 0x80, 0xFF, sample[at] ^ 1] {
                changed[at] = value;
                look(&changed);
            }
            changed[at] = sample[at];
        }
    }
    let sample = new_dll(5, 0, &[]);
    let read = |bytes: &[u8]| examine(&mut Cursor::new(bytes));
    assert!(matches!(read(&sample), Dll::Plugin { data: Some(_), .. }));
    assert!(matches!(read(&sample[..sample.len() - 1]), Dll::Damaged));
    harm(&sample, |bytes| {
        read(bytes);
    });
    harm(&mesh(&["NiNode", "NiTriStrips"]), |bytes| {
        has_strips(bytes);
    });
    harm(b"BSA\0\x69\0\0\0", |bytes| {
        assert!(!is_readable_archive(bytes) || bytes == b"BSA\0\x69\0\0\0");
    });
}

#[test]
fn says_which_mods_another_version_would_not_load() {
    let mut world = World::new();
    world.choose_game(&[
        ("SkyrimSE.exe", &fixture()),
        ("Data/Skyrim.esm", b"made up"),
    ]);
    world.add("Library", &[(LIBRARY, b"made up")]);
    let new = world.add("New", &[("SKSE/Plugins/New.dll", &new_dll(5, 0, &[]))]);
    let old = world.add("Old", &[("SKSE/Plugins/Old.dll", &old_dll())]);
    let light = world.add("Light", &[("Light.esp", &plugin(44, 1.71))]);
    let loader = [
        ("Root/skse64_loader.exe", &b"made up"[..]),
        ("Root/skse64_1_6_1170.dll", b"made up"),
    ];
    let skse = world.add("SKSE", &loader);
    world.add("Off", &[("SKSE/Plugins/Off.dll", &old_dll())]);
    world.rows.last_mut().unwrap().enabled = false;
    world.save();
    let mut fit = |version: &str| {
        let fit = world.store.check_version(world.target(), version)?;
        Ok::<_, crate::Failure>((fit.mods, fit.unaided))
    };
    let sorted = |ids: [&String; 3]| {
        let mut ids = ids.map(String::clone).to_vec();
        ids.sort();
        ids
    };
    assert_eq!(fit("1.6.1170").unwrap(), (vec![old.clone()], vec![]));
    let expected = (sorted([&old, &light, &skse]), vec![new.clone()]);
    assert_eq!(fit("1.6.640").unwrap(), expected);
    let expected = (sorted([&new, &light, &skse]), vec![]);
    assert_eq!(fit("1.5.97").unwrap(), expected);
    assert_eq!(fit("newest").unwrap_err().code, "INVALID_VERSION");
}
