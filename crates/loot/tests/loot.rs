//! Every plugin, archive and rule here is made up.
use atrium_loot::{rules, update, Change, Collected, Group, Loot, Message, Report};
use atrium_storage::{
    collections::Place,
    launcher::LaunchAction,
    plugins::{Line, Plugin},
    preview::Analysis,
    Action, Failure, Inspect, Metadata, Policy, Row, Store, Target,
};
use serde_json::{from_value, json, Value};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};
use tempfile::{tempdir, TempDir};
use zip::{write::SimpleFileOptions, ZipWriter};

const MASTER: u32 = 0x1;
const LIGHT: u32 = 0x200;

fn field(kind: &str, value: &[u8]) -> Vec<u8> {
    let length = u16::try_from(value.len()).unwrap().to_le_bytes();
    [kind.as_bytes(), &length, value].concat()
}
fn record(kind: &str, flags: u32, id: u32, fields: &[u8]) -> Vec<u8> {
    let mut bytes = kind.as_bytes().to_vec();
    for number in [fields.len() as u32, flags, id, 0, 44] {
        bytes.extend(number.to_le_bytes());
    }
    [&bytes, fields].concat()
}
/// A plugin with one item for each form ID.
fn plugin(flags: u32, version: f32, masters: &[&str], ids: &[u32]) -> Vec<u8> {
    let count = ids.len() as u32 + 1;
    let start = [version.to_le_bytes(), count.to_le_bytes(), [0, 8, 0, 0]].concat();
    let mut fields = [field("HEDR", &start), field("CNAM", b"Nobody\0")].concat();
    for master in masters {
        fields.extend(field("MAST", format!("{master}\0").as_bytes()));
        fields.extend(field("DATA", &[0; 8]));
    }
    let mut bytes = record("TES4", flags, 0, &fields);
    if !ids.is_empty() {
        let items = ids
            .iter()
            .map(|id| record("MISC", 0, *id, &field("EDID", b"abc\0")));
        let items: Vec<u8> = items.flatten().collect();
        bytes.extend(b"GRUP");
        bytes.extend((items.len() as u32 + 24).to_le_bytes());
        bytes.extend(b"MISC\0\0\0\0\0\0\0\0\0\0\0\0");
        bytes.extend(items);
    }
    bytes
}
fn esp(masters: &[&str]) -> Vec<u8> {
    plugin(0, 1.7, masters, &[(masters.len() as u32) << 24 | 0x800])
}

/// The least that Windows takes for a program with a version.
fn program(version: [u16; 4]) -> Vec<u8> {
    fn numbers(numbers: &[u32]) -> Vec<u8> {
        numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
    }
    fn text(text: &str) -> Vec<u8> {
        let text = text.encode_utf16().chain([0]);
        text.flat_map(u16::to_le_bytes).collect()
    }
    fn block(value: usize, kind: u8, key: &str, body: &[u8]) -> Vec<u8> {
        let mut start = [vec![0, 0, value as u8, 0, kind, 0], text(key)].concat();
        start.resize(start.len().next_multiple_of(4), 0);
        let mut all = [&start, body].concat();
        let length = all.len() as u16;
        all[..2].copy_from_slice(&length.to_le_bytes());
        all.resize(all.len().next_multiple_of(4), 0);
        all
    }
    let [a, b, c, d] = version.map(u32::from);
    let pair = [a << 16 | b, c << 16 | d];
    let fixed = [&[0xFEEF_04BD, 0x1_0000], &pair[..], &pair, &[0; 7]].concat();
    let shown = text(&format!("{a}.{b}.{c}.{d}"));
    let shown = block(shown.len() / 2, 1, "ProductVersion", &shown);
    let strings = block(0, 1, "StringFileInfo", &block(0, 1, "040904b0", &shown));
    let version = [numbers(&fixed), strings].concat();
    let version = block(52, 0, "VS_VERSION_INFO", &version);
    // The version is in a tree with three levels: kind, name and language.
    let folder = |id, at: u32| numbers(&[0, 0, 0, 1 << 16, id, at]);
    let mut resources = folder(16, 1 << 31 | 24);
    resources.extend(folder(1, 1 << 31 | 48));
    resources.extend(folder(1033, 72));
    resources.extend(numbers(&[0x1058, version.len() as u32, 0, 0]));
    resources.extend(version);
    let size = resources.len() as u32;

    let mut file = b"MZ".to_vec();
    file.resize(60, 0);
    file.extend(numbers(&[
        64,
        0x4550,
        1 << 16 | 0x8664,
        0,
        0,
        0,
        0x22 << 16 | 240,
    ]));
    file.extend(0x20B_u16.to_le_bytes());
    file.resize(88 + 108, 0);
    file.extend(numbers(&[16, 0, 0, 0, 0, 0x1000, size]));
    file.resize(88 + 240, 0);
    file.extend(b".rsrc\0\0\0");
    file.extend(numbers(&[size, 0x1000, size, 0x200, 0, 0, 0, 0]));
    file.resize(0x200, 0);
    [file, resources].concat()
}

