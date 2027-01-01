//! Every collection and every mod here is made up on the spot.
use super::{patch::tests::patch, *};
use crate::{
    plugins::{
        tests::{off, on, plugin},
        Line,
    },
    profile_data, Action, Inspect, Policy, Profile, Row, Rule, Target,
};
use serde_json::{json, Value};
use sevenz_rust2::{ArchiveEntry, ArchiveWriter, SourceReader};
use std::collections::BTreeMap;
use tempfile::{tempdir, TempDir};

mod installs;

const FOREST: &[u8] = include_bytes!("../installer/forest.xml");

type Files<'a> = &'a [(&'a str, &'a [u8])];

struct World {
    dir: TempDir,
    store: Store,
}
impl World {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let store = Store::open(&dir.path().join("local.db")).unwrap();
        Self { dir, store }
    }
    fn reopen(&mut self) {
        self.store = Store::open(&self.dir.path().join("local.db")).unwrap();
    }
    /// A ZIP, or a 7z archive if the name says so.
    fn pack(&self, name: &str, files: Files) -> PathBuf {
        let path = self.dir.path().join(name);
        let out = File::create(&path).unwrap();
        if name.ends_with(".7z") {
            let mut writer = ArchiveWriter::new(out).unwrap();
            let entries = files.iter().map(|(name, _)| ArchiveEntry::new_file(name));
            let bodies = files.iter().map(|(_, body)| SourceReader::new(*body));
            writer
                .push_archive_entries(entries.collect(), bodies.collect())
                .unwrap();
            writer.finish().unwrap();
        } else {
            let mut zip = ZipWriter::new(out);
            for (name, body) in files {
                zip.start_file(*name, SimpleFileOptions::default()).unwrap();
                zip.write_all(body).unwrap();
            }
            zip.finish().unwrap();
        }
        path
    }
    /// Adds a collection with these mods and whatever else `more` says.
    fn try_add(&mut self, name: &str, mods: Value, more: Value, files: Files) -> Result<Added> {
        let content = json!({
            "info": {"name": "Trees", "author": "Ash", "domainName": "skyrimspecialedition"},
            "mods": mods,
            "modRules": [],
        });
        let content = with(content, more).to_string();
        let files = [&[("collection.json", content.as_bytes())], files].concat();
        let path = self.pack(name, &files);
        self.store.add_collection(&path, None, |_| true)
    }
    fn add(&mut self, mods: Value, more: Value, files: Files) -> String {
        self.try_add("collection.zip", mods, more, files)
            .unwrap()
            .id
    }
    fn install(&mut self, id: &str, at: usize, archive: Option<&Path>) -> Result<ImportResult> {
        self.install_while(id, at, archive, |_| true)
    }
    fn install_while(
        &mut self,
        id: &str,
        at: usize,
        archive: Option<&Path>,
        mut go_on: impl FnMut(Progress) -> bool,
    ) -> Result<ImportResult> {
        let staging = self.store.staging()?;
        let open = |path: &Path| -> Result<_> {
            let package = Package::open_in(Some(&staging), path, None, &mut go_on)?;
            package.unpack(&staging, false, &mut go_on)?;
            Ok((package, None))
        };
        let archive = archive.map(open).transpose()?;
        self.store.install_collected(id, at, archive, go_on)
    }
    /// Installs a mod that nothing is wrong with.
    fn put(&mut self, id: &str, at: usize, archive: &Path) -> String {
        let done = self.install(id, at, Some(archive)).unwrap();
        assert!(done.notes.is_empty(), "{:?}", done.notes);
        done.variant_id
    }
    /// Imports an archive the way a user does, without any collection.
    fn import(&mut self, path: &Path, name: &str, version: &str) -> String {
        let details = Metadata {
            name: name.into(),
            version: version.into(),
            category: String::new(),
            author: String::new(),
        };
        let done = self.store.import_zip(path, details, |_| true);
        done.unwrap().variant_id
    }
    fn states(&self, id: &str) -> Vec<State> {
        let members = self.store.collection(id).unwrap().into_iter();
        members.map(|member| member.state).collect()
    }
    fn paths(&self, version: &str) -> Vec<String> {
        let files = self.store.list_files(version).unwrap().into_iter();
        files.map(|file| file.path).collect()
    }
    fn create(&mut self, id: &str, name: &str) -> Vec<Note> {
        let name = name.into();
        self.store
            .use_collection(id, Place::New { name })
            .unwrap()
            .notes
    }
    fn update(&mut self, id: &str, profile: &str) -> Vec<Note> {
        let target = self.target(profile);
        self.store
            .use_collection(id, Place::Profile { target })
            .unwrap()
            .notes
    }
    fn profile(&mut self, name: &str) -> Profile {
        let all = self.store.execute(Action::Load).unwrap().profiles;
        all.into_iter()
            .find(|profile| profile.name == name)
            .unwrap()
    }
    fn target(&mut self, name: &str) -> Target {
        let Profile { id, revision, .. } = self.profile(name);
        Target { id, revision }
    }
    fn save(&mut self, name: &str, rows: Vec<Row>, policy: Policy) {
        let target = self.target(name);
        let policy = Some(policy);
        let action = Action::Save {
            target,
            rows,
            policy,
        };
        self.store.execute(action).unwrap();
    }
    fn analysis(&mut self, name: &str) -> crate::preview::Analysis {
        let target = self.target(name);
        let request = Inspect {
            target,
            draft: None,
        };
        let report = self.store.inspect(request, None).unwrap();
        let analysis = report.analysis.unwrap();
        assert_eq!(analysis.blockers, []);
        analysis
    }
    /// The enabled mods of a profile, from the lowest to the highest priority.
    fn order(&mut self, name: &str) -> Vec<String> {
        let analysis = self.analysis(name);
        let label = |id| analysis.labels[id].clone();
        analysis.order.iter().map(label).collect()
    }
    /// What the game would find with this profile.
    fn result(&mut self, name: &str) -> BTreeMap<String, Vec<u8>> {
        let files = self.analysis(name).files.into_iter().map(|file| {
            let mut providers = file.providers.iter();
            let winner = providers.find(|p| p.variant_id == file.winner_id).unwrap();
            let blob = library::object(&self.store.1, &winner.digest, false).unwrap();
            (file.key, fs::read(blob).unwrap())
        });
        files.collect()
    }
    fn lines(&mut self, name: &str) -> Vec<Line> {
        let id = self.profile(name).id;
        self.store.saved_lines(&id).unwrap()
    }
    fn set_lines(&mut self, name: &str, lines: &[Line]) {
        let id = self.profile(name).id;
        profile_data::save_plugin_list(&self.store.1, &id, &crate::plugins::write(lines)).unwrap();
    }
    fn count(&self, folder: &str) -> usize {
        let folder = self.store.1.join(folder);
        fs::read_dir(folder).unwrap().count()
    }
}

fn md5(path: &Path) -> String {
    unpack::md5(path, &mut |_| true).unwrap()
}
fn md5_of(bytes: &[u8]) -> String {
    let mut hash = <md5::Md5 as sha2::Digest>::new();
    sha2::Digest::update(&mut hash, bytes);
    unpack::hex(hash)
}
/// Adds to an object, and to those in it that both have.
fn with(mut value: Value, more: Value) -> Value {
    for (key, more) in more.as_object().unwrap() {
        let old = value[key].take();
        value[key] = match old.is_object() && more.is_object() {
            true => with(old, more.clone()),
            false => more.clone(),
        };
    }
    value
}
/// A mod on Nexus Mods that has this archive.
fn member(name: &str, number: u32, archive: &Path) -> Value {
    json!({
        "name": name,
        "version": "1.0",
        "optional": false,
        "domainName": "skyrimspecialedition",
        "source": {
            "type": "nexus",
            "modId": number,
            "fileId": number * 10,
            "md5": md5(archive),
            "fileSize": fs::metadata(archive).unwrap().len(),
            "logicalFilename": name,
            "updatePolicy": "exact",
            "tag": format!("tag {number}"),
        },
    })
}
/// The first one loads before the second, by their tags.
fn rule(first: u32, second: u32) -> Value {
    json!({
        "type": "after",
        "source": {"tag": format!("tag {second}")},
        "reference": {"tag": format!("tag {first}")},
    })
}
fn code<T>(result: Result<T>) -> &'static str {
    result.err().unwrap().code
}
fn row(version: &str) -> Row {
    Row {
        variant_id: version.into(),
        enabled: true,
    }
}

