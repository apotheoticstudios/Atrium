//! Every plugin here is made up and holds little more than the record that Atrium reads.
use super::*;
use crate::{launcher::LaunchAction, profile_data::Group, Action, Metadata, Row};
use serde_json::json;
use std::{io::Write, path::PathBuf};
use tempfile::{tempdir, TempDir};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

const MASTER: u32 = 0x1;
const LIGHT: u32 = 0x200;

fn field(kind: &str, value: &[u8]) -> Vec<u8> {
    let length = u16::try_from(value.len()).unwrap().to_le_bytes();
    [kind.as_bytes(), &length, value].concat()
}

fn record(flags: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    let fields = fields.concat();
    let mut bytes = b"TES4".to_vec();
    for number in [fields.len() as u32, flags, 0, 0, 44] {
        bytes.extend(number.to_le_bytes());
    }
    bytes.extend(fields);
    bytes
}

pub(crate) fn plugin(flags: u32, masters: &[&str]) -> Vec<u8> {
    let mut fields = vec![field("HEDR", &[0; 12]), field("CNAM", b"Nobody\0")];
    for master in masters {
        fields.push(field("MAST", &encode(&format!("{master}\0"))));
        fields.push(field("DATA", &[0; 8]));
    }
    record(flags, &fields)
}

fn masters(bytes: &[u8]) -> Vec<String> {
    let masters = header(bytes).unwrap().masters;
    masters.into_iter().map(|(name, _)| name).collect()
}

pub(crate) fn on(name: &str) -> Line {
    let name = name.to_owned();
    Line {
        name,
        enabled: true,
    }
}
pub(crate) fn off(name: &str) -> Line {
    Line {
        enabled: false,
        ..on(name)
    }
}

fn found(source: Option<&str>, name: &str, flags: u32, masters: &[&str]) -> Found {
    Found {
        key: fold(name),
        name: name.to_owned(),
        variant_id: source.map(str::to_owned),
        header: header(&plugin(flags, masters)[..]),
    }
}
const GAME: Option<&str> = None;
const MOD: Option<&str> = Some("mod");

fn files(found: Vec<Found>) -> Files {
    let first = OFFICIAL.map(fold).into();
    Files { first, found }
}

/// Each plugin with its number, or with a dash while it is off.
fn shown(plugins: &[Plugin]) -> Vec<String> {
    let number = |p: &Plugin| match (&p.index, p.enabled) {
        (Some(index), true) => index.clone(),
        (None, false) => "-".to_owned(),
        (index, enabled) => panic!("{}: {index:?} {enabled}", p.name),
    };
    let row = |p| format!("{} {}", number(p), p.name);
    plugins.iter().map(row).collect()
}

#[test]
fn reads_flags_and_masters_from_the_first_record() {
    let mut bytes = plugin(MASTER | LIGHT, &["Skyrim.esm", "Café – Öl.esp"]);
    bytes.extend(b"GRUP and everything else");
    assert_eq!(header(&bytes[..]).unwrap().flags, MASTER | LIGHT);
    assert_eq!(masters(&bytes), ["Skyrim.esm", "Café – Öl.esp"]);
    assert_eq!(masters(&plugin(0, &[])), [""; 0]);
    let utf8 = field("MAST", "Зима.esp\0".as_bytes());
    assert_eq!(masters(&record(0, &[utf8])), ["Зима.esp"]);

    let list = [&b"ONAM\0\0"[..], &[7; 70_000]].concat();
    let length = field("XXXX", &70_000_u32.to_le_bytes());
    let long = record(0, &[length, list, field("MAST", b"Update.esm\0")]);
    assert_eq!(masters(&long), ["Update.esm"]);
}