/// Everything below a folder, with its content and time.
fn tree(folder: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    let mut all = BTreeMap::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let meta = path.metadata().unwrap();
            let content = if meta.is_dir() {
                folders.push(path.clone());
                Vec::new()
            } else {
                fs::read(&path).unwrap()
            };
            all.insert(path, (content, meta.modified().unwrap()));
        }
    }
    all
}

struct Setup {
    tmp: TempDir,
    store: Store,
    rows: Vec<Row>,
    revision: i64,
}
impl Setup {
    /// A profile without mods, and a game folder with the files that every copy of Skyrim has.
    fn new() -> Self {
        let tmp = tempdir().unwrap();
        let game = tmp.path().join("Skyrim");
        fs::create_dir_all(game.join("Data")).unwrap();
        fs::write(game.join("SkyrimSE.exe"), program([1, 6, 1170, 0])).unwrap();
        fs::write(
            game.join("Data/Skyrim.esm"),
            plugin(MASTER, 1.7, &[], &[0x800]),
        )
        .unwrap();
        for name in [
            "Update.esm",
            "Dawnguard.esm",
            "HearthFires.esm",
            "Dragonborn.esm",
        ] {
            let bytes = plugin(MASTER, 1.7, &["Skyrim.esm"], &[]);
            fs::write(game.join("Data").join(name), bytes).unwrap();
        }
        let mut store = Store::open(&tmp.path().join("local.db")).unwrap();
        store
            .launcher(None, LaunchAction::Choose {}, Some(&game))
            .unwrap();
        Self {
            tmp,
            store,
            rows: Vec::new(),
            revision: 1,
        }
    }
    fn game(&self, path: &str) -> PathBuf {
        self.tmp.path().join("Skyrim").join(path)
    }
    fn library(&self, path: &str) -> PathBuf {
        self.tmp.path().join("local.library").join(path)
    }
    fn target(&self) -> Target {
        Target {
            id: "default".into(),
            revision: self.revision,
        }
    }
    /// Imports a mod and enables it.
    fn add(&mut self, name: &str, files: &[(&str, &[u8])]) {
        let path = self.tmp.path().join(format!("{name}.zip"));
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for (name, content) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap();
        let details = Metadata {
            name: name.into(),
            version: "1".into(),
            category: String::new(),
            author: String::new(),
        };
        let done = self.store.import_zip(&path, details, |_| true).unwrap();
        self.rows.push(Row {
            variant_id: done.variant_id,
            enabled: true,
        });
        let action = Action::Save {
            target: self.target(),
            rows: self.rows.clone(),
            policy: Some(Policy::default()),
        };
        self.store.execute(action).unwrap();
        self.revision += 1;
    }
    /// Uses a collection with these rules, which brings a mod with D.esp.
    fn collect(&mut self, name: &str, rules: Value) -> String {
        let content = json!({
            "info": {"name": name, "author": "Ash", "domainName": "skyrimspecialedition"},
            "mods": [{"name": "Own", "source": {"type": "bundle", "fileExpression": "Own"}}],
            "modRules": [],
            "pluginRules": rules,
        });
        let path = self.tmp.path().join("collection.zip");
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        let content = content.to_string();
        for (name, content) in [
            ("collection.json", content.as_bytes()),
            ("bundled/Own/D.esp", &esp(&[])),
        ] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap();
        let id = self.store.add_collection(&path, None, |_| true).unwrap().id;
        self.store
            .install_collected(&id, 0, None, |_| true)
            .unwrap();
        let target = self.target();
        self.store
            .use_collection(&id, Place::Profile { target })
            .unwrap();
        self.revision += 1;
        id
    }
    fn check(&mut self) -> Analysis {
        let request = Inspect {
            target: self.target(),
            draft: None,
        };
        self.store.inspect(request, None).unwrap().analysis.unwrap()
    }
    fn plugins(&mut self, order: Option<Vec<Line>>) -> Vec<Plugin> {
        let analysis = self.check();
        let target = self.target();
        self.store.plugins(&target, &analysis, order).unwrap()
    }
    fn change(&mut self, change: Option<Change>) -> Result<Report, Failure> {
        let analysis = self.check();
        Loot::open(&self.store, &self.target(), &analysis, change)?.report()
    }
    fn report(&mut self) -> Report {
        self.change(None).unwrap()
    }
    /// Replaces the masterlist. Every list needs more than the default group.
    fn list(&self, rest: &str) {
        let list =
            format!("groups:\n  - name: default\n  - {{name: Late, after: [ default ]}}\n{rest}");
        update(&self.store, list.as_bytes()).unwrap();
    }
}