/// A set with one mod of each kind. Returns the collection and the archives of the first four.
fn trees(world: &mut World, name: &str) -> (Added, Vec<PathBuf>) {
    let zip = if name.ends_with(".7z") { "7z" } else { "zip" };
    let esp = plugin(0, &[]);
    let base = world.pack(
        &format!("Base-1-1-0.{zip}"),
        &[
            ("Base/Data/Base.esp", &esp),
            ("Base/Data/textures/a.dds", b"base a"),
            ("Base/Data/textures/b.dds", b"base b"),
            ("Base/Data/textures/c.dds", b"base c"),
        ],
    );
    let forest = world.pack(
        &format!("Forest.{zip}"),
        &[
            ("fomod/ModuleConfig.xml", FOREST),
            ("00 Core/Forest.esp", &esp),
            ("00 Core/meshes/tree.nif", b"mesh"),
            ("2K/textures/bark.dds", b"small"),
            ("4K/textures/bark.dds", b"large"),
            ("Extra/Readme.txt", b"read me"),
            ("Extra/Shared.ini", b"shared"),
            ("Extra/Snow.esp", &plugin(0x200, &[])),
            ("Extra/Autumn.esp", &plugin(0, &["Base.esp"])),
            ("Extra/Parallax.ini", b"parallax"),
            ("Patches/Pine Patch.esp", &plugin(0, &["Pine.esp"])),
            ("Patches/4K/bark.dds", b"large pine"),
        ],
    );
    let parts = world.pack(
        &format!("Parts.{zip}"),
        &[
            ("Main/b.dds", b"parts b"),
            ("Main/unused.dds", b"unused"),
            ("Docs/readme.txt", b"words"),
        ],
    );
    let pine = world.pack(
        &format!("Pine.{zip}"),
        &[("Pine.esp", &esp), ("textures/a.dds", b"pine a")],
    );
    let choice = |name: &str, idx| json!([{"name": name, "idx": idx}]);
    let mods = json!([
        with(member("Base", 1, &base), json!({
            "patches": {r"textures\c.dds": format!("{:08X}", crc32fast::hash(b"base c"))},
        })),
        with(member("Forest", 2, &forest), json!({
            "phase": 1,
            "choices": {"type": "fomod", "options": [
                {"name": "Textures", "groups": [
                    {"name": "Size", "choices": choice("2K", 0)},
                    {"name": "Extras", "choices": choice("Snow", 0)},
                ]},
                {"name": "Large textures", "groups": [{"name": "Parallax", "choices": []}]},
                {"name": "Patches", "groups": [{"name": "Patches", "choices": choice("Pine", 0)}]},
            ]},
        })),
        with(member("Parts", 3, &parts), json!({
            "hashes": [
                {"path": r"textures\b.dds", "md5": md5_of(b"parts b")},
                {"path": r"textures\b2.dds", "md5": md5_of(b"parts b").to_uppercase()},
                {"path": "readme.txt", "md5": md5_of(b"words")},
            ],
        })),
        with(member("Pine", 4, &pine), json!({
            "fileOverrides": [r"D:\Games\Skyrim\Data\textures\a.dds"],
        })),
        {"name": "Own", "version": "1.0", "source": {"type": "bundle", "fileExpression": "Bundled - Own", "tag": "tag 5"}},
        {"name": "Extra", "version": "2", "optional": true, "author": "Elm", "instructions": "Take the blue one.",
         "source": {"type": "browse", "url": "https://example.org/extra", "logicalFilename": "Extra.rar"}},
    ]);
    // Turns “base c” into “best c”.
    let change = patch(&[(b"\0", b"est", 3), (b"\0\0", b"", 0)], 6);
    let added = world.try_add(
        name,
        mods,
        json!({
            "info": {"description": "All <b>trees</b>\r\nand more", "gameVersions": ["1.6.1170"]},
            "modRules": [rule(5, 1), rule(1, 3), rule(1, 4), rule(4, 2)],
            "plugins": [{"name": "Pine.esp"}, {"name": "Forest.esp", "enabled": true},
                        {"name": "Base.esp", "enabled": true}, {"name": "Snow.esp", "enabled": false}],
            "pluginRules": {
                "plugins": [{"name": "Forest.esp", "group": "Trees",
                             "after": ["Base.esp", {"name": "Pine.esp", "display": "Pine"}]}],
                "groups": [{"name": "Trees", "after": ["default"]}],
            },
        }),
        &[
            ("patches/Base/textures/c.dds.diff", &change),
            ("bundled/Bundled - Own/Own.esp", &esp),
            ("bundled/Bundled - Own/textures/c.dds", b"own c"),
            ("INI Tweaks/Skyrim.ini", b"[Display]"),
        ],
    );
    (added.unwrap(), vec![base, forest, parts, pine])
}

#[test]
fn a_collection_becomes_a_profile() {
    for name in ["collection_1.7z", "collection.zip"] {
        let mut world = World::new();
        let (Added { id, notes }, archives) = trees(&mut world, name);
        assert!(notes[0].contains("INI Tweaks") && notes.len() == 1);
        assert_eq!(id, world.store.collections().unwrap()[0].id);
        let ready = State::Ready;
        let mut states = [State::Missing; 6];
        states[4] = ready;
        assert_eq!(world.states(&id), states);

        let members = world.store.collection(&id).unwrap();
        let (base, extra) = (&members[0], &members[5]);
        let address = "https://www.nexusmods.com/skyrimspecialedition/mods/1?tab=files&file_id=10";
        let origin = Origin::Nexus {
            mod_id: 1,
            file_id: 10,
            address: address.into(),
        };
        assert!(base.origin == origin && !base.optional && base.versions.is_empty());
        assert_eq!(members[1].phase, 1);
        assert_eq!(members[4].origin, Origin::Bundled);
        let page = "https://example.org/extra".to_owned();
        assert_eq!(extra.origin, Origin::Page { address: page });
        assert!(extra.optional && extra.instructions == "Take the blue one.");
        assert_eq!(extra.filename.as_deref(), Some("Extra.rar"));

        // The installer has a patch for Pine.esp, which only comes after it.
        let forest = world.put(&id, 1, &archives[1]);
        let expected = [
            "Docs/Readme.txt",
            "Forest.esp",
            "meshes/tree.nif",
            "Pine Patch.esp",
            "Shared.ini",
            "Snow.esp",
            "textures/bark.dds",
        ];
        assert_eq!(world.paths(&forest), expected);
        world.put(&id, 0, &archives[0]);
        let parts = world.put(&id, 2, &archives[2]);
        assert_eq!(
            world.paths(&parts),
            ["readme.txt", "textures/b.dds", "textures/b2.dds"]
        );
        world.put(&id, 3, &archives[3]);
        assert!(world.install(&id, 4, None).unwrap().notes.is_empty());
        for path in &archives {
            fs::remove_file(path).unwrap();
        }
        world.reopen();
        states = [State::Installed; 6];
        states[5] = State::Missing;
        assert_eq!(world.states(&id), states);
        let base = &world.store.collection(&id).unwrap()[0].versions;
        assert_eq!(
            base.len(),
            2,
            "the mod and what the collection changes in it"
        );
        assert_eq!(world.paths(&base[1]), ["textures/c.dds"]);
        let sources = world.store.nexus_sources(None).unwrap();
        assert!(sources
            .iter()
            .any(|s| s.variant_id == base[0] && s.file_id == Some(10)));

        assert_eq!(world.create(&id, "Trees"), []);
        let order = [
            "Own 1.0",
            "Base 1.0",
            "Base (changes) 1.0",
            "Parts 1.0",
            "Pine 1.0",
            "Forest 1.0",
        ];
        assert_eq!(world.order("Trees"), order);
        let result = world.result("Trees");
        assert_eq!(
            result["textures/a.dds"], b"base a",
            "Pine leaves this one to others"
        );
        assert_eq!(result["textures/b.dds"], b"parts b");
        assert_eq!(result["textures/c.dds"], b"best c");
        let lines = [
            on("Pine.esp"),
            on("Forest.esp"),
            on("Base.esp"),
            off("Snow.esp"),
        ];
        assert_eq!(world.lines("Trees"), lines);

        let all = world.store.collections().unwrap();
        let one = &all[0];
        assert_eq!((one.mods, one.wanted, one.installed), (6, 5, 5));
        assert_eq!(one.info.description, "All <b>trees</b>\nand more");
        let profile = world.profile("Trees").id;
        assert!(one.plugin_rules && one.profiles == [profile.clone()]);
        let rules = world.store.collected_rules(&profile).unwrap();
        assert_eq!(rules[0].0, "Trees");
        let rule = &rules[0].1.plugins[0];
        assert_eq!(rule.group.as_deref(), Some("Trees"));
        assert_eq!(rule.after, ["Base.esp", "Pine.esp"]);
        assert_eq!(rules[0].1.groups[0].after, ["default"]);

        // One profile can do without it while another one has it.
        assert_eq!(world.create(&id, "Wood"), []);
        let wood = world.profile("Wood").id;
        world.store.leave_collection(&id, &wood).unwrap();
        assert!(world.store.collected_rules(&wood).unwrap().is_empty());
        let has = &world.store.collections().unwrap()[0].profiles;
        assert_eq!(has, std::slice::from_ref(&profile));

        // Only the archive of the collection goes, with the last profile that has it.
        let count = world.count("archives");
        world.store.leave_collection(&id, &profile).unwrap();
        assert_eq!(world.count("archives"), count - 1);
        assert_eq!(world.count("staging"), 0);
        assert!(world.store.collections().unwrap().is_empty());
        assert!(world.store.collected_rules(&profile).unwrap().is_empty());
        assert_eq!(world.result("Trees"), result);
        assert_eq!(
            code(world.store.remove_collection(&id)),
            "MISSING_COLLECTION"
        );
        assert_eq!(code(world.store.collection(&id)), "MISSING_COLLECTION");
    }
}

#[test]
fn an_archive_has_to_be_the_one_that_the_collection_asks_for() {
    let mut world = World::new();
    let right = world.pack("right.zip", &[("textures/a.dds", b"right")]);
    let wrong = world.pack("wrong.zip", &[("textures/a.dds", b"wrong")]);
    assert_eq!(
        fs::metadata(&right).unwrap().len(),
        fs::metadata(&wrong).unwrap().len()
    );
    let free = json!({"source": {"updatePolicy": "prefer"}});
    let sizes = json!({"source": {"md5": null, "fileSize": 3}});
    let id = world.add(
        json!([
            member("Exact", 1, &right),
            with(member("Newer", 2, &right), free),
            with(member("Size", 3, &right), sizes),
            // Only its number on Nexus Mods can tell, which nobody knows of the others.
            with(
                member("Number", 4, &right),
                json!({"source": {"md5": null}})
            ),
        ]),
        json!({}),
        &[],
    );
    assert_eq!(code(world.install(&id, 0, None)), "NOT_DOWNLOADED");
    assert_eq!(code(world.install(&id, 9, None)), "MISSING_COLLECTION");
    for at in [0, 2] {
        assert_eq!(code(world.install(&id, at, Some(&wrong))), "OTHER_ARCHIVE");
    }
    assert_eq!(world.count("blobs"), 0);

    // The library gets a file of the right size, but not the right one.
    world.import(&wrong, "Wrong", "7");
    let mut states = [State::Ready, State::Ready, State::Missing, State::Missing];
    assert_eq!(world.states(&id), states);
    for at in [3, 0] {
        assert_eq!(code(world.install(&id, at, None)), "NOT_DOWNLOADED");
    }
    states = [State::Missing; 4];
    assert_eq!(world.states(&id), states, "now that its MD5 is known");
    let done = world.install(&id, 1, Some(&wrong)).unwrap();
    assert!(done.notes[0].contains("another file"), "{:?}", done.notes);
    let source = &world.store.nexus_sources(None).unwrap()[0];
    assert_eq!(
        (source.mod_id, source.file_id),
        (2, None),
        "nobody knows which file this is"
    );
    states[1] = State::Installed;
    assert_eq!(world.states(&id), states);

    // Another way out for the user.
    world
        .store
        .set_collected(&id, 0, Some(&done.variant_id))
        .unwrap();
    states[0] = State::Installed;
    assert_eq!(world.states(&id), states);
    world.store.set_collected(&id, 0, None).unwrap();
    assert_eq!(world.states(&id)[0], State::Missing);
    assert_eq!(
        code(world.store.set_collected(&id, 0, Some("gone"))),
        "MISSING_VERSION"
    );
    assert_eq!(
        code(world.store.set_collected(&id, 4, None)),
        "MISSING_COLLECTION"
    );

    // An archive that the user imported separately.
    let mine = world.import(&right, "Mine", "7");
    assert_eq!(world.states(&id)[0], State::Ready);
    let done = world.install(&id, 0, None).unwrap();
    assert!(done.already_imported && done.variant_id == mine);
    let failure = world.store.remove_version(&mine);
    assert!(failure.is_ok(), "no profile has it");
    assert_eq!(world.states(&id)[0], State::Missing);
}