#[test]
fn a_damaged_or_foreign_plugin_has_no_header() {
    let whole = plugin(0, &["Skyrim.esm", "Update.esm"]);
    for length in 0..whole.len() {
        assert_eq!(header(&whole[..length]), None, "{length}");
    }
    let mut claims_too_much = whole.clone();
    claims_too_much[4..8].fill(0xFF);
    let morrowind = [&b"TES3"[..], &whole[4..]].concat();
    let many = vec!["Skyrim.esm"; 256];
    let cut = |fields: &[Vec<u8>]| record(0, fields);
    for (what, bytes) in [
        ("length", claims_too_much),
        ("other game", morrowind),
        ("256 masters", plugin(0, &many)),
        ("path", plugin(0, &["../Skyrim.esm"])),
        ("not a plugin", plugin(0, &["Skyrim.txt"])),
        ("no name", plugin(0, &[""])),
        ("half a field", cut(&[b"MAST".to_vec()])),
        ("field too long", cut(&[b"MAST\xFF\0A.esm".to_vec()])),
        ("odd length", cut(&[field("XXXX", b"abc")])),
    ] {
        assert_eq!(header(&bytes[..]), None, "{what}");
    }
    assert_eq!(masters(&plugin(0, &many[1..])).len(), 255);
}

#[test]
fn a_list_reads_back_as_it_was_written() {
    assert_eq!(encode("é € Ÿ"), *b"\xE9 \x80 \x9F");
    // Windows-1252 does not have the letters of the first name. The next two would come back as
    // é and as a Chinese character.
    for name in [
        "Зима.esp",
        "CafÃ©.esp",
        "é€Ÿ.esp",
        "Café.esp",
        "#1.esp",
        " Space.esm",
    ] {
        for line in [on(name), off(name)] {
            let star = if line.enabled { "*" } else { "" };
            let text = encode(&format!("{star}{name}\r\n*Other.esp\r\n"));
            assert_eq!(parse(&text), [line, on("Other.esp")]);
        }
    }
    let text =
        "\u{FEFF}# Used by Skyrim.\n*A.esp\nB.ESM  \n*a.ESP\n\nnotes.txt\n*sub/C.esp\n*D.esl";
    assert_eq!(
        parse(text.as_bytes()),
        [on("A.esp"), off("B.ESM"), on("D.esl")]
    );
}

#[test]
fn masters_load_first_and_new_plugins_last() {
    let files = files(vec![
        found(GAME, "Loose.esp", 0, &[]),
        found(GAME, "skyrim.ESM", MASTER, &[]),
        found(GAME, "Update.esm", MASTER, &["Skyrim.esm"]),
        found(MOD, "Zebra.esp", 0, &["Skyrim.esm"]),
        found(MOD, "Apple.esp", 0, &[]),
        found(MOD, "Light.esl", 0, &[]),
        found(MOD, "Small.esp", LIGHT, &[]),
        found(MOD, "Flagged.esp", MASTER, &["Helper.esp"]),
        found(MOD, "Helper.esp", 0, &[]),
        found(MOD, "Patch.esp", 0, &["Zebra.esp", "LIGHT.esl"]),
    ]);
    let new = [
        "00 skyrim.ESM",
        "01 Update.esm",
        "FE:000 Light.esl",
        // Not a master itself, but a master needs it.
        "02 Helper.esp",
        "03 Flagged.esp",
        "- Loose.esp",
        "04 Zebra.esp",
        "05 Apple.esp",
        "FE:001 Small.esp",
        "06 Patch.esp",
    ];
    assert_eq!(shown(&arrange(&files, &[])), new);

    let saved = ["Gone.esp", "Update.esm", "patch.esp", "Apple.esp"].map(on);
    let lines = [&saved[..], &[off("Small.esp"), off("Skyrim.esm")]].concat();
    let plugins = arrange(&files, &lines);
    let order = [
        "00 skyrim.ESM",
        "01 Update.esm",
        "FE:000 Light.esl",
        "02 Helper.esp",
        "03 Flagged.esp",
        "04 Zebra.esp",
        "05 Patch.esp",
        "06 Apple.esp",
        "- Small.esp",
        "- Loose.esp",
    ];
    assert_eq!(shown(&plugins), order);
    let patch = &plugins[6];
    assert_eq!(patch.masters, ["Zebra.esp", "Light.esl"]);
    assert!(!patch.master && !patch.light && !patch.fixed);
    let flags = |p: &Plugin| (p.master, p.light, p.fixed);
    assert_eq!(flags(&plugins[0]), (true, false, true));
    assert_eq!(flags(&plugins[2]), (true, true, false));
    assert_eq!(flags(&plugins[8]), (false, true, false));
}