fn names<'a>(order: impl IntoIterator<Item = &'a Line>) -> Vec<&'a str> {
    let names = order.into_iter().map(|line| line.name.as_str());
    names.skip(5).collect()
}
fn sorted(report: &Report) -> Vec<&str> {
    assert_eq!(report.problem, None);
    names(report.order.as_ref().unwrap())
}
fn about<'a>(report: &'a Report, name: &str) -> &'a atrium_loot::Advice {
    report.plugins.iter().find(|p| p.name == name).unwrap()
}
fn texts(messages: &[Message]) -> Vec<String> {
    let text = |m: &Message| format!("{}: {}", m.level, m.text);
    messages.iter().map(text).collect()
}
fn rule(plugin: &str, group: Option<&str>, after: &[&str]) -> Option<Change> {
    Some(Change::Rule {
        plugin: plugin.into(),
        group: group.map(String::from),
        after: after.iter().map(|name| name.to_string()).collect(),
    })
}

#[test]
fn sorts_by_the_masterlist_without_touching_the_game_or_the_library() {
    let mut s = Setup::new();
    s.add("Last", &[("Z.esp", &esp(&["Skyrim.esm"]))]);
    s.add(
        "Patch",
        &[("Patch.esp", &esp(&["Skyrim.esm", "Z.esp", "Lib.esm"]))],
    );
    let lib = plugin(MASTER, 1.7, &["Skyrim.esm"], &[0x0100_0800]);
    s.add("Lib", &[("Lib.esm", &lib), ("Data/A.esp", &esp(&[]))]);
    fs::write(s.game("Data/Loose.esp"), esp(&["Skyrim.esm"])).unwrap();
    s.list("plugins:\n  - {name: A.esp, group: Late}\n  - {name: Z.esp, after: [ Loose.esp ]}\n");
    s.report();

    let before = (tree(&s.game("")), tree(&s.library("blobs")));
    let report = s.report();
    assert_eq!(before, (tree(&s.game("")), tree(&s.library("blobs"))));
    assert_eq!(fs::read_dir(s.library("staging")).unwrap().count(), 0);
    let order = ["Lib.esm", "Loose.esp", "Z.esp", "Patch.esp", "A.esp"];
    assert_eq!(sorted(&report), order);
    // Suggesting is not saving.
    let current: Vec<_> = s.plugins(None).iter().map(Line::from).collect();
    assert_eq!(
        names(&current),
        ["Lib.esm", "Loose.esp", "Z.esp", "Patch.esp", "A.esp"]
    );

    s.plugins(report.order);
    let saved: Vec<_> = s.plugins(None).iter().map(Line::from).collect();
    assert_eq!(names(&saved), order);
    let loose = saved.iter().find(|line| line.name == "Loose.esp").unwrap();
    assert!(!loose.enabled, "sorting enables nothing");
}

#[test]
fn passes_on_what_applies_to_the_files_of_the_profile() {
    let mut s = Setup::new();
    let dirty = esp(&["Skyrim.esm"]);
    s.add(
        "Mod",
        &[
            ("Main.esp", &dirty),
            ("SKSE/Plugins/Tool_v3.dll", b"a"),
            ("meshes/deep/exact.nif", b"b"),
            ("Old.esp", &plugin(0, 0.94, &[], &[0x900])),
            ("Light.esp", &plugin(LIGHT, 1.7, &[], &[0x5000])),
            ("Other.esp", &esp(&[])),
        ],
    );
    fs::create_dir_all(s.game("Data/SKSE/Plugins")).unwrap();
    fs::write(s.game("Data/SKSE/Plugins/InGame7.dll"), "c").unwrap();
    // LOOT names the exact content of a plugin by this checksum.
    let mut crc = zip_crc(&dirty);
    let list = |crc: u32| {
        format!(
            r#"globals:
  - {{type: say, content: 'Game', condition: 'file("../SkyrimSE.exe")'}}
  - {{type: warn, content: 'Never', condition: 'file("../Gone.exe")'}}
  - {{type: warn, content: 'Both', condition: 'file("SKSE/Plugins/Tool_v\d\.dll") and file("SKSE/Plugins/InGame\d\.dll")'}}
plugins:
  - name: Main.esp
    group: Late
    msg:
      - {{type: say, content: 'Exact', condition: 'file("MESHES/deep/exact.nif")'}}
      - {{type: say, content: 'Active', condition: 'active("Other.esp")'}}
      - {{type: error, content: 'No', condition: 'file("meshes/deep/other.nif")'}}
    req:
      - {{name: SKSE/Plugins/Tool_v3.dll, display: 'Tool'}}
      - {{name: SKSE/Plugins/Gone.dll, display: '[Gone](https://example.org/)', detail: 'Get it.'}}
      - {{name: SKSE/Plugins/Gone2.dll, display: '[Gone](https://example.org/)'}}
      - Gone.esp
    inc: [ Other.esp, Nowhere.esp ]
    dirty: [ {{crc: 0x{crc:08X}, util: 'xEdit', itm: 1, udr: 2, nav: 3}} ]
"#
        )
    };
    s.list(&list(crc));
    let report = s.report();
    assert_eq!(texts(&report.messages), ["warning: Both", "say: Game"]);
    let main = about(&report, "Main.esp");
    assert_eq!(main.group, "Late");
    let expected = [
        "error: This plugin needs [Gone](https://example.org/), which is missing. Get it.",
        "error: This plugin needs `Gone.esp`, which is missing.",
        "error: This plugin does not work together with `Other.esp`.",
        "warning: xEdit found 1 unchanged record, 2 deleted references and 3 deleted navmeshes in this plugin.",
        "say: Exact",
        "say: Active",
    ];
    assert_eq!(texts(&main.messages), expected);
    let first = |name| texts(&about(&report, name).messages)[0].clone();
    assert!(first("Old.esp").contains("original Skyrim"));
    assert!(first("Light.esp").starts_with("error: This light plugin"));
    assert!(about(&report, "Other.esp").messages.is_empty());

    // A plugin that is off needs nothing, and a cleaned one has another checksum.
    crc ^= 1;
    s.list(&list(crc));
    let mut order: Vec<_> = s.plugins(None).iter().map(Line::from).collect();
    order.iter_mut().for_each(|line| line.enabled = false);
    s.plugins(Some(order));
    let report = s.report();
    assert_eq!(texts(&about(&report, "Main.esp").messages), ["say: Exact"]);
}