#[test]
fn a_mod_that_the_library_has_from_another_archive_is_not_added_again() {
    let mut world = World::new();
    let own = world.pack(
        "own.zip",
        &[("textures/a.dds", b"a"), ("textures/b.dds", b"b")],
    );
    let mine = world.import(&own, "Oak", "1.0");
    let packed = world.pack(
        "again.zip",
        &[("textures/b.dds", b"b"), ("textures/a.dds", b"a")],
    );
    let id = world.add(json!([member("Oak", 5, &packed)]), json!({}), &[]);
    let done = world.install(&id, 0, Some(&packed)).unwrap();
    assert_eq!((done.variant_id, done.notes), (mine, vec![]));
    assert_eq!(world.states(&id), [State::Installed]);
    world.reopen();
    assert_eq!(world.states(&id), [State::Installed]);
    assert_eq!(world.store.execute(Action::Load).unwrap().variants.len(), 1);
    world.create(&id, "Trees");
    assert_eq!(world.order("Trees").len(), 1);
}

#[test]
fn changes_that_do_not_fit_are_named_and_left_out() {
    let mut world = World::new();
    let files: Files = &[
        ("textures/a.dds", b"aaaa"),
        ("textures/b.dds", b"bbbb"),
        ("textures/c.dds", b"cccc"),
    ];
    let archive = world.pack("mod.zip", files);
    let crc = |bytes| format!("{:08X}", crc32fast::hash(bytes));
    let good = patch(&[(b"\x01\x01\x01\x01", b"", 0)], 4);
    let cases: [(&str, Value, &[&str]); 4] = [
        (
            "right",
            json!({"textures/a.dds": crc(b"aaaa")}),
            &["textures/a.dds"],
        ),
        (
            "wrong checksum",
            json!({"textures/a.dds": crc(b"aaaa"), "textures/b.dds": crc(b"old b")}),
            &["textures/a.dds"],
        ),
        (
            "damaged",
            json!({"textures/a.dds": crc(b"aaaa"), "textures/c.dds": crc(b"cccc")}),
            &["textures/a.dds"],
        ),
        (
            "nothing fits",
            json!({"textures/d.dds": crc(b""), "../textures/a.dds": crc(b"aaaa"), "textures/b.dds": "?"}),
            &[],
        ),
    ];
    for (name, patches, changed) in cases {
        let mods = with(member("Mod", 1, &archive), json!({"patches": patches}));
        let id = world.add(
            json!([mods]),
            json!({"info": {"name": name}}),
            &[
                ("patches/Mod/textures/a.dds.diff", &good),
                ("patches/Mod/textures/b.dds.diff", &good),
                ("patches/Mod/textures/c.dds.diff", &good[..good.len() - 9]),
                ("patches/Mod/textures/d.dds.diff", &good),
            ],
        );
        let done = world.install(&id, 0, Some(&archive)).unwrap();
        assert_eq!(done.notes.is_empty(), name == "right", "{name}");
        assert!(done
            .notes
            .iter()
            .all(|note| note.contains("Atrium left these files")));
        let versions = &world.store.collection(&id).unwrap()[0].versions;
        let files = versions.get(1).map(|version| world.paths(version));
        assert_eq!(files.unwrap_or_default(), changed, "{name}");
        world.create(&id, name);
        let a = if changed.is_empty() { b"aaaa" } else { b"bbbb" };
        assert_eq!(world.result(name)["textures/a.dds"], a);
        assert_eq!(world.result(name)["textures/c.dds"], b"cccc");
    }
}

#[test]
fn an_installation_goes_on_after_a_stop_at_any_point() {
    let mut world = World::new();
    let (Added { id, .. }, archives) = trees(&mut world, "collection.zip");
    let mut stops = 0;
    for at in [0, 1, 2, 4] {
        let archive = archives.get(at).map(PathBuf::as_path);
        loop {
            let mut steps = 0;
            let done = world.install_while(&id, at, archive, |_| {
                steps += 1;
                steps <= stops
            });
            world.reopen();
            assert_eq!(world.count("staging"), 0);
            if done.is_ok() {
                break;
            }
            assert_eq!(code(done), "CANCELLED");
            assert_ne!(
                world.states(&id)[at],
                State::Installed,
                "only once it is complete"
            );
            stops += 1;
        }
        assert_eq!(world.states(&id)[at], State::Installed);
        assert!(stops > 5);
        stops = 0;
    }
    // A crash after the mod came into the library, but before the collection knew of it.
    let versions = |world: &World| world.store.collection(&id).unwrap()[0].versions.clone();
    let before = versions(&world);
    world.store.set_collected(&id, 0, None).unwrap();
    let done = world.install(&id, 0, None).unwrap();
    assert!(done.already_imported && done.notes.is_empty());
    assert_eq!(versions(&world), before);

    assert_eq!(world.create(&id, "Trees"), []);
    assert_eq!(world.order("Trees").len(), 5);
}

#[test]
fn the_archive_of_a_collection_stays_as_long_as_something_needs_it() {
    let mut world = World::new();
    let info = json!({"info": {"domainName": "skyrimspecialedition"}}).to_string();
    let files: Files = &[
        ("collection.json", info.as_bytes()),
        ("textures/a.dds", b"a"),
    ];
    let path = world.pack("collection.zip", files);
    let mut stops = 0;
    let id = loop {
        let mut steps = 0;
        let done = world.store.add_collection(&path, None, |_| {
            steps += 1;
            steps <= stops
        });
        match done {
            Ok(added) => break added.id,
            Err(failure) => assert_eq!(failure.code, "CANCELLED"),
        }
        assert_eq!((world.count("archives"), world.count("staging")), (0, 0));
        assert!(world.store.collections().unwrap().is_empty());
        stops += 1;
    };
    assert!(stops > 2);

    // The next start finds this after a crash that came right behind the commit or before it.
    let crash = |world: &mut World| {
        let stage = world.store.1.join("staging/import-crash");
        fs::create_dir(&stage).unwrap();
        fs::write(stage.join("objects"), format!("{id}.zip")).unwrap();
        world.reopen();
        (world.count("archives"), world.count("staging"))
    };
    assert_eq!(crash(&mut world), (1, 0));

    // Someone can import a collection as a mod, too.
    let same = world.import(&path, "Same", "1");
    world.store.remove_version(&same).unwrap();
    assert_eq!(world.count("archives"), 1);
    let same = world.import(&path, "Same", "1");
    world.store.remove_collection(&id).unwrap();
    assert_eq!(world.count("archives"), 1);
    world.store.remove_version(&same).unwrap();
    assert_eq!(world.count("archives"), 0);
    fs::copy(&path, world.store.1.join(format!("archives/{id}.zip"))).unwrap();
    assert_eq!(crash(&mut world), (0, 0), "nobody knows this one");
}

#[test]
fn a_program_of_a_collection_stays_out_of_the_profile() {
    let mut world = World::new();
    let files: Files = &[
        ("SSEEdit/SSEEdit64.exe", b"64"),
        ("SSEEdit/Edit Scripts/a.pas", b"script"),
    ];
    let archive = world.pack("tool.zip", files);
    // The author only had its scripts.
    let hashes = json!([{"path": "Edit Scripts/a.pas", "md5": md5_of(b"script")}]);
    let tool = with(member("SSEEdit", 1, &archive), json!({ "hashes": hashes }));
    let oak = world.pack("oak.zip", &[("meshes/oak.nif", b"oak")]);
    let id = world.add(json!([tool, member("Oak", 2, &oak)]), json!({}), &[]);
    let tool = world.put(&id, 0, &archive);
    let oak = world.put(&id, 1, &oak);
    assert!(tool.starts_with("tool-"));
    assert_eq!(world.paths(&tool), ["Edit Scripts/a.pas", "SSEEdit64.exe"]);
    assert_eq!(world.states(&id), [State::Installed, State::Installed]);
    world.create(&id, "Trees");
    let rows = world.profile("Trees").rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].variant_id, oak);
}

#[test]
fn one_archive_can_be_several_mods() {
    let mut world = World::new();
    let archive = world.pack(
        "Parts.7z",
        &[
            ("one/a.txt", b"one"),
            ("two/a.txt", b"two"),
            ("three.txt", b"three"),
        ],
    );
    let hash = |path: &str, from: &[u8]| json!({"path": path, "md5": md5_of(from)});
    let only = |from: &[u8]| json!({"hashes": [hash("a.txt", from)]});
    let id = world.add(
        json!([
            with(member("Part", 1, &archive), only(b"two")),
            with(member("Part", 1, &archive), only(b"one")),
            with(member("Part", 1, &archive), only(b"three")),
            with(
                member("Some", 1, &archive),
                json!({"hashes": [hash("a.txt", b"one"), hash("b.txt", b"gone")]})
            ),
            with(member("None", 1, &archive), only(b"gone")),
        ]),
        json!({}),
        &[],
    );
    let names = world.store.collection(&id).unwrap().into_iter();
    let names: Vec<_> = names.map(|member| member.name).collect();
    assert_eq!(names, ["Part", "Part (2)", "Part (3)", "Some", "None"]);
    world.put(&id, 0, &archive);
    fs::remove_file(&archive).unwrap();
    assert_eq!(world.states(&id)[1..], [State::Ready; 4]);
    for at in [1, 2] {
        world.install(&id, at, None).unwrap();
    }
    world.create(&id, "Parts");
    assert_eq!(
        world.order("Parts"),
        ["Part 1.0", "Part (2) 1.0", "Part (3) 1.0"]
    );
    assert_eq!(world.result("Parts")["a.txt"], b"three");
    assert_eq!(world.count("archives"), 2);

    let notes = world.install(&id, 3, None).unwrap().notes;
    assert!(notes[0].contains("lacks 1 of the files") && notes[0].contains("“b.txt”"));
    assert_eq!(code(world.install(&id, 4, None)), "OTHER_ARCHIVE");
}