#[test]
fn whatever_a_plugin_needs_is_on() {
    let files = files(vec![
        found(MOD, "Patch.esp", 0, &["A.esp"]),
        found(MOD, "A.esp", 0, &["B.esp"]),
        // These two need each other, which no real mod should do.
        found(MOD, "B.esp", 0, &["A.esp", "C.esp"]),
        found(GAME, "C.esp", 0, &[]),
        found(GAME, "D.esp", 0, &["C.esp"]),
    ]);
    let lines = ["A.esp", "B.esp", "C.esp", "D.esp"].map(off);
    let all = [
        "00 C.esp",
        "01 B.esp",
        "02 A.esp",
        "- D.esp",
        "03 Patch.esp",
    ];
    assert_eq!(shown(&arrange(&files, &lines)), all);
    let none = [&lines[..], &[off("Patch.esp")]].concat();
    assert!(arrange(&files, &none).iter().all(|p| !p.enabled));
}

#[test]
fn a_long_chain_and_a_circle_come_to_an_end() {
    let last = 49_999;
    let mut needs: Vec<_> = (1..=last).map(|next| vec![next]).collect();
    needs.push(vec![]);
    let backwards: Vec<_> = (0..=last).rev().collect();
    assert_eq!(masters_first(&needs), backwards);
    needs[last] = vec![0, last];
    assert_eq!(masters_first(&needs), backwards);
}

#[test]
fn missing_masters_and_unusable_plugins_are_problems_only_while_they_matter() {
    let mut broken = found(MOD, "Broken.esp", 0, &[]);
    broken.header = None;
    let files = files(vec![
        broken,
        found(MOD, "One.esp", 0, &["Gone.esm", "Lost.esp"]),
        found(MOD, "Two.esp", 0, &["GONE.esm"]),
    ]);
    let plugins = arrange(&files, &[]);
    assert_eq!(plugins[1].missing, ["Gone.esm", "Lost.esp"]);
    let problems = problems(&plugins);
    let names: Vec<_> = problems.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Gone.esm", "Lost.esp", "Broken.esp"]);
    assert!(problems[0].1.contains("One.esp and 1 more need it"));
    assert!(problems[1].1.contains("One.esp needs it"));
    assert_eq!(problems[2].1, UNREADABLE);

    let lines = ["Broken.esp", "One.esp", "Two.esp"].map(off);
    let plugins = arrange(&files, &lines);
    assert_eq!(super::problems(&plugins), []);
    assert_eq!(plugins[0].problem, Some(UNREADABLE));
}

#[test]
fn plugins_beyond_the_limits_of_skyrim_have_no_number() {
    let many = |count, flags| {
        let name = |n| format!("{n:04}.esp");
        (0..count).map(move |n| found(MOD, &name(n), flags, &[]))
    };
    for (most, flags, last) in [(MOST, 0, "FD"), (MOST_LIGHT, LIGHT, "FE:FFF")] {
        let plugins = arrange(&files(many(most + 1, flags).collect()), &[]);
        assert_eq!(plugins[most - 1].index.as_deref(), Some(last));
        assert_eq!(plugins[most].index, None);
        let unusable: Vec<_> = plugins.iter().filter_map(|p| p.problem).collect();
        assert_eq!(unusable, [OVER_LIMIT]);
        assert_eq!(
            arrange(&files(many(most, flags).collect()), &[])[0].problem,
            None
        );
    }
}

#[test]
fn lines_of_plugins_that_are_gone_stay_behind_their_neighbours() {
    let old = ["First.esp", "A.esp", "X.esp", "Y.esp", "B.esp", "Z.esp"].map(on);
    let new = ["b.esp", "C.esp", "a.esp"].map(off);
    let all = with_rest(new.into(), old.into(), Line::key);
    let names: Vec<_> = all.iter().map(|line| line.name.as_str()).collect();
    let expected = [
        "First.esp",
        "b.esp",
        "Z.esp",
        "C.esp",
        "a.esp",
        "X.esp",
        "Y.esp",
    ];
    assert_eq!(names, expected);
    assert_eq!(all.iter().filter(|line| line.enabled).count(), 4);
}