/// The checksum of ZIP files.
fn zip_crc(bytes: &[u8]) -> u32 {
    let mut zip = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("a", SimpleFileOptions::default()).unwrap();
    zip.write_all(bytes).unwrap();
    let mut zip = zip.finish_into_readable().unwrap();
    let crc = zip.by_index(0).unwrap().crc32();
    crc
}

#[test]
fn own_rules_and_groups_are_kept_and_can_be_taken_back() {
    let mut s = Setup::new();
    s.add(
        "Mod",
        &[
            ("A.esp", &esp(&[])),
            ("B.esp", &esp(&[])),
            ("C.esp", &esp(&[])),
        ],
    );
    s.list("");
    assert_eq!(sorted(&s.report()), ["A.esp", "B.esp", "C.esp"]);

    let report = s
        .change(rule("A.esp", None, &["C.esp", "Away.esp"]))
        .unwrap();
    assert_eq!(sorted(&report), ["C.esp", "A.esp", "B.esp"]);
    let groups = |list: &[(&str, &[&str])]| {
        let group = |(name, after): &(&str, &[&str])| Group {
            name: name.to_string(),
            after: after.iter().map(|name| name.to_string()).collect(),
        };
        list.iter().map(group).collect::<Vec<_>>()
    };
    let own = groups(&[("Mine", &["Late"]), ("Late", &["Early"]), ("Early", &[])]);
    let change = Change::Groups {
        groups: own.clone(),
    };
    let report = s.change(Some(change)).unwrap();
    assert_eq!(report.own_groups, own);
    let late = report
        .groups
        .iter()
        .find(|group| group.name == "Late")
        .unwrap();
    assert_eq!(late.after, ["default", "Early"]);
    s.change(rule("A.esp", Some("Mine"), &["C.esp", "Away.esp"]))
        .unwrap();

    // Another start reads the same rules.
    let report = s.report();
    assert_eq!(sorted(&report), ["B.esp", "C.esp", "A.esp"]);
    let a = about(&report, "A.esp");
    let kept = a.rule.as_ref().unwrap();
    assert_eq!(
        (a.group.as_str(), kept.group.as_deref()),
        ("Mine", Some("Mine"))
    );
    assert_eq!(kept.after, ["C.esp", "Away.esp"]);
    assert!(about(&report, "C.esp").rule.is_none());

    // Rules that nothing can come of are refused and change nothing.
    for bad in [
        rule("A.esp", None, &["a.esp"]),
        rule("A.esp", None, &["readme.txt"]),
        rule("../A.esp", None, &["C.esp"]),
        rule("A.*\\.esp", None, &["C.esp"]),
        rule("A.esp", Some("Nope"), &[]),
        Some(Change::Groups {
            groups: groups(&[("X", &["Y"]), ("Y", &["X"])]),
        }),
        Some(Change::Groups {
            groups: groups(&[("X", &["Nope"])]),
        }),
        Some(Change::Groups {
            groups: groups(&[("X", &[]), ("X", &[])]),
        }),
        Some(Change::Groups {
            groups: groups(&[(" ", &[])]),
        }),
    ] {
        let shown = format!("{bad:?}");
        let error = s.change(bad).err().expect(&shown);
        assert_eq!(error.code, "INVALID_RULE", "{shown}");
        assert_eq!(sorted(&s.report()), ["B.esp", "C.esp", "A.esp"], "{shown}");
    }

    // Two rules can still contradict each other, which stops the sorting but nothing else.
    let report = s.change(rule("C.esp", None, &["A.esp"])).unwrap();
    assert_eq!(report.order, None);
    let problem = report.problem.unwrap();
    for part in [
        "A.esp before C.esp (your rule)",
        "C.esp before A.esp (your rule)",
    ] {
        assert!(problem.contains(part), "{problem}");
    }
    let report = s.change(rule("C.esp", None, &[])).unwrap();
    assert!(about(&report, "C.esp").rule.is_none());
    assert_eq!(sorted(&report), ["B.esp", "C.esp", "A.esp"]);

    // A group that something still uses can go, and the plugin says so.
    let report = s.change(Some(Change::Groups { groups: vec![] })).unwrap();
    assert!(report.problem.as_ref().unwrap().contains("Mine"));
    assert!(texts(&about(&report, "A.esp").messages)[0].contains("Mine"));
    let report = s.change(Some(Change::Reset {})).unwrap();
    assert_eq!(sorted(&report), ["A.esp", "B.esp", "C.esp"]);
    let old = fs::read_to_string(s.library("loot/userlist.old.yaml")).unwrap();
    assert!(old.contains("Away.esp"));
    s.change(Some(Change::Reset {})).unwrap();
}