#[test]
fn bundled_mods_come_from_the_collection_only() {
    let mut world = World::new();
    let old = world.pack("old.zip", &[("Old/Data/textures/old.dds", b"old")]);
    let old = fs::read(old).unwrap();
    let bundle = |name: &str, folder: &str| json!({"name": name, "source": {"type": "bundle", "fileExpression": folder}});
    let id = world.add(
        json!([
            bundle("New", "Bundled - New v1.0"),
            bundle("Old", "old.7z"),
            bundle("Gone", "Bundled - Gone"),
            bundle("Outside", "../patches"),
            with(bundle("Beside", "Bundled - ENB"), json!({"details": {"type": "enb"}})),
            with(bundle("Not ours", "Bundled - ENB"), json!({
                "details": {"type": "enb"}, "hashes": [{"path": "d3d11.dll", "md5": md5_of(b"dll")}],
            })),
            with(bundle("Both", "Bundled - ENB"), json!({
                "details": {"type": "dinput"}, "hashes": [
                    {"path": "d3d11.dll", "md5": md5_of(b"dll")},
                    {"path": r"Data\shaders\enb.txt", "md5": md5_of(b"shader")},
                ],
            })),
        ]),
        json!({}),
        &[
            ("bundled/Bundled - New v1.0/Wrapper/deep/new.txt", b"new"),
            ("bundled/Bundled - New v1.0/New.esp", &plugin(0, &[])),
            ("bundled/Bundled - New v1.0 too/other.txt", b"other"),
            ("bundled/old.7z", &old),
            ("bundled/Bundled - ENB/d3d11.dll", b"dll"),
            ("bundled/Bundled - ENB/Data/shaders/enb.txt", b"shader"),
            ("patches/secret.txt", b"secret"),
        ],
    );
    let mut install = |at| world.install(&id, at, None);
    let new = install(0).unwrap().variant_id;
    assert_eq!(install(0).unwrap().variant_id, new);
    let old = install(1).unwrap().variant_id;
    for at in [2, 3] {
        assert_eq!(code(install(at)), "BAD_COLLECTION");
    }
    let beside = [4, 5, 6].map(|at| {
        let done = install(at).unwrap();
        assert_eq!(done.notes, [""; 0]);
        done.variant_id
    });
    assert_eq!(
        world.paths(&new),
        ["New.esp", "Wrapper/deep/new.txt"],
        "just as they are"
    );
    assert_eq!(world.paths(&old), ["textures/old.dds"]);
    let all = ["Root/d3d11.dll", "shaders/enb.txt"];
    let beside = beside.map(|id| world.paths(&id));
    assert_eq!(beside, [&all[..], &all[..1], &all[..]]);
}

#[test]
fn other_games_and_damaged_collections_are_refused() {
    let mut world = World::new();
    let zip = world.pack("mod.zip", &[("a.txt", b"a")]);
    let add =
        |world: &mut World, path: &Path| code(world.store.add_collection(path, None, |_| true));
    assert_eq!(add(&mut world, &zip), "NOT_COLLECTION");
    let game = json!({"info": {"domainName": "fallout4"}});
    let other = world.try_add("collection.zip", json!([]), game, &[]);
    assert_eq!(code(other), "WRONG_GAME");
    let info = r#"{"info":{"domainName":"skyrimspecialedition"}"#;
    let deep = format!("{info},\"mods\":{}", "[".repeat(1_000_001));
    let many = format!("{info},\"mods\":[{}{{}}]}}", "{},".repeat(10_000));
    for (content, expected) in [
        ("", "BAD_COLLECTION"),
        ("{\"info\":", "BAD_COLLECTION"),
        ("[1,2]", "BAD_COLLECTION"),
        ("\u{0}", "BAD_COLLECTION"),
        (&format!("{info},\"mods\":{{}}}}"), "BAD_COLLECTION"),
        (&deep, "ZIP_LIMIT"),
        (&many, "ZIP_LIMIT"),
    ] {
        let path = world.pack("collection.zip", &[("collection.json", content.as_bytes())]);
        assert_eq!(add(&mut world, &path), expected);
    }
    let escape = world.pack(
        "collection.zip",
        &[("collection.json", b"{}"), ("../a", b"")],
    );
    assert_eq!(add(&mut world, &escape), "UNSAFE_ENTRY");
    assert_eq!((world.count("archives"), world.count("staging")), (0, 0));

    // What only looks odd is made to fit.
    let odd = json!([
        {"name": "\u{0}\u{7}", "version": null, "author": "x".repeat(500), "phase": 2, "optional": null,
         "source": {"type": "nexus", "modId": "12", "fileId": -5}},
        {"name": "Link", "domainName": "../evil", "source": {"type": "nexus", "modId": 1, "fileId": 2}},
        {"name": "Script", "source": {"type": "browse", "url": "javascript:alert(1)"}},
        {"name": "File", "source": {"type": "direct", "url": "file:///C:/Windows"}},
        {"name": "Other game", "domainName": "skyrim", "source": {"type": "nexus", "modId": 1, "fileId": 2}},
        {"name": "Hash", "source": {"type": "manual", "md5": "not one"}, "hashes": [{"path": "../../x", "md5": md5_of(b"a")}]},
    ]);
    let id = world.add(odd, json!({"pluginRules": {"plugins": [{"name": "[.*]"}, {"name": "A.esp", "after": ["b/c.esp"]}]}}), &[]);
    let members = world.store.collection(&id).unwrap();
    let first = &members[0];
    assert_eq!(
        (&*first.name, &*first.version, first.author.len()),
        ("Mod", "1", 80)
    );
    let page = |game: &str, number: u32, file: &str| Origin::Page {
        address: format!("https://www.nexusmods.com/{game}/mods/{number}?tab=files{file}"),
    };
    assert_eq!(first.origin, page("skyrimspecialedition", 12, ""));
    for member in &members[1..4] {
        assert_eq!(member.origin, Origin::Unknown, "{}", member.name);
    }
    assert_eq!(members[4].origin, page("skyrim", 1, "&file_id=2"));
    assert_eq!(code(world.install(&id, 5, Some(&zip))), "INSTALLER");
    assert_eq!(
        code(
            world
                .store
                .use_collection(&id, Place::New { name: "Odd".into() })
        ),
        "NOTHING_INSTALLED"
    );
    let rules = world.store.manifest(&id).unwrap().plugin_rules;
    assert!(rules.plugins.len() == 1 && rules.plugins[0].after.is_empty());
}

#[test]
fn an_installer_that_changed_is_named() {
    let mut world = World::new();
    let forest: Files = &[
        ("fomod/ModuleConfig.xml", FOREST),
        ("00 Core/Forest.esp", b"plugin"),
        ("2K/textures/bark.dds", b"small"),
        ("4K/textures/bark.dds", b"large"),
        ("Extra/Readme.txt", b"read me"),
        ("Extra/Shared.ini", b"shared"),
    ];
    let archive = world.pack("Forest.zip", forest);
    let plain = world.pack("Plain.zip", &[("textures/bark.dds", b"small")]);
    let choices = |size: &str, patches: Value| {
        json!({"choices": {"type": "fomod", "options": [
            {"name": "Textures", "groups": [{"name": "Size", "choices": [{"name": size, "idx": 5}]}]},
            {"name": "Patches", "groups": [{"name": "Patches", "choices": patches}]},
        ]}})
    };
    let id = world.add(
        json!([
            with(member("Fits", 1, &archive), choices("2K", json!([]))),
            with(member("Gone", 1, &archive), choices("8K", json!([]))),
            with(
                member("Refused", 1, &archive),
                choices("2K", json!([{"name": "Pine", "idx": 0}]))
            ),
            member("Unknown", 1, &archive),
            with(member("Plain", 2, &plain), choices("2K", json!([]))),
        ]),
        json!({}),
        &[],
    );
    world.put(&id, 0, &archive);
    for (at, name) in [
        (1, "“8K”"),
        (2, "“Pine”"),
        (3, "what it suggests"),
        (4, "an installer that this archive does not have"),
    ] {
        let archive = (at == 4).then_some(&*plain);
        let notes = world.install(&id, at, archive).unwrap().notes;
        assert!(notes.len() == 1 && notes[0].contains(name), "{notes:?}");
    }
}

/// Two revisions of a collection, the second with these changes: Leaf and Moss are new versions,
/// Fern is gone, Reed is new, and Leaf now wins against Moss.
fn revisions(world: &mut World) -> (String, String) {
    let pack = |name: &str, number: &str| {
        let own = format!("textures/{name}.dds");
        let name = format!("{name} {number}");
        world.pack(
            &format!("{name}.zip"),
            &[
                ("textures/shared.dds", name.as_bytes()),
                (&own, name.as_bytes()),
            ],
        )
    };
    let archives = [
        "Leaf 1", "Moss 1", "Fern 1", "Oak 1", "Leaf 2", "Moss 2", "Reed 2",
    ];
    let archives = archives.map(|name| {
        let (name, number) = name.split_once(' ').unwrap();
        pack(name, number)
    });
    let mods = |list: &[(&str, u32, usize)]| {
        let mods = list.iter().map(|&(name, number, at)| {
            let version = json!({"version": if at < 4 { "1" } else { "2" }});
            // Another version is another file on the same page.
            let file = json!({"source": {"fileId": number * 10 + at as u32, "tag": format!("tag {number}")}});
            with(with(member(name, number, &archives[at]), version), file)
        });
        Value::Array(mods.collect())
    };
    let plugins = |list: Value| json!({"plugins": list});
    let old = world.add(
        mods(&[("Leaf", 1, 0), ("Moss", 2, 1), ("Fern", 3, 2), ("Oak", 4, 3)]),
        with(
            plugins(json!([{"name": "a.esp", "enabled": true}, {"name": "b.esp", "enabled": true}, {"name": "c.esp", "enabled": false}])),
            json!({"modRules": [rule(1, 2), rule(2, 3), rule(3, 4)]}),
        ),
        &[],
    );
    for (at, archive) in archives[..4].iter().enumerate() {
        world.put(&old, at, archive);
    }
    let new = world.add(
        mods(&[("Reed", 5, 6), ("Oak", 4, 3), ("Moss", 2, 5), ("Leaf", 1, 4)]),
        with(
            plugins(json!([{"name": "c.esp", "enabled": true}, {"name": "b.esp", "enabled": false}, {"name": "a.esp", "enabled": false}, {"name": "d.esp"}])),
            json!({"modRules": [rule(2, 1), rule(1, 5), rule(5, 4)]}),
        ),
        &[],
    );
    assert_eq!(
        world.states(&new),
        [
            State::Missing,
            State::Installed,
            State::Missing,
            State::Missing
        ],
        "the same file is still installed"
    );
    for (at, archive) in [(0, 6), (2, 5), (3, 4)] {
        world.put(&new, at, &archives[archive]);
    }
    (old, new)
}