/// A library with one profile and, if asked for, a made-up copy of the game.
pub(crate) struct World {
    pub dir: TempDir,
    pub store: Store,
    pub rows: Vec<Row>,
    target: Target,
}
impl World {
    pub fn new() -> Self {
        let dir = tempdir().unwrap();
        Self {
            store: Store::open(&dir.path().join("local.db")).unwrap(),
            dir,
            rows: Vec::new(),
            target: Target {
                id: "default".into(),
                revision: 1,
            },
        }
    }
    fn list(&self, id: &str) -> PathBuf {
        let list = format!("local.library/profiles/{id}/plugins/plugins.txt");
        self.dir.path().join(list)
    }
    pub fn target(&self) -> Target {
        Target {
            id: self.target.id.clone(),
            revision: self.target.revision,
        }
    }
    /// Writes a ZIP. A name with a slash at its end makes a folder.
    pub fn zip(&self, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let path = self.dir.path().join(format!("{name}.zip"));
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for (path, bytes) in files {
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            if path.ends_with('/') {
                zip.add_directory(*path, options).unwrap();
                continue;
            }
            zip.start_file(*path, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        path
    }
    pub fn details(name: &str, version: &str) -> Metadata {
        Metadata {
            name: name.into(),
            version: version.into(),
            author: String::new(),
            category: String::new(),
        }
    }
    /// Imports a mod and puts it above the others. Returns its ID.
    pub fn add(&mut self, name: &str, files: &[(&str, &[u8])]) -> String {
        let path = self.zip(name, files);
        let details = Self::details(name, "1");
        let added = self.store.import_zip(&path, details, |_| true).unwrap();
        self.rows.push(Row {
            variant_id: added.variant_id.clone(),
            enabled: true,
        });
        self.save();
        added.variant_id
    }
    pub fn save(&mut self) {
        let action = Action::Save {
            target: self.target(),
            rows: self.rows.clone(),
            policy: None,
        };
        self.store.execute(action).unwrap();
        self.target.revision += 1;
    }
    /// For a revision that something else saved.
    pub fn saved(&mut self) {
        self.target.revision += 1;
    }
    pub fn choose_game(&mut self, files: &[(&str, &[u8])]) {
        let root = self.dir.path().join("Skyrim Special Edition");
        fs::create_dir_all(root.join("Data")).unwrap();
        fs::write(root.join("SkyrimSE.exe"), "made up").unwrap();
        for (path, bytes) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let action = LaunchAction::Choose {};
        self.store.launcher(None, action, Some(&root)).unwrap();
    }
    pub fn analysis(&mut self) -> Analysis {
        let request = crate::Inspect {
            target: self.target(),
            draft: None,
        };
        let report = self.store.inspect(request, None).unwrap();
        report.analysis.unwrap()
    }
    pub fn plugins(&mut self, order: Option<Vec<Line>>) -> Result<Vec<Plugin>> {
        let analysis = self.analysis();
        self.store.plugins(&self.target(), &analysis, order)
    }
    fn order(&mut self) -> Vec<String> {
        let mut rows = shown(&self.plugins(None).unwrap());
        rows.retain(|row| !OFFICIAL.iter().any(|name| row.ends_with(name)));
        rows
    }
    /// Label, level and detail of the checks before a launch.
    fn checks(&mut self) -> Vec<(String, &'static str, String)> {
        let target = Some(self.target());
        let state = self.store.launcher(target, LaunchAction::Check {}, None);
        let checks = state.unwrap().checks.into_iter();
        checks.map(|c| (c.label, c.level, c.detail)).collect()
    }
}

#[test]
fn an_order_lasts_through_changes_to_the_mods_and_a_restart() {
    let mut world = World::new();
    let gone = plugin(0, &["Gone.esm"]);
    let base = plugin(0, &["Skyrim.esm"]);
    world.add("Low", &[("Data/Shared.esp", &gone), ("Low.esp", &base)]);
    let high = world.add("High", &[("shared.ESP", &base), ("High.esp", &base)]);
    world.add(
        "Files",
        &[("meshes/Deep.esp", &base), ("Read me.txt", b"Hi")],
    );
    let plugins = world.plugins(None).unwrap();
    // The file of the mod that wins decides, and new plugins follow the order of the mods.
    assert_eq!(
        world.order(),
        ["05 Low.esp", "06 High.esp", "07 shared.ESP"]
    );
    let shared = &plugins[7];
    assert_eq!(shared.variant_id.as_deref(), Some(high.as_str()));
    assert_eq!(shared.missing, [""; 0]);
    assert!(!world.list("default").exists());

    let order = vec![
        on("shared.ESP"),
        off("High.esp"),
        on("Low.esp"),
        on("Skyrim.esm"),
    ];
    let saved = world.plugins(Some(order)).unwrap();
    let text = "*shared.ESP\r\nHigh.esp\r\n*Low.esp\r\n";
    assert_eq!(fs::read_to_string(world.list("default")).unwrap(), text);
    assert_eq!(world.plugins(None).unwrap(), saved);

    // While the mod is off, Skyrim does not find its plugins. Then they are back as they were.
    world.rows[1].enabled = false;
    world.save();
    assert_eq!(world.order(), ["05 Shared.esp", "- High.esp", "06 Low.esp"]);
    let order = vec![on("Low.esp"), on("Shared.esp")];
    world.plugins(Some(order)).unwrap();
    world.rows[1].enabled = true;
    world.save();
    world.store = Store::open(&world.dir.path().join("local.db")).unwrap();
    assert_eq!(world.order(), ["05 Low.esp", "06 shared.ESP", "- High.esp"]);
}

#[test]
fn plugins_of_a_disabled_mod_are_only_shown() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", b"made up")]);
    let master = plugin(MASTER, &["Skyrim.esm"]);
    let base = plugin(0, &["Skyrim.esm"]);
    let needs = plugin(0, &["Base.esm"]);
    world.add("First", &[("First.esp", &base)]);
    let off_id = world.add(
        "Middle",
        &[
            ("Base.esm", &master),
            ("Data/Middle.esp", &base),
            ("Bad.esp", b"made up"),
            ("sub/Deep.esp", &base),
        ],
    );
    world.add("Last", &[("Last.esp", &needs)]);
    let all_on = [
        "01 Base.esm",
        "02 First.esp",
        "03 Bad.esp",
        "04 Middle.esp",
        "05 Last.esp",
    ];
    assert_eq!(world.order(), all_on);

    world.rows[1].enabled = false;
    world.save();
    let shown_off = [
        "- Base.esm",
        "01 First.esp",
        "- Bad.esp",
        "- Middle.esp",
        "02 Last.esp",
    ];
    assert_eq!(world.order(), shown_off);
    let plugins = world.plugins(None).unwrap();
    let own: Vec<_> = plugins.iter().filter(|p| p.mod_off).collect();
    assert_eq!(own.len(), 3);
    for plugin in own {
        assert_eq!(plugin.variant_id.as_ref(), Some(&off_id));
        assert!(plugin.problem.is_none() && plugin.missing.is_empty());
    }
    // It does not count as there for the plugin that needs it, nor as broken for the launch.
    let last = plugins.iter().find(|p| p.name == "Last.esp").unwrap();
    assert_eq!(last.missing, ["Base.esm"]);
    let blocked: Vec<_> = world.checks();
    let blocked = blocked.iter().filter(|(_, level, _)| *level == "blocked");
    let blocked: Vec<_> = blocked.map(|(label, ..)| label.as_str()).collect();
    assert!(blocked.contains(&"Base.esm") && !blocked.contains(&"Bad.esp"));

    // Saving another change neither turns them off for good nor moves them.
    world
        .plugins(Some(vec![off("First.esp"), on("Last.esp")]))
        .unwrap();
    let mut expected = shown_off;
    (expected[1], expected[4]) = ("- First.esp", "01 Last.esp");
    assert_eq!(world.order(), expected);
    // Even a page that sends them cannot turn them off.
    let lines = world.plugins(None).unwrap();
    let lines = lines.iter().map(|p| Line {
        name: p.name.clone(),
        enabled: p.enabled,
    });
    world.plugins(Some(lines.collect())).unwrap();
    world.rows[1].enabled = true;
    world.save();
    assert_eq!(
        world.order(),
        [
            "01 Base.esm",
            "- First.esp",
            "02 Bad.esp",
            "03 Middle.esp",
            "04 Last.esp"
        ]
    );

    // An enabled mod with the same file is the one that counts, and a removed mod is gone.
    world.rows[1].enabled = false;
    world.add("Other", &[("middle.esp", &base)]);
    let plugins = world.plugins(None).unwrap();
    let same: Vec<_> = plugins
        .iter()
        .filter(|p| p.name.eq_ignore_ascii_case("middle.esp"))
        .collect();
    assert!(same.len() == 1 && !same[0].mod_off && same[0].enabled);
    world.rows.remove(1);
    world.save();
    let plugins = world.plugins(None).unwrap();
    assert!(!plugins.iter().any(|p| p.mod_off || p.name == "Base.esm"));
}

#[test]
fn a_clone_starts_with_the_order_and_then_keeps_its_own() {
    let mut world = World::new();
    let any = plugin(0, &[]);
    world.add("Two", &[("A.esp", &any), ("B.esp", &any)]);
    world
        .plugins(Some(vec![on("B.esp"), off("A.esp")]))
        .unwrap();
    let clone = |world: &mut World| {
        let source = serde_json::from_value(json!({"id": "default", "revision": 2})).unwrap();
        let name = "Copy".to_owned();
        let source = Some(source);
        world.store.execute(Action::Create { name, source })
    };
    let id = clone(&mut world).unwrap().selected_id.unwrap();
    let first = std::mem::replace(&mut world.target, Target { id, revision: 1 });
    assert_eq!(world.order(), ["05 B.esp", "- A.esp"]);
    world.plugins(Some(vec![on("A.esp"), on("B.esp")])).unwrap();
    assert_eq!(world.order(), ["05 A.esp", "06 B.esp"]);
    world.target = first;
    assert_eq!(world.order(), ["05 B.esp", "- A.esp"]);

    // Rather no clone than one that silently lost its order.
    fs::remove_file(world.list("default")).unwrap();
    fs::create_dir(world.list("default")).unwrap();
    assert!(clone(&mut world).is_err());
    assert_eq!(world.store.execute(Action::Load).unwrap().profiles.len(), 2);
}

#[test]
fn an_imported_list_counts_right_away_and_keeps_its_name() {
    let mut world = World::new();
    let any = plugin(0, &[]);
    world.add("Two", &[("A.esp", &any), ("Café.esp", &any)]);
    let picked = world.dir.path().join("picked");
    fs::create_dir(&picked).unwrap();
    fs::write(
        picked.join("Plugins.txt"),
        b"# Comment\r\n*Caf\xE9.esp\r\nA.esp\r\n",
    )
    .unwrap();
    let import = LaunchAction::Import {
        group: Group::Plugins,
    };
    let target = Some(world.target());
    world.store.launcher(target, import, Some(&picked)).unwrap();
    assert_eq!(world.order(), ["05 Café.esp", "- A.esp"]);
    world
        .plugins(Some(vec![on("A.esp"), on("Café.esp")]))
        .unwrap();
    let folder = world.list("default").parent().unwrap().to_owned();
    let names: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["Plugins.txt"]);
    let text = fs::read(folder.join("Plugins.txt")).unwrap();
    assert_eq!(text, b"*A.esp\r\n*Caf\xE9.esp\r\n");
    let staging = world.dir.path().join("local.library/staging");
    assert_eq!(fs::read_dir(staging).unwrap().count(), 0);
}