#[test]
fn a_profile_can_have_rules_of_its_own() {
    let mut s = Setup::new();
    let mods = ["A.esp", "B.esp"].map(|name| (name, esp(&[])));
    let mods = mods.each_ref().map(|(name, bytes)| (*name, &bytes[..]));
    s.add("Mod", &mods);
    s.list("");
    let report = s.change(rule("A.esp", None, &["B.esp"])).unwrap();
    assert!(!report.own_rules);
    let shared = s.library("loot/userlist.yaml");
    let before = fs::read(&shared).unwrap();

    // Its own ones start as a copy, and the others stay as they are.
    let report = s.change(Some(Change::Own { on: true })).unwrap();
    assert!(report.own_rules);
    assert_eq!(sorted(&report), ["B.esp", "A.esp"]);
    let report = s.change(rule("A.esp", None, &[])).unwrap();
    assert_eq!(sorted(&report), ["A.esp", "B.esp"]);
    assert_eq!(fs::read(&shared).unwrap(), before);
    let analysis = s.check();
    let exported = rules(&s.store, &s.target(), &analysis).unwrap();
    assert!(exported.plugins.is_empty());
    s.change(rule("B.esp", None, &["A.esp"])).unwrap();

    // A clone has them too, and a reset does not bring the shared ones back.
    let source = Some(s.target());
    let name = "Copy".to_owned();
    let view = s.store.execute(Action::Create { name, source }).unwrap();
    let clone = s.store.loot_rules(&view.selected_id.unwrap()).unwrap();
    assert!(fs::read_to_string(clone).unwrap().contains("B.esp"));
    let report = s.change(Some(Change::Reset {})).unwrap();
    assert!(report.own_rules && about(&report, "A.esp").rule.is_none());

    let report = s.change(Some(Change::Own { on: false })).unwrap();
    assert!(!report.own_rules);
    assert_eq!(sorted(&report), ["B.esp", "A.esp"]);
    assert_eq!(fs::read(&shared).unwrap(), before);
    let report = s.change(Some(Change::Own { on: false })).unwrap();
    assert_eq!(sorted(&report), ["B.esp", "A.esp"]);
}

#[test]
fn rules_of_a_collection_join_those_of_the_user_and_go_with_it() {
    let mut s = Setup::new();
    let mods = ["A.esp", "B.esp", "C.esp"].map(|name| (name, esp(&[])));
    let mods = mods.each_ref().map(|(name, bytes)| (*name, &bytes[..]));
    s.add("Mod", &mods);
    s.list("");
    // The user's own rule is the opposite of one in the collection, and so is their group.
    s.change(rule("C.esp", Some("Late"), &["B.esp"])).unwrap();
    let id = s.collect(
        "Trees",
        json!({
            "plugins": [
                {"name": "a.esp", "group": "Tall", "after": ["B.esp", {"name": "Away.esp"}]},
                {"name": "B.esp", "group": "Nowhere", "after": ["C.esp"]},
                {"name": "C.esp", "group": "Tall"},
                {"name": "Gone.esp", "after": ["A.esp"]},
            ],
            "groups": [{"name": "Tall", "after": ["Late"]}],
        }),
    );
    let report = s.report();
    assert_eq!(sorted(&report), ["B.esp", "D.esp", "C.esp", "A.esp"]);
    assert!(report.messages.is_empty() && report.own_groups.is_empty());
    let collected = |group: Option<&str>, after: &[&str]| Collected {
        collection: "Trees".into(),
        group: group.map(String::from),
        after: after.iter().map(|name| name.to_string()).collect(),
    };
    assert_eq!(
        report.collected_groups,
        [collected(Some("Tall"), &["Late"])]
    );
    let a = about(&report, "A.esp");
    assert_eq!(
        a.collected,
        [collected(Some("Tall"), &["B.esp", "Away.esp"])]
    );
    assert!(a.rule.is_none() && a.group == "Tall");
    for name in ["B.esp", "C.esp"] {
        let collected = &about(&report, name).collected;
        assert!(collected.is_empty(), "{name}: the user's own rule wins");
    }
    let c = about(&report, "C.esp");
    assert_eq!(c.group, "Late");
    assert_eq!(c.rule.as_ref().unwrap().after, ["B.esp"]);

    // The user can add to that and use the groups. Only their own changes get into their file.
    let userlist = |s: &Setup| fs::read_to_string(s.library("loot/userlist.yaml")).unwrap();
    s.change(rule("A.esp", None, &["D.esp"])).unwrap();
    assert!(userlist(&s).contains("D.esp") && !userlist(&s).contains("Away.esp"));
    let report = s.change(rule("C.esp", Some("Tall"), &["B.esp"])).unwrap();
    assert_eq!(
        report.own_groups[0].name, "Tall",
        "the user's rule needs this group"
    );
    let a = about(&report, "A.esp");
    assert_eq!(a.rule.as_ref().unwrap().after, ["D.esp"]);
    assert_eq!(
        a.collected,
        [collected(Some("Tall"), &["B.esp", "Away.esp"])]
    );

    // An export has both.
    let analysis = s.check();
    let all = rules(&s.store, &s.target(), &analysis).unwrap();
    let all = serde_json::to_value(all).unwrap();
    let expected = json!({
        "plugins": [
            {"name": "A.esp", "group": "Tall", "after": ["D.esp", "B.esp", "Away.esp"]},
            {"name": "C.esp", "group": "Tall", "after": ["B.esp"]},
        ],
        "groups": [{"name": "Tall", "group": null, "after": ["Late"]}],
    });
    assert_eq!(all, expected);

    s.store.remove_collection(&id).unwrap();
    let report = s.report();
    assert!(report.collected_groups.is_empty());
    let a = about(&report, "A.esp");
    assert!(a.collected.is_empty() && a.group == "default");
    assert_eq!(a.rule.as_ref().unwrap().after, ["D.esp"]);
    assert_eq!(about(&report, "C.esp").group, "Tall");
    assert_eq!(sorted(&report), ["D.esp", "A.esp", "B.esp", "C.esp"]);
}