#[test]
fn an_update_changes_a_profile_that_nobody_touched() {
    let mut world = World::new();
    let (old, new) = revisions(&mut world);
    assert_eq!(world.create(&old, "Old"), []);
    assert_eq!(world.order("Old"), ["Leaf 1", "Moss 1", "Fern 1", "Oak 1"]);
    let before = world.profile("Old");

    let source = Some(world.target("Old"));
    let name = "Copy".into();
    let copied = Action::Create { name, source };
    world.store.execute(copied).unwrap();

    // Into a copy, which leaves the profile alone.
    let source = world.target("Old");
    let name = "New".to_owned();
    let used = world
        .store
        .use_collection(&new, Place::Copy { name, source })
        .unwrap();
    assert_eq!(used.notes.len(), 1);
    assert_eq!(used.notes[0].names, ["Fern"], "gone from the collection");
    let profile = used
        .workspace
        .profiles
        .iter()
        .find(|p| p.name == "New")
        .unwrap();
    assert_eq!(used.workspace.selected_id.as_ref(), Some(&profile.id));
    assert_eq!(world.order("New"), ["Moss 2", "Leaf 2", "Reed 2", "Oak 1"]);
    let lines = [on("c.esp"), off("b.esp"), off("a.esp"), on("d.esp")];
    assert_eq!(world.lines("New"), lines);
    assert_eq!(world.profile("Old"), before);
    assert_eq!(world.lines("Old"), [on("a.esp"), on("b.esp"), off("c.esp")]);

    // The same for the profile itself and for a copy of it, and a second time changes nothing.
    for name in ["Copy", "Old"] {
        world.update(&new, name);
        let [updated, expected] = [name, "New"].map(|name| world.profile(name));
        assert_eq!(updated.rows, expected.rows, "{name}");
        assert_eq!(updated.policy, expected.policy, "{name}");
    }
    let updated = world.profile("Old");
    assert_eq!(world.update(&new, "Old"), []);
    let again = world.profile("Old");
    assert_eq!((again.rows, again.policy), (updated.rows, updated.policy));
    let profiles = |world: &World, at: usize| world.store.collections().unwrap()[at].profiles.len();
    assert_eq!((profiles(&world, 0), profiles(&world, 1)), (3, 0));

    // Back to the old revision.
    world.update(&old, "Old");
    assert_eq!(world.order("Old"), ["Leaf 1", "Moss 1", "Fern 1", "Oak 1"]);
    assert_eq!(world.profile("Old").policy, before.policy);
}

#[test]
fn an_update_keeps_what_the_user_changed() {
    let mut world = World::new();
    let (old, new) = revisions(&mut world);
    world.create(&old, "Mine");
    let mine = world.pack(
        "Mine.zip",
        &[
            ("textures/shared.dds", b"mine"),
            ("textures/mine.dds", b"mine"),
        ],
    );
    let moss = world.pack(
        "Moss mine.zip",
        &[
            ("textures/shared.dds", b"my moss"),
            ("textures/Moss.dds", b"my moss"),
        ],
    );
    let mine = world.import(&mine, "Mine", "9");
    let moss = world.import(&moss, "Moss", "9");

    // The user's own mod on top, another version of Moss, no Oak, Leaf off, and an own rule and choice.
    let Profile { rows, policy, .. } = world.profile("Mine");
    let ids: Vec<_> = rows.iter().map(|row| row.variant_id.clone()).collect();
    let snapshot = world.store.execute(Action::Load).unwrap();
    let family = |id: &str| {
        snapshot
            .variants
            .iter()
            .find(|v| v.id == id)
            .unwrap()
            .mod_id
            .clone()
    };
    let families = [&*ids[0], &moss, &ids[2], &mine].map(family);
    let [leaf, moss_family, fern, own] = families;
    let leaf_off = Row {
        enabled: false,
        ..row(&ids[0])
    };
    let rules = policy
        .rules
        .into_iter()
        .filter(|rule| rule.after != fern && rule.before != fern);
    let rules = rules.chain([Rule {
        before: own.clone(),
        after: moss_family.clone(),
    }]);
    let overrides = [("textures/shared.dds".to_owned(), moss.clone())].into();
    let policy = Policy {
        rules: rules.collect(),
        overrides,
        hidden: None,
    };
    world.save("Mine", vec![leaf_off, row(&moss), row(&mine)], policy);
    world.set_lines(
        "Mine",
        &[on("mine.esp"), off("a.esp"), on("b.esp"), off("c.esp")],
    );

    let notes = world.update(&new, "Mine");
    let named: Vec<_> = notes.iter().map(|note| &note.names[..]).collect();
    assert_eq!(named, [["Moss"]], "{notes:?}");
    assert!(notes[0].message.contains("Yours stays"));
    let profile = world.profile("Mine");
    let version = |id: &String| {
        let variant = snapshot.variants.iter().find(|v| v.id == *id).unwrap();
        format!("{} {}", variant.name, variant.version)
    };
    let rows = profile
        .rows
        .iter()
        .map(|row| (version(&row.variant_id), row.enabled));
    let mut rows: Vec<_> = rows.collect();
    rows.sort();
    let expected = [
        ("Leaf 2", false),
        ("Mine 9", true),
        ("Moss 9", true),
        ("Reed 2", true),
    ];
    assert_eq!(rows, expected.map(|(name, on)| (name.to_owned(), on)));
    assert!(profile.policy.rules.contains(&Rule {
        before: own,
        after: moss_family.clone(),
    }));
    let turned = Rule {
        before: moss_family.clone(),
        after: leaf.clone(),
    };
    assert!(profile.policy.rules.contains(&turned));
    let gone = Rule {
        before: leaf,
        after: moss_family,
    };
    assert!(!profile.policy.rules.contains(&gone));
    assert_eq!(world.result("Mine")["textures/shared.dds"], b"my moss");
    // a was turned off by the user, b by the new revision, and c came on with it.
    let lines = [
        on("mine.esp"),
        on("c.esp"),
        off("b.esp"),
        off("a.esp"),
        on("d.esp"),
    ];
    let mut found = world.lines("Mine");
    found.sort_by(|a, b| a.name.cmp(&b.name));
    let mut lines = lines.to_vec();
    lines.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(found, lines);
}

#[test]
fn a_choice_ends_with_the_file_that_it_is_about() {
    let mut world = World::new();
    let (old, new) = revisions(&mut world);
    world.create(&old, "Trees");
    let Profile {
        rows, mut policy, ..
    } = world.profile("Trees");
    let shared = "textures/shared.dds";
    let leaf = rows[0].variant_id.clone();
    policy.overrides.insert(shared.into(), leaf);
    world.save("Trees", rows, policy);
    assert_eq!(world.result("Trees")[shared], b"Leaf 1");

    let small = world.pack("Leaf 3.zip", &[("textures/leaf.dds", b"Leaf 3")]);
    let small = world.import(&small, "Leaf", "3");
    world.store.set_collected(&new, 3, Some(&small)).unwrap();
    let notes = world.update(&new, "Trees");
    let named: Vec<_> = notes.iter().map(|note| &note.names[..]).collect();
    assert_eq!(named, [["Fern"], [shared]]);
    assert!(world.profile("Trees").policy.overrides.is_empty());
    assert_eq!(world.result("Trees")[shared], b"Oak 1");
}

#[test]
fn a_new_version_that_nobody_can_download_leaves_the_old_one() {
    let mut world = World::new();
    let (old, new) = revisions(&mut world);
    world.create(&old, "Trees");
    let moss = world.store.collection(&new).unwrap()[2].versions[0].clone();
    world.store.set_collected(&new, 2, None).unwrap();
    let notes = world.update(&new, "Trees");
    let named: Vec<_> = notes.iter().map(|note| &note.names[..]).collect();
    assert_eq!(named, [["Moss"], ["Fern"]]);
    assert!(notes[0].message.contains("old one stays"));
    let mut order = world.order("Trees");
    order.sort();
    assert_eq!(order, ["Leaf 2", "Moss 1", "Oak 1", "Reed 2"]);

    // It still counts as part of the collection, so the new one takes its place later.
    world.store.set_collected(&new, 2, Some(&moss)).unwrap();
    assert_eq!(world.update(&new, "Trees"), []);
    assert_eq!(
        world.order("Trees"),
        ["Moss 2", "Leaf 2", "Reed 2", "Oak 1"]
    );
}

#[test]
fn a_collection_joins_mods_that_a_profile_already_has() {
    let mut world = World::new();
    let (_, new) = revisions(&mut world);
    let mine = world.pack("Mine.zip", &[("textures/shared.dds", b"mine")]);
    let mine = world.import(&mine, "Mine", "9");
    world.save("Default", vec![row(&mine)], Policy::default());
    assert_eq!(world.update(&new, "Default"), []);
    let order = ["Mine 9", "Moss 2", "Leaf 2", "Reed 2", "Oak 1"];
    assert_eq!(world.order("Default"), order, "it goes on top");

    // Taken out by the user, then used again.
    let Profile {
        mut rows, policy, ..
    } = world.profile("Default");
    let gone = rows.remove(1).variant_id;
    let rules = policy.rules.into_iter();
    let snapshot = world.store.execute(Action::Load).unwrap();
    let family = &snapshot
        .variants
        .iter()
        .find(|v| v.id == gone)
        .unwrap()
        .mod_id;
    let rules = rules
        .filter(|rule| rule.before != *family && rule.after != *family)
        .collect();
    let policy = Policy {
        rules,
        overrides: BTreeMap::new(),
        hidden: None,
    };
    world.save("Default", rows, policy);
    assert_eq!(world.update(&new, "Default"), []);
    assert_eq!(
        world.order("Default"),
        ["Mine 9", "Leaf 2", "Reed 2", "Oak 1"]
    );
    let stale = Target {
        revision: 1,
        ..world.target("Default")
    };
    let failure = world
        .store
        .use_collection(&new, Place::Profile { target: stale });
    assert_eq!(code(failure), "STALE_PROFILE");
}