#[test]
fn an_order_that_makes_no_sense_changes_nothing() {
    let mut world = World::new();
    world.add("One", &[("A.esp", &plugin(0, &[]))]);
    world.plugins(Some(vec![off("A.esp")])).unwrap();
    for order in [
        vec![on("A.esp"), on("a.ESP")],
        vec![on("A.esp"), on("notes.txt")],
        vec![on("../A.esp")],
        vec![on("A.esp\r\n*B.esp")],
        vec![on("")],
    ] {
        assert_eq!(
            world.plugins(Some(order)).unwrap_err().code,
            "INVALID_ORDER"
        );
    }
    let analysis = world.store.inspect(
        crate::Inspect {
            target: world.target(),
            draft: None,
        },
        None,
    );
    let analysis = analysis.unwrap().analysis.unwrap();
    world.target.revision = 1;
    let order = Some(vec![on("A.esp")]);
    let stale = world.store.plugins(&world.target, &analysis, order);
    assert_eq!(stale.unwrap_err().code, "STALE_PROFILE");
    assert_eq!(fs::read(world.list("default")).unwrap(), b"A.esp\r\n");
}

#[test]
fn plugins_of_the_game_folder_count_too() {
    let mut world = World::new();
    let any = plugin(0, &[]);
    let fish = plugin(MASTER | LIGHT, &["Skyrim.esm"]);
    world.choose_game(&[
        // Steam repairs the files of the game, so that Atrium need not judge them.
        ("Data/Skyrim.esm", b"made up"),
        ("Data/Update.esm", &plugin(MASTER, &["Skyrim.esm"])),
        ("Data/ccFish.esm", &fish),
        ("Data/Loose.esp", &any),
        ("Data/Needed.esp", &any),
        ("Data/Broken.esp", b"made up"),
        ("Data/Textures.bsa", b"made up"),
        ("Skyrim.ccc", b"ccGone.esl\r\nccFish.esm\r\n"),
    ]);
    world.add(
        "Patch",
        &[("Patch.esp", &plugin(0, &["Needed.esp", "ccFish.esm"]))],
    );
    let plugins = world.plugins(None).unwrap();
    let expected = [
        "00 Skyrim.esm",
        "01 Update.esm",
        "FE:000 ccFish.esm",
        "- Broken.esp",
        "- Loose.esp",
        "02 Needed.esp",
        "03 Patch.esp",
    ];
    assert_eq!(shown(&plugins), expected);
    assert!(plugins[2].fixed && plugins[2].problem.is_none());
    assert_eq!(plugins[3].problem, Some(UNREADABLE));

    // A mod can bring a repaired copy of a file that always loads first.
    let update = world.add("Clean", &[("update.esm", &plugin(MASTER, &["Skyrim.esm"]))]);
    let plugins = world.plugins(None).unwrap();
    assert_eq!(shown(&plugins)[1], "01 update.esm");
    assert_eq!(plugins[1].variant_id, Some(update));
    assert!(plugins[1].fixed);
}