#[test]
fn rules_of_a_collection_cannot_keep_loot_from_sorting() {
    let mut s = Setup::new();
    s.add("Mod", &[("A.esp", &esp(&[])), ("B.esp", &esp(&["A.esp"]))]);
    s.list("");
    s.change(rule("A.esp", Some("Late"), &[])).unwrap();
    let id = s.collect(
        "Bad `rules`",
        json!({
            "plugins": [{"name": "A.esp", "after": ["B.esp"]}, {"name": "D.esp", "group": "X"}],
            "groups": [{"name": "X", "after": ["Y"]}, {"name": "Y", "after": ["X"]}],
        }),
    );
    let report = s.report();
    assert_eq!(sorted(&report), ["D.esp", "A.esp", "B.esp"]);
    let messages = texts(&report.messages);
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(messages[0].contains("groups of the collection `Bad 'rules'`"));
    let why = "B.esp before A.esp (the collection `Bad 'rules'`)";
    assert!(messages[1].contains(why), "{}", messages[1]);
    let a = about(&report, "A.esp");
    assert!(a.collected.is_empty() && a.group == "Late" && a.rule.is_some());

    // What the user did wrong is theirs to put right.
    let report = s.change(rule("A.esp", None, &["B.esp"])).unwrap();
    assert!(report.order.is_none() && report.problem.unwrap().contains("(your rule)"));
    assert_eq!(report.messages.len(), 1);
    s.change(rule("A.esp", None, &[])).unwrap();
    s.store.remove_collection(&id).unwrap();
    assert!(s.report().messages.is_empty());
}