#[test]
fn what_a_mod_brought_comes_back_with_it() {
    let mut world = World::new();
    let (Added { id, .. }, archives) = trees(&mut world, "collection.zip");
    for (at, path) in archives.iter().enumerate() {
        world.put(&id, at, path);
    }
    world.install(&id, 4, None).unwrap();
    world.create(&id, "Trees");
    let before = world.profile("Trees");
    assert!(!before.policy.overrides.is_empty());
    let [base, changes] =
        <[String; 2]>::try_from(world.store.collection(&id).unwrap()[0].versions.clone()).unwrap();
    let snapshot = world.store.execute(Action::Load).unwrap();
    let variant = |v: &&crate::Variant| v.id == base;
    let family = snapshot
        .variants
        .iter()
        .find(variant)
        .unwrap()
        .mod_id
        .clone();

    // Off, and then gone with its rules. No choice can name it in both cases.
    let mut off = before.rows.clone();
    off.iter_mut()
        .filter(|row| row.variant_id == base)
        .for_each(|row| row.enabled = false);
    let mut gone = before.rows.clone();
    gone.retain(|row| row.variant_id != base);
    for rows in [off, gone] {
        let mut policy = Policy {
            overrides: BTreeMap::new(),
            ..before.policy.clone()
        };
        let there = |row: &Row| row.variant_id == base;
        if !rows.iter().any(there) {
            policy
                .rules
                .retain(|rule| rule.before != family && rule.after != family);
        }
        world.save("Trees", rows.clone(), policy);
        assert_eq!(world.update(&id, "Trees"), []);
        let now = world.profile("Trees");
        assert_eq!(now.rows, rows);
        assert!(now.policy.overrides.is_empty());
        assert!(now.rows.iter().any(|row| row.variant_id == changes));
        world.save("Trees", before.rows.clone(), now.policy);
        assert_eq!(world.update(&id, "Trees"), []);
        let mut now = world.profile("Trees").policy;
        now.rules.sort_by_key(|rule| {
            let same = |other: &Rule| other == rule;
            before.policy.rules.iter().position(same)
        });
        assert_eq!(now, before.policy);
    }
    // What the user cleared himself stays that way.
    let policy = Policy {
        overrides: BTreeMap::new(),
        ..before.policy
    };
    world.save("Trees", before.rows, policy.clone());
    for _ in 0..2 {
        world.update(&id, "Trees");
        assert!(world.profile("Trees").policy.overrides.is_empty());
    }
}

#[test]
fn revisions_belong_together_by_their_page_or_else_by_name_and_author() {
    let mut world = World::new();
    let oak = world.pack("Oak.zip", &[("textures/oak.dds", b"oak")]);
    let mut add = |name: &str, page: Option<(&str, u32)>| {
        let info = json!({"name": name, "author": "Ash", "domainName": "skyrimspecialedition",
                          "description": format!("{page:?}")});
        let content = json!({"info": info, "mods": [member("Oak", 1, &oak)]}).to_string();
        let path = world.pack("collection.zip", &[("collection.json", content.as_bytes())]);
        let id = world
            .store
            .add_collection(&path, page, |_| true)
            .unwrap()
            .id;
        // A related one has the same mod already.
        let related = world.states(&id)[0] == State::Installed;
        world.install(&id, 0, Some(&oak)).unwrap();
        // Adding it once more from a file does not make it forget its page.
        world.store.add_collection(&path, None, |_| true).unwrap();
        let one = world.store.collections().unwrap().remove(0);
        assert_eq!(one.slug.as_deref().zip(one.revision), page);
        related
    };
    assert!(!add("Trees", Some(("ab", 1))));
    assert!(add("Renamed", Some(("ab", 2))));
    assert!(!add("Trees", Some(("cd", 1))));
    assert!(add("Trees", None));
    assert!(!add("Rocks", None));
}

#[test]
fn loops_and_contradictions_do_not_stop_a_collection() {
    let mut world = World::new();
    let archives = ["a", "b", "c"].map(|name| {
        let file = format!("{name}.zip");
        world.pack(&file, &[("textures/shared.dds", name.as_bytes())])
    });
    let mods = archives
        .iter()
        .zip(1..)
        .map(|(path, at)| member(&format!("Mod {at}"), at, path));
    let mods = Value::Array(mods.collect());
    let rules = json!({"modRules": [rule(1, 2), rule(2, 1), rule(2, 3), rule(3, 3), rule(1, 9)]});
    let id = world.add(mods.clone(), rules, &[]);
    for (at, path) in archives.iter().enumerate() {
        world.put(&id, at, path);
    }
    let notes = world.create(&id, "Loop");
    assert_eq!(notes[0].names, ["Mod 1", "Mod 2"]);
    assert_eq!(world.order("Loop"), ["Mod 1 1.0", "Mod 2 1.0", "Mod 3 1.0"]);

    // The user wants the opposite of what comes with the next revision.
    let Profile { rows, policy, .. } = world.profile("Loop");
    let turned = |rule: &Rule| Rule {
        before: rule.after.clone(),
        after: rule.before.clone(),
    };
    let [first, second] = &policy.rules[..] else {
        panic!("{:?}", policy.rules);
    };
    let own = Policy {
        rules: vec![first.clone(), turned(second)],
        overrides: BTreeMap::new(),
        hidden: None,
    };
    world.save("Loop", rows, own.clone());
    let next = world.add(
        mods,
        json!({"modRules": [rule(1, 2), rule(2, 3)], "info": {"description": "2"}}),
        &[],
    );
    assert_eq!(world.states(&next), [State::Installed; 3]);
    let notes = world.update(&next, "Loop");
    assert_eq!(notes, [], "the old revision had that rule already");
    assert_eq!(world.profile("Loop").policy, own);
}

#[test]
fn mods_that_conflict_in_a_collection_do_not_work_together() {
    let mut world = World::new();
    let archives = ["a", "b", "c"].map(|name| {
        let file = format!("textures/{name}.dds");
        world.pack(&format!("{name}.zip"), &[(&file, name.as_bytes())])
    });
    let mods = archives
        .iter()
        .zip(1..)
        .map(|(path, at)| member(&format!("Mod {at}"), at, path));
    let mods = Value::Array(mods.collect());
    let conflict = |one: u32, other: u32| {
        let mut conflict = rule(other, one);
        conflict["type"] = "conflicts".into();
        conflict
    };
    // The last mod is not there yet, and the collection does not have a ninth one.
    let rules = [conflict(1, 2), conflict(2, 3), conflict(1, 9)];
    let id = world.add(mods.clone(), json!({"modRules": rules}), &[]);
    let [one, two] = [0, 1].map(|at| world.put(&id, at, &archives[at]));
    assert_eq!(world.create(&id, "First"), []);
    let family = |world: &mut World, version: &str| {
        let all = world.store.execute(Action::Load).unwrap().variants;
        all.into_iter().find(|v| v.id == version).unwrap().mod_id
    };
    let pair = |world: &mut World, one: &str, other: &str| {
        let mut pair = [one, other].map(|id| family(world, id));
        pair.sort();
        let [one, other] = pair;
        (one, other)
    };
    let first = pair(&mut world, &one, &two);
    assert_eq!(world.store.clashes().unwrap(), [first.clone()]);

    // What the user takes back stays away, and only what is new comes.
    world.store.set_clash(&first.0, &first.1, false).unwrap();
    let three = world.put(&id, 2, &archives[2]);
    assert_eq!(world.update(&id, "First"), []);
    let second = pair(&mut world, &two, &three);
    assert_eq!(world.store.clashes().unwrap(), [second.clone()]);
    let rules = json!({"modRules": rules, "info": {"description": "2"}});
    let next = world.add(mods, rules, &[]);
    assert_eq!(world.states(&next), [State::Installed; 3]);
    world.update(&next, "First");
    assert_eq!(world.store.clashes().unwrap(), [second]);
}