#[test]
fn a_missing_master_blocks_the_launch_check() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", b"made up")]);
    world.add("Files", &[("textures/a.dds", b"A")]);
    let is_about_plugins = |(label, ..): &(String, &str, String)| label == "Plugins";
    assert!(!world.checks().iter().any(is_about_plugins));

    let needs = plugin(LIGHT, &["Skyrim.esm", "Gone.esm"]);
    world.add("Patch", &[("Patch.esp", &needs)]);
    let checks = world.checks();
    let gone = checks
        .iter()
        .find(|(label, ..)| label == "Gone.esm")
        .unwrap();
    assert_eq!(gone.1, "blocked");
    assert!(gone.2.contains("Patch.esp needs it"), "{}", gone.2);
    assert!(!checks.iter().any(is_about_plugins));
    let target = Some(world.target());
    let state = world
        .store
        .launcher(target, LaunchAction::Check {}, None)
        .unwrap();
    let blocked = state.checks.iter().filter(|c| c.level == "blocked").count();
    assert_eq!(state.blockers, blocked);

    world.add("Master", &[("gone.ESM", &plugin(MASTER, &["Skyrim.esm"]))]);
    let checks = world.checks();
    let plugins = checks.into_iter().find(is_about_plugins).unwrap();
    assert_eq!(plugins.1, "ok");
    assert!(
        plugins.2.starts_with("3 are active, 1 of them light."),
        "{}",
        plugins.2
    );
}

#[test]
fn the_page_gets_these_names() {
    let files = files(vec![found(MOD, "A.esp", LIGHT, &["Skyrim.esm"])]);
    let expected = json!([{
        "name": "A.esp",
        "enabled": true,
        "index": "FE:000",
        "master": false,
        "light": true,
        "fixed": false,
        "masters": ["Skyrim.esm"],
        "missing": ["Skyrim.esm"],
        "variantId": "mod",
        "problem": null,
        "modOff": false
    }]);
    assert_eq!(
        serde_json::to_value(arrange(&files, &[])).unwrap(),
        expected
    );
    let line = json!({"name": "A.esp", "enabled": false});
    assert_eq!(serde_json::from_value::<Line>(line).unwrap(), off("A.esp"));
}