#[test]
fn rules_written_for_loot_itself_stay_complete() {
    let mut s = Setup::new();
    s.add("Mod", &[("A.esp", &esp(&[])), ("B.esp", &esp(&[]))]);
    s.list("");
    s.report();
    let userlist = s.library("loot/userlist.yaml");
    let text = r#"plugins:
  - name: 'A.esp'
    after:
      - name: 'B.esp'
        condition: 'active("B.esp")'
    msg:
      - {type: warn, content: 'Mine'}
"#;
    fs::write(&userlist, text).unwrap();
    let report = s.change(rule("A.esp", Some("Late"), &["B.esp"])).unwrap();
    assert_eq!(sorted(&report), ["B.esp", "A.esp"]);
    assert_eq!(texts(&about(&report, "A.esp").messages), ["warning: Mine"]);
    let saved = fs::read_to_string(&userlist).unwrap();
    assert!(
        saved.contains(r#"active("B.esp")"#) && saved.contains("Mine"),
        "{saved}"
    );

    // A damaged file says where, and resetting works without reading it.
    fs::write(&userlist, "plugins:\n  - {nme: 1}\n").unwrap();
    let error = s.change(None).err().unwrap();
    assert_eq!(error.code, "USERLIST");
    assert!(error.message.contains("line 2"), "{}", error.message);
    s.change(Some(Change::Reset {})).unwrap();
}

#[test]
fn the_masterlist_that_atrium_comes_with_is_complete_until_there_is_a_newer_one() {
    let mut s = Setup::new();
    s.add(
        "SkyUI",
        &[("SkyUI_SE.esp", &esp(&["Skyrim.esm", "Update.esm"]))],
    );
    let report = s.report();
    assert!(report.groups.len() > 40, "{}", report.groups.len());
    println!("{:#?}", (&report.messages, &report.plugins));
    assert_eq!(sorted(&report), ["SkyUI_SE.esp"]);
    let every = report.plugins.iter().flat_map(|plugin| &plugin.messages);
    let every = texts(&every.chain(&report.messages).cloned().collect::<Vec<_>>());
    assert!(
        !every.iter().any(|text| text.contains("LOOT could not")),
        "{every:#?}"
    );
    let bundled = report.updated;

    let list = "groups:\n  - name: default\n  - name: Other\n";
    assert!(update(&s.store, list.as_bytes()).unwrap());
    assert!(
        !update(&s.store, list.as_bytes()).unwrap(),
        "the same one again"
    );
    let report = s.report();
    assert_eq!(report.groups.len(), 2);
    assert!(report.updated > bundled);
    for bad in [
        "",
        "<!DOCTYPE html><html>404</html>",
        "plugins: 5",
        "groups:\n  - nme: x\n",
    ] {
        assert_eq!(
            update(&s.store, bad.as_bytes()).unwrap_err().code,
            "MASTERLIST",
            "{bad}"
        );
    }
    assert_eq!(s.report().groups.len(), 2, "the old one stays");
    let files = fs::read_dir(s.library("loot")).unwrap().count();
    assert_eq!(files, 1, "nothing is left behind");

    // One from before this version of Atrium came out does not count.
    let file = File::options()
        .write(true)
        .open(s.library("loot/masterlist.yaml"));
    let old = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    file.unwrap().set_modified(old).unwrap();
    assert!(s.report().groups.len() > 40);
}

#[test]
fn a_damaged_plugin_does_not_keep_the_others_from_being_sorted() {
    let mut s = Setup::new();
    let whole = esp(&["Skyrim.esm"]);
    s.add(
        "Mod",
        &[
            ("A.esp", &whole),
            ("Bad.esp", b"not a plugin"),
            ("Cut.esp", &whole[..whole.len() - 15]),
            ("Orphan.esp", &esp(&["Nowhere.esm"])),
            ("Empty.esp", b""),
        ],
    );
    s.list("plugins:\n  - {name: A.esp, after: [ Orphan.esp ]}\n");
    let report = s.report();
    assert_eq!(sorted(&report), ["Orphan.esp", "A.esp"]);
    assert_eq!(report.plugins.len(), 10);
    s.plugins(report.order);
    let saved: Vec<_> = s.plugins(None).iter().map(Line::from).collect();
    let mut kept = names(&saved);
    kept.sort();
    assert_eq!(
        kept,
        ["A.esp", "Bad.esp", "Cut.esp", "Empty.esp", "Orphan.esp"]
    );
}

#[test]
fn a_file_that_the_library_lost_or_that_two_mods_share_is_no_problem() {
    let mut s = Setup::new();
    let same = esp(&[]);
    s.add(
        "One",
        &[
            ("A.esp", &same),
            ("B.esp", &same),
            ("SKSE/Plugins/A.dll", &same),
        ],
    );
    s.add(
        "Two",
        &[
            ("A.esp", b"TES4 but damaged"),
            ("C.esp", &esp(&["Skyrim.esm"])),
        ],
    );
    s.list(
        "globals:\n  - {type: say, content: 'x', condition: 'file(\"SKSE/Plugins/.*\\.dll\")'}\n",
    );
    let blobs = tree(&s.library("blobs"));
    let report = s.report();
    assert_eq!(sorted(&report), ["B.esp", "C.esp"]);
    assert_eq!(texts(&report.messages), ["say: x"]);
    assert_eq!(tree(&s.library("blobs")), blobs);
    for path in blobs.keys() {
        fs::remove_file(path).unwrap();
    }
    assert!(sorted(&s.report()).is_empty());
}

#[test]
fn needs_a_real_game_folder_and_never_renames_a_plugin_in_it() {
    let mut s = Setup::new();
    s.add("Mod", &[("A.esp", &esp(&[]))]);
    // Wrye Bash switches plugins off like this. LOOT would take the ending away.
    fs::write(s.game("Skyrim.ccc"), "ccOne.esl\r\nccTwo.esl\r\n").unwrap();
    fs::write(s.game("Data/ccTwo.esl.ghost"), esp(&["Skyrim.esm"])).unwrap();
    fs::write(s.game("Data/Off.esp.ghost"), esp(&["Skyrim.esm"])).unwrap();
    fs::write(s.game("Data/A.esp.ghost"), esp(&["Skyrim.esm"])).unwrap();
    let before = tree(&s.game(""));
    let error = s.change(None).err().unwrap();
    assert_eq!(error.code, "GHOST");
    assert!(error.message.starts_with("ccTwo.esl"), "{}", error.message);
    fs::rename(s.game("Data/ccTwo.esl.ghost"), s.game("Data/ccTwo.esl")).unwrap();
    s.report();
    assert_eq!(tree(&s.game("")).len(), before.len());
    assert!(s.game("Data/Off.esp.ghost").exists() && s.game("Data/A.esp.ghost").exists());

    // Another window changed the profile. That must not cost the rules.
    s.change(rule("A.esp", Some("Fixes"), &[])).unwrap();
    let analysis = s.check();
    let mut target = s.target();
    target.revision += 1;
    let reset = Some(Change::Reset {});
    let error = Loot::open(&s.store, &target, &analysis, reset)
        .err()
        .unwrap();
    assert_eq!(error.code, "STALE_PROFILE");
    assert!(about(&s.report(), "A.esp").rule.is_some());

    let target = s.target();
    s.store
        .launcher(Some(target), LaunchAction::Demo {}, None)
        .unwrap();
    assert_eq!(s.change(None).err().unwrap().code, "NO_GAME");
    s.store
        .launcher(None, LaunchAction::Forget {}, None)
        .unwrap();
    assert_eq!(s.change(None).err().unwrap().code, "NO_GAME");
}

/// Atrium arranges every list that it saves. That must agree with LOOT, or a sorted list would
/// come out differently and LOOT would suggest changes for ever.
#[test]
fn saving_keeps_the_order_of_loot_exactly() {
    for seed in 1..=12_u64 {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut next = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % below as u64) as usize
        };
        let mut s = Setup::new();
        let mut made: Vec<(String, bool)> = vec![("Skyrim.esm".into(), true)];
        let mut files = Vec::new();
        for number in 0..60 {
            let (ending, flags) = [
                ("esp", 0),
                ("esp", LIGHT),
                ("esp", MASTER),
                ("esm", MASTER),
                ("esl", 0),
            ][next(5)];
            let master = ending != "esp" || flags & MASTER != 0;
            let mut masters = Vec::new();
            for _ in 0..next(4) {
                let (name, is_master) = &made[next(made.len())];
                // LOOT refuses masters that need a plugin which is not one.
                if (*is_master || !master) && !masters.contains(&name.as_str()) {
                    masters.push(name.as_str());
                }
            }
            let id = (masters.len() as u32) << 24 | (0x800 + next(40) as u32);
            let bytes = plugin(flags, 1.7, &masters, &[id, 0x0000_0800 + next(9) as u32]);
            let name = format!("{}{number}.{ending}", ["Zeta", "alpha", "Mid"][next(3)]);
            files.push((name.clone(), bytes));
            made.push((name, master));
        }
        for at in (1..files.len()).rev() {
            files.swap(at, next(at + 1));
        }
        let files: Vec<_> = files
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect();
        s.add("Mod", &files);
        s.list(&format!(
            "plugins:\n  - {{name: '{}', group: Late}}\n  - {{name: '.*7\\.esp', group: Late}}\n",
            files[0].0
        ));
        let report = s.report();
        assert_eq!(sorted(&report).len(), 60, "seed {seed}");
        let order = report.order.clone();
        s.plugins(report.order);
        let saved = s.plugins(None).iter().map(Line::from).collect();
        assert_eq!(Some(saved), order, "seed {seed}");
        assert_eq!(s.report().order, order, "sorting again, seed {seed}");
    }
}