#[test]
fn an_export_comes_back_the_same() {
    let mut world = World::new();
    let (Added { id, .. }, archives) = trees(&mut world, "collection.zip");
    for (at, path) in archives.iter().enumerate() {
        world.put(&id, at, path);
    }
    world.install(&id, 4, None).unwrap();
    world.create(&id, "Trees");
    // Three mods of the user: one from a page, one from nowhere, and one that they made.
    let mut sources = archives;
    let mut own = Vec::new();
    let dll = crate::launcher::fixture_of([5, 0, 1]);
    for name in ["Paged", "Lost", "Mine"] {
        let plugin = plugin(0, &["Base.esp"]);
        let esp = format!("Data/{name}.esp");
        let mut files = vec![
            (esp.as_str(), &plugin[..]),
            ("Data/textures/a.dds", name.as_bytes()),
        ];
        // A deployment puts these into a folder, but the mods have them outside.
        files.push(("Data/Elm_KID.ini", name.as_bytes()));
        if name == "Paged" {
            files.push(("Data/SKSE/Plugins/po3_KeywordItemDistributor.dll", &dll));
        } else {
            files.push(("d3d11.dll", name.as_bytes()));
        }
        let files = &files[..];
        let path = world.pack(&format!("{name}.7z"), files);
        let details = Metadata {
            name: name.into(),
            version: "3.1".into(),
            category: "Trees".into(),
            author: "Elm".into(),
        };
        let done = world.store.import_zip(&path, details, |_| true).unwrap();
        own.push(done.variant_id);
        sources.push(path);
    }
    world
        .store
        .set_nexus_source(&own[0], Some((77, None)))
        .unwrap();
    let Profile {
        mut rows,
        mut policy,
        ..
    } = world.profile("Trees");
    rows.extend(own.iter().map(|id| row(id)));
    let off = world.pack("Off.zip", &[("textures/off.dds", b"off")]);
    let details = Metadata {
        name: "Off".into(),
        version: "1".into(),
        category: String::new(),
        author: String::new(),
    };
    let off = world
        .store
        .import_zip(&off, details, |_| true)
        .unwrap()
        .variant_id;
    rows.push(Row {
        enabled: false,
        ..row(&off)
    });
    let kid = "keyworditemdistributor/elm_kid.ini";
    let chosen = ["textures/a.dds", kid].map(|key| (key.to_owned(), own[1].clone()));
    policy.overrides = chosen.into();
    world.save("Trees", rows, policy);
    let mut lines = world.lines("Trees");
    lines.insert(0, crate::plugins::tests::off("Lost.esp"));
    world.set_lines("Trees", &lines);

    let analysis = world.analysis("Trees");
    let target = world.target("Trees");
    let rules = world.store.collected_rules(&target.id).unwrap().remove(0).1;
    let dest = world.dir.path().join("My trees.zip");
    let export = |world: &World, name: &str| {
        let about = Export {
            name: name.into(),
            author: "Elm".into(),
            description: "Mine".into(),
            install_instructions: "Read this".into(),
            bundled: vec![own[2].clone()],
        };
        let (analysis, rules) = (&analysis, rules.clone());
        world
            .store
            .export_collection(&target, analysis, about, rules, &dest, |_| true)
    };
    assert_eq!(code(export(&world, "ab")), "INVALID_NAME");
    let notes = export(&world, "My trees").unwrap();
    let named: Vec<_> = notes.iter().map(|note| note.names.join(" ")).collect();
    assert_eq!(named, ["Paged Lost", "Own Base (changes) Mine"]);
    assert_eq!(code(export(&world, "My trees")), "NAME_TAKEN");
    assert_eq!(world.count("staging"), 0);

    let mut other = World::new();
    let added = other.store.add_collection(&dest, None, |_| true).unwrap();
    assert!(added.notes.is_empty());
    let id = added.id;
    let sums: HashMap<_, _> = sources.iter().map(|path| (md5(path), path)).collect();
    let mods = other.store.manifest(&id).unwrap().mods;
    for (at, entry) in mods.iter().enumerate() {
        let archive = entry.source.md5.as_ref().map(|md5| sums[md5].as_path());
        let done = other.install(&id, at, archive).unwrap();
        assert!(done.notes.is_empty(), "{}: {:?}", entry.title, done.notes);
    }
    assert_eq!(other.create(&id, "Copy"), []);
    assert_eq!(other.result("Copy"), world.result("Trees"));
    assert_eq!(other.result("Copy")["textures/a.dds"], b"Lost");
    assert_eq!(other.result("Copy")[kid], b"Lost");
    assert_eq!(other.result("Copy")["root/d3d11.dll"], b"Mine");
    assert_eq!(other.order("Copy"), world.order("Trees"));
    let plugins = |world: &mut World, name: &str| {
        let (target, analysis) = (world.target(name), world.analysis(name));
        let plugins = world.store.plugins(&target, &analysis, None).unwrap();
        let plugins = plugins
            .into_iter()
            .map(|plugin| (plugin.name, plugin.enabled));
        plugins.collect::<Vec<_>>()
    };
    assert_eq!(plugins(&mut other, "Copy"), plugins(&mut world, "Trees"));
    let profile = other.target("Copy").id;
    assert_eq!(other.store.collected_rules(&profile).unwrap()[0].1, rules);
}

/// Nobody finds these on a page, so others hear what they are.
#[test]
fn an_export_says_what_a_tool_made_on_this_computer() {
    let mut world = World::new();
    let path = world.pack("Oak.zip", &[("textures/oak.dds", b"oak")]);
    let oak = world.import(&path, "Oak", "1");
    world.save("Default", vec![row(&oak)], Policy::default());
    let file = world.dir.path().join("built.nif");
    fs::write(&file, b"built").unwrap();
    let from = crate::runs::Gathered {
        name: "Outfits Output".into(),
        filename: crate::runs::made_from("Outfits"),
        time: 0,
        asked: false,
        game: false,
        stays: false,
    };
    let mesh = "meshes/built.nif".to_owned();
    let files = BTreeMap::from([(mesh.clone(), (mesh.clone(), file, mesh, false))]);
    let target = world.target("Default");
    let made = world
        .store
        .make_version(from, files, Some(&target), &mut |_| true)
        .unwrap();
    for bundled in [vec![], vec![made.variant_id]] {
        let (target, analysis) = (world.target("Default"), world.analysis("Default"));
        let left_out = bundled.is_empty();
        let about = Export {
            name: "Mine".into(),
            author: String::new(),
            description: String::new(),
            install_instructions: String::new(),
            bundled,
        };
        let dest = world.dir.path().join(format!("{left_out}.zip"));
        let rules = PluginRules::default();
        let notes = world
            .store
            .export_collection(&target, &analysis, about, rules, &dest, |_| true)
            .unwrap();
        assert_eq!(notes[0].names, ["Oak"]);
        assert_eq!(notes[1].names, ["Outfits Output"]);
        assert_eq!(notes[1].message.contains("made on this computer"), left_out);
        let id = world
            .store
            .add_collection(&dest, None, |_| true)
            .unwrap()
            .id;
        let entry = world.store.manifest(&id).unwrap().mods.remove(1);
        let said = "Make these files on your own: Files that Outfits wrote";
        assert_eq!(entry.source.instructions == said, left_out);
    }
}

/// The names that Vortex reads. They have to stay as they are.
#[test]
fn an_export_has_the_form_that_vortex_expects() {
    let mut world = World::new();
    let (Added { id, .. }, archives) = trees(&mut world, "collection.zip");
    for (at, path) in archives.iter().enumerate().skip(1) {
        world.put(&id, at, path);
    }
    world.create(&id, "Trees");
    let (target, analysis) = (world.target("Trees"), world.analysis("Trees"));
    let about = Export {
        name: " My trees ".into(),
        author: String::new(),
        description: String::new(),
        install_instructions: String::new(),
        bundled: Vec::new(),
    };
    let dest = world.dir.path().join("out.zip");
    let rules = PluginRules::default();
    let notes = world
        .store
        .export_collection(&target, &analysis, about, rules, &dest, |_| true);
    assert_eq!(notes.unwrap(), []);
    let mut zip = zip::ZipArchive::new(File::open(&dest).unwrap()).unwrap();
    let all: Value = serde_json::from_reader(zip.by_name("collection.json").unwrap()).unwrap();
    assert_eq!(zip.len(), 1);
    assert_eq!(
        all["info"],
        json!({"name": "My trees", "author": "Unknown", "authorUrl": "", "description": "",
               "installInstructions": "", "domainName": "skyrimspecialedition", "gameVersions": []})
    );
    let config = json!({"recommendNewProfile": true, "excludePluginRules": false});
    assert_eq!(all["collectionConfig"], config);
    let mods = all["mods"].as_array().unwrap();
    let names: Vec<_> = mods
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Parts", "Pine", "Forest"]);
    let [parts, pine, forest] = &mods[..] else {
        panic!("{mods:?}");
    };
    let source = &pine["source"];
    assert!(source["type"] == "nexus" && source["modId"] == 4 && source["fileId"] == 40);
    assert!(source["md5"] == md5(&archives[3]) && source["updatePolicy"] == "exact");
    assert!(source["fileSize"].is_u64() && source["fileExpression"] == "Pine");
    assert!(pine["version"] == "1.0" && pine["optional"] == false);
    assert_eq!(pine["domainName"], "skyrimspecialedition");
    assert!(pine.get("choices").is_none() && pine.get("hashes").is_none());
    assert_eq!(
        parts["hashes"],
        json!([
            {"path": "readme.txt", "md5": md5_of(b"words")},
            {"path": r"textures\b.dds", "md5": md5_of(b"parts b")},
            {"path": r"textures\b2.dds", "md5": md5_of(b"parts b")},
        ])
    );
    // All pages and groups, also those that were not shown or have nothing chosen.
    let picked = |name: &str, idx| json!([{"name": name, "idx": idx}]);
    assert_eq!(
        forest["choices"],
        json!({"type": "fomod", "options": [
            {"name": "Textures", "groups": [
                {"name": "Size", "choices": picked("2K", 0)},
                {"name": "Extras", "choices": picked("Snow", 1)},
            ]},
            {"name": "Large textures", "groups": [{"name": "Parallax", "choices": []}]},
            {"name": "Patches", "groups": [{"name": "Patches", "choices": picked("Pine", 0)}]},
        ]})
    );
    let rule = &all["modRules"][0];
    assert_eq!(all["modRules"].as_array().unwrap().len(), 1);
    assert_eq!(rule["type"], "after");
    let repo = json!({"repository": "nexus", "gameId": "skyrimspecialedition", "modId": "2", "fileId": "20"});
    let (source, reference) = (&rule["source"], &rule["reference"]);
    assert_eq!(source["repo"], repo);
    assert_eq!(source["fileMD5"], md5(&archives[1]));
    assert_eq!(source["tag"], forest["source"]["tag"]);
    assert_eq!(reference["tag"], pine["source"]["tag"]);
    assert_eq!(reference["versionMatch"], "1.0");
    let plugins =
        json!([{"name": "Pine.esp", "enabled": true}, {"name": "Pine Patch.esp", "enabled": true}]);
    let listed = all["plugins"].as_array().unwrap();
    assert!(plugins
        .as_array()
        .unwrap()
        .iter()
        .all(|plugin| listed.contains(plugin)));
    assert_eq!(all["pluginRules"], json!({"plugins": [], "groups": []}));
}

/// As many mods as a large collection has. This fills the library by hand, since real archives
/// would mostly measure the drive.
#[test]
fn thousands_of_mods_take_moments() {
    const MODS: usize = 2_000;
    let mut world = World::new();
    let names = |revision: usize| {
        let mods = (0..MODS).map(|at| {
            let number = at + if at % 10 == 0 { revision * MODS } else { 0 };
            json!({
                "name": format!("Mod {at}"), "version": revision.to_string(),
                "domainName": "skyrimspecialedition",
                "source": {"type": "nexus", "modId": at + 1, "fileId": number + 1,
                           "md5": format!("{number:032x}"), "tag": format!("tag {}", at + 1)},
            })
        });
        let rules = (0..MODS as u32).flat_map(|at| {
            let others = [at / 2, at / 3, at / 5, at.saturating_sub(1)];
            others
                .into_iter()
                .filter(move |other| *other != at)
                .map(move |other| rule(other + 1, at + 1))
        });
        let plugins =
            (0..MODS).map(|at| json!({"name": format!("mod {at}.esp"), "enabled": at % 7 != 0}));
        let more = json!({
            "modRules": rules.collect::<Vec<_>>(),
            "plugins": plugins.collect::<Vec<_>>(),
        });
        (Value::Array(mods.collect()), more)
    };
    let timed = |what: &str, start: std::time::Instant| {
        eprintln!("{what}: {:.0?}", start.elapsed());
    };
    let now = std::time::Instant::now;
    let mut ids = Vec::new();
    for revision in 0..2 {
        let (mods, more) = names(revision);
        let start = now();
        let id = world.add(mods, more, &[]);
        timed("add", start);
        world.store.0.execute_batch(&format!(
            "BEGIN;
             WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<{MODS}-1)
             INSERT INTO variants SELECT 'v{revision}-'||i,'mod '||i,'Mod '||i,'{revision}','','' FROM n
             WHERE {revision}=0 OR i%10=0;
             INSERT INTO archives(variant_id,digest,filename,bytes,expanded_bytes,file_count)
             SELECT id,printf('%064x',rowid),id||'.zip',1,3,3 FROM variants WHERE id LIKE 'v{revision}-%';
             INSERT INTO variant_files SELECT id,p,p,'{zeros}',1 FROM variants,
                 (SELECT 'readme.txt' p UNION SELECT 'a' UNION SELECT 'b')
             WHERE id LIKE 'v{revision}-%';
             UPDATE variant_files SET path_key=variant_id||path_key,display_path=variant_id||path_key
             WHERE path_key<>'readme.txt';
             WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<{MODS}-1)
             INSERT OR REPLACE INTO collection_mods SELECT '{id}',i,'v'||iif(i%10=0,{revision},0)||'-'||i,NULL FROM n;
             COMMIT;",
            zeros = "0".repeat(64),
        )).unwrap();
        ids.push(id);
    }
    let start = now();
    assert_eq!(world.store.collections().unwrap().len(), 2);
    timed("list of collections", start);
    let start = now();
    let members = world.store.collection(&ids[0]).unwrap();
    timed("list of mods", start);
    assert!(members
        .iter()
        .all(|member| member.state == State::Installed));
    let start = now();
    assert_eq!(world.create(&ids[0], "Large"), []);
    timed("new profile", start);
    let start = now();
    assert_eq!(world.update(&ids[1], "Large"), []);
    timed("update", start);
    let rows = world.profile("Large").rows;
    assert_eq!(rows.len(), MODS);
    let changed = rows.iter().filter(|row| row.variant_id.starts_with("v1-"));
    assert_eq!(changed.count(), MODS / 10);

    let (target, analysis) = (world.target("Large"), world.analysis("Large"));
    let about = Export {
        name: "Large".into(),
        author: String::new(),
        description: String::new(),
        install_instructions: String::new(),
        bundled: Vec::new(),
    };
    let dest = world.dir.path().join("large.zip");
    let start = now();
    let rules = PluginRules::default();
    world
        .store
        .export_collection(&target, &analysis, about, rules, &dest, |_| true)
        .unwrap();
    timed("export", start);
    let start = now();
    let mut other = World::new();
    let id = other
        .store
        .add_collection(&dest, None, |_| true)
        .unwrap()
        .id;
    timed("add the export", start);
    assert_eq!(other.states(&id).len(), MODS);
}

/// Takes over an MO2 instance with these mods, each with its page and file on Nexus Mods. Its
/// profile "Old" has all of them. Returns their versions.
fn bring(world: &mut World, mods: &[(&str, &str, Files)]) -> Vec<String> {
    let mo2 = world.dir.path().join("MO2");
    let put = |path: String, bytes: &[u8]| {
        let path = mo2.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    };
    put("ModOrganizer.ini".into(), b"[General]\n");
    let list = mods.iter().map(|(name, ..)| format!("+{name}\n"));
    let list: String = list.collect();
    put("profiles/Old/modlist.txt".into(), list.as_bytes());
    for (name, meta, files) in mods {
        put(format!("mods/{name}/meta.ini"), meta.as_bytes());
        for (path, bytes) in *files {
            put(format!("mods/{name}/{path}"), bytes);
        }
    }
    let done = world.store.bring_over(&mo2, &["Old".into()], |_| true);
    let all = done.unwrap().workspace.variants;
    let find = |name: &str| all.iter().find(|v| v.name == name).unwrap().id.clone();
    mods.iter().map(|(name, ..)| find(name)).collect()
}
/// What MO2 writes about a mod.
fn meta(page: u32, file: u32) -> String {
    format!("[General]\nmodid={page}\nversion=1.0\n[installedFiles]\n1\\fileid={file}\nsize=1\n")
}

#[test]
fn a_mod_brought_over_with_the_same_file_id_is_not_downloaded_again() {
    let mut world = World::new();
    let files: Files = &[("textures/a.dds", b"oak"), ("Oak.esp", b"plugin")];
    let archive = world.pack("oak.zip", files);
    let brought = bring(&mut world, &[("Oak", &meta(5, 50), files)]);
    let old = world.profile("Old").rows;
    let no_md5 = json!({"source": {"md5": null}});
    let id = world.add(
        json!([
            member("Oak", 5, &archive),
            with(member("Oak again", 5, &archive), no_md5),
        ]),
        json!({}),
        &[],
    );
    assert_eq!(world.states(&id), [State::Ready; 2]);
    for at in [0, 1] {
        let done = world.install(&id, at, None).unwrap();
        assert!(done.already_imported && done.notes.is_empty());
        assert_eq!(done.variant_id, brought[0]);
    }
    assert_eq!(world.states(&id), [State::Installed; 2]);
    world.create(&id, "Trees");
    assert_eq!(world.result("Trees")["textures/a.dds"], b"oak");
    assert_eq!(world.profile("Old").rows, old);
}

#[test]
fn a_mod_brought_over_only_stands_for_what_it_surely_is() {
    let mut world = World::new();
    let files: Files = &[("textures/a.dds", b"oak"), ("Oak.esp", b"plugin")];
    let archive = world.pack("oak.zip", files);
    let unknown = "[General]\nmodid=6\nversion=1.0\n";
    let brought = bring(
        &mut world,
        &[
            ("Oak", &meta(5, 50), files),
            // The same name and version as in the collection, but nobody knows which file it is.
            ("Ash", unknown, &[("ash.dds", b"ash")]),
        ],
    );
    let old = world.profile("Old").rows;
    let list = |a: &[u8]| {
        json!({"hashes": [
            {"path": "Textures\\A.dds", "md5": md5_of(a).to_uppercase()},
            {"path": "Oak.esp", "md5": md5_of(b"plugin")},
        ]})
    };
    let oak = |name: &str, more: Value| with(member(name, 5, &archive), more);
    // As large as the files that were brought over, which says nothing about them.
    let other_file = json!({"source": {"fileId": 51, "fileSize": 9}});
    let id = world.add(
        json!([
            oak("Listed", list(b"oak")),
            oak("Other contents", list(b"elm")),
            oak(
                "Fewer files",
                json!({"hashes": [{"path": "Oak.esp", "md5": md5_of(b"plugin")}]})
            ),
            oak(
                "Chosen",
                json!({"choices": {"type": "fomod", "options": []}})
            ),
            oak("Changed", json!({"patches": {"Oak.esp": "00000000"}})),
            oak("Oak", other_file),
            oak("Other page", json!({"source": {"modId": 7}})),
            member("Ash", 6, &archive),
        ]),
        json!({}),
        &[],
    );
    let mut states = [State::Missing; 8];
    // Only their MD5s can tell, which the installation works out.
    states[0] = State::Ready;
    states[1] = State::Ready;
    assert_eq!(world.states(&id), states);
    for at in 1..8 {
        assert_eq!(code(world.install(&id, at, None)), "NOT_DOWNLOADED", "{at}");
    }
    states[1] = State::Missing;
    assert_eq!(world.states(&id), states, "so that it can be downloaded");
    assert_eq!(world.install(&id, 0, None).unwrap().variant_id, brought[0]);
    states[0] = State::Installed;
    assert_eq!(world.states(&id), states);

    // The download becomes a version of its own.
    let fewer = world.put(&id, 2, &archive);
    assert_ne!(fewer, brought[0]);
    assert_eq!(world.paths(&fewer), ["Oak.esp"]);
    assert_eq!(world.paths(&brought[0]).len(), 2);
    assert_eq!(world.profile("Old").rows, old);
}

#[test]
fn a_mod_brought_over_goes_beside_the_game_only_if_its_files_are_there() {
    let mut world = World::new();
    let files: Files = &[("d3d11.dll", b"dll"), ("enbseries/a.fx", b"fx")];
    let rooted: Files = &[("Root/d3d11.dll", b"dll"), ("Root/enbseries/a.fx", b"fx")];
    let archive = world.pack("enb.zip", files);
    let brought = bring(
        &mut world,
        &[
            ("ENB", &meta(5, 50), files),
            ("ENB in Root", &meta(6, 60), rooted),
        ],
    );
    let list = json!([
        {"path": "d3d11.dll", "md5": md5_of(b"dll")},
        {"path": "enbseries\\a.fx", "md5": md5_of(b"fx")},
    ]);
    let kind = |page: u32, kind: &str, hashes: &Value| {
        let more = json!({"details": {"type": kind}, "hashes": hashes});
        with(member(kind, page, &archive), more)
    };
    let none = json!([]);
    let id = world.add(
        json!([
            kind(5, "enb", &none),
            kind(5, "dinput", &none),
            kind(5, "enb", &list),
            kind(6, "enb", &list),
        ]),
        json!({}),
        &[],
    );
    for at in 0..3 {
        assert_eq!(code(world.install(&id, at, None)), "NOT_DOWNLOADED", "{at}");
    }
    let mut states = [State::Missing; 4];
    states[3] = State::Ready;
    assert_eq!(world.states(&id), states);
    assert_eq!(world.install(&id, 3, None).unwrap().variant_id, brought[1]);

    for at in 0..2 {
        let own = world.put(&id, at, &archive);
        assert_ne!(own, brought[0]);
        assert_eq!(world.paths(&own), ["Root/d3d11.dll", "Root/enbseries/a.fx"]);
    }
}