#[test]
fn json_matches_what_the_page_sends_and_gets() {
    for (json, shown) in [
        (
            json!({"type":"rule","plugin":"A.esp","group":null,"after":["B.esp"]}),
            r#"Rule { plugin: "A.esp", group: None, after: ["B.esp"] }"#,
        ),
        (
            json!({"type":"groups","groups":[{"name":"X","after":[]}]}),
            r#"Groups { groups: [Group { name: "X", after: [] }] }"#,
        ),
        (json!({"type":"reset"}), "Reset"),
    ] {
        assert_eq!(format!("{:?}", from_value::<Change>(json).unwrap()), shown);
    }
    assert!(from_value::<Change>(json!({"type":"reset","path":"x"})).is_err());
    let mut s = Setup::new();
    s.add("Mod", &[("A.esp", &esp(&[]))]);
    s.list("plugins:\n  - {name: A.esp, msg: [ {type: warn, content: 'Hi'} ]}\n");
    let report = serde_json::to_value(s.report()).unwrap();
    let a = report["plugins"].as_array().unwrap().last().unwrap();
    let expected = json!({"name":"A.esp","group":"default","messages":[{"level":"warning","text":"Hi"}],"rule":null,"collected":[]});
    assert_eq!(*a, expected);
    let mut keys: Vec<_> = report.as_object().unwrap().keys().collect();
    keys.sort();
    let all = [
        "collectedGroups",
        "groups",
        "messages",
        "order",
        "ownGroups",
        "ownRules",
        "plugins",
        "problem",
        "updated",
    ];
    assert_eq!(keys, all);
}
