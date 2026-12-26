//! Exercise the public profile data API like the desktop adapter. Every test
//! owns its game files and compares actual bytes across independent profiles.
use atrium_storage::profile_data::{export, folder, import, summary, Group, ProfileData};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use tempfile::{tempdir, TempDir};

const FIRST: &str = "default";
const SECOND: &str = "2eb106b95400406b85467652dbffab72";

struct Workspace {
    _tmp: TempDir,
    library: PathBuf,
    input: PathBuf,
    output: PathBuf,
}
impl Workspace {
    fn new() -> Self {
        let tmp = tempdir().unwrap();
        let library = tmp.path().join("test.library");
        let input = tmp.path().join("input");
        let output = tmp.path().join("output");
        for dir in [&library, &input, &output] {
            fs::create_dir(dir).unwrap()
        }
        Self {
            _tmp: tmp,
            library,
            input,
            output,
        }
    }
    fn dir(&self, id: &str, group: Group) -> PathBuf {
        folder(&self.library, id, group).unwrap()
    }
    fn add(&self, path: &str, body: &[u8]) {
        let path = self.input.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    fn copy(&self, id: &str, group: Group) -> ProfileData {
        import(&self.library, id, group, &self.input).unwrap()
    }
}
fn totals(data: &ProfileData, group: Group) -> (usize, u64) {
    assert_eq!(data.groups.len(), 4);
    let g = data.groups.iter().find(|row| row.group == group).unwrap();
    (g.files, g.bytes)
}
fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn collect(root: &Path, path: &Path, tree: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let kind = entry.file_type().unwrap();
            assert!(!kind.is_symlink());
            if kind.is_dir() {
                collect(root, &path, tree)
            } else {
                tree.insert(
                    path.strip_prefix(root).unwrap().to_owned(),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut tree = BTreeMap::new();
    collect(root, root, &mut tree);
    tree
}

#[test]
fn switching_profiles_never_shares_saves_settings_plugin_lists_or_generated_files() {
    let w = Workspace::new();
    let groups = [
        (Group::Saves, "slot.ess"),
        (Group::Ini, "Skyrim.ini"),
        (Group::Plugins, "plugins.txt"),
        (Group::Output, "meshes/generated.nif"),
    ];
    let a = summary(&w.library, FIRST).unwrap();
    let b = summary(&w.library, SECOND).unwrap();
    assert_ne!(a.folder, b.folder);
    for (group, _) in groups {
        assert_eq!(totals(&a, group), (0, 0));
        assert_eq!(totals(&b, group), (0, 0));
    }
    for (id, text) in [(FIRST, b"profile A"), (SECOND, b"profile B")] {
        for (group, filename) in groups {
            w.add(filename, text);
            w.copy(id, group);
            fs::remove_file(w.input.join(filename)).unwrap();
        }
    }
    for (group, filename) in groups {
        let left = w.dir(FIRST, group).join(filename);
        let right = w.dir(SECOND, group).join(filename);
        assert_eq!(fs::read(&left).unwrap(), b"profile A");
        assert_eq!(fs::read(&right).unwrap(), b"profile B");
        fs::write(&right, b"edited").unwrap();
        assert_eq!(fs::read(&left).unwrap(), b"profile A");
        assert_eq!(totals(&summary(&w.library, FIRST).unwrap(), group), (1, 9));
        assert_eq!(totals(&summary(&w.library, SECOND).unwrap(), group), (1, 6));
    }
}

#[test]
fn named_groups_filter_the_same_source_and_preserve_exact_bytes() {
    let w = Workspace::new();
    let entries = &[
        ("Save01.EsS", b"\0\x85F".as_slice()),
        ("Save01.SKSE", b"SKSE"),
        ("skyrim.ini", b"abc"),
        ("SKYRIMPREFS.ini", b"\xff\xfe"),
        ("SkyrimCustom.INI", b"Z"),
        ("plugins.TXT", b"*test.esp\r\n"),
        ("LoadOrder.txt", b"test.esp"),
        ("slot.ess.bak", b"x"),
        ("tools.ini", b"y"),
        ("modlist.txt", b"z"),
        ("notes.txt", b"unrelated"),
    ];
    for (path, body) in entries {
        w.add(path, body)
    }
    let original = files(&w.input);
    for (group, indexes) in [
        (Group::Saves, 0..2),
        (Group::Ini, 2..5),
        (Group::Plugins, 5..7),
    ] {
        let selected = &entries[indexes];
        let info = w.copy(FIRST, group);
        let expected_bytes = selected.iter().map(|(_, b)| b.len() as u64).sum();
        assert_eq!(totals(&info, group), (selected.len(), expected_bytes));
        let dir = w.dir(FIRST, group);
        assert_eq!(files(&dir).len(), selected.len());
        for (name, body) in selected {
            assert_eq!(fs::read(dir.join(name)).unwrap(), *body)
        }
    }
    assert_eq!(files(&w.input), original);
    assert_eq!(
        totals(&summary(&w.library, FIRST).unwrap(), Group::Output),
        (0, 0)
    );
}

#[test]
fn export_produces_a_copy_under_a_fresh_child_and_preserves_prior_exports() {
    let w = Workspace::new();
    w.add("Meshes/trees/oak.nif", b"tree");
    w.add("textures/Oak.dds", b"texture");
    w.add("notes.txt", b"note");
    let original = files(&w.input);
    let data = w.copy(FIRST, Group::Output);
    assert_eq!(totals(&data, Group::Output), (3, 15));
    let dir = w.dir(FIRST, Group::Output);
    assert_eq!(files(&dir), original);
    fs::write(w.output.join("notes.txt"), b"untouched").unwrap();
    export(&w.library, FIRST, Group::Output, &w.output).unwrap();
    let children: Vec<_> = fs::read_dir(&w.output)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    assert_eq!(children.len(), 1);
    let child = &children[0];
    assert_eq!(files(child), original);
    fs::write(child.join("notes.txt"), b"external").unwrap();
    assert_eq!(files(&dir), original);
    // Both refusing an existing name and allocating another fresh child are
    // valid. Neither may modify an earlier export or the destination's files.
    let _ = export(&w.library, FIRST, Group::Output, &w.output);
    assert_eq!(fs::read(child.join("notes.txt")).unwrap(), b"external");
    assert_eq!(fs::read(w.output.join("notes.txt")).unwrap(), b"untouched");
    assert_eq!(files(&w.input), original);
}

#[test]
fn a_conflict_anywhere_prevents_publishing_other_files_in_the_batch() {
    let w = Workspace::new();
    let dir = w.dir(FIRST, Group::Saves);
    fs::write(dir.join("slot.ess"), b"mine").unwrap();
    w.add("first.ess", b"first");
    w.add("SLOT.ESS", b"replace");
    w.add("last.ess", b"last");
    let previous = files(&dir);
    let source = files(&w.input);
    assert!(import(&w.library, FIRST, Group::Saves, &w.input).is_err());
    assert_eq!(files(&dir), previous);
    assert_eq!(files(&w.input), source);
}

#[test]
fn output_cannot_merge_file_and_directory_paths() {
    let w = Workspace::new();
    let dir = w.dir(FIRST, Group::Output);
    fs::write(dir.join("meshes"), b"file").unwrap();
    let before = files(&dir);
    w.add("other.txt", b"valid");
    w.add("meshes/tree.nif", b"would require a folder");
    assert!(import(&w.library, FIRST, Group::Output, &w.input).is_err());
    assert_eq!(files(&dir), before);
}

#[test]
fn invalid_ids_and_transfers_crossing_the_library_boundary_are_refused() {
    let w = Workspace::new();
    for id in [
        "",
        "..",
        ".",
        "../outside",
        "other/profile",
        "a\\b",
        "/tmp",
        "C:drive",
        "NUL",
    ] {
        assert!(summary(&w.library, id).is_err(), "{id}");
        assert!(folder(&w.library, id, Group::Saves).is_err(), "{id}");
    }
    let source = w.dir(SECOND, Group::Output);
    fs::write(source.join("notes.txt"), b"other profile").unwrap();
    let dest = w.dir(FIRST, Group::Output);
    for path in [w.library.parent().unwrap(), &w.library, &source, &dest] {
        assert!(import(&w.library, FIRST, Group::Output, path).is_err());
        assert!(export(&w.library, SECOND, Group::Output, path).is_err());
    }
    assert!(files(&dest).is_empty());
    assert_eq!(files(&source).len(), 1);
    assert_eq!(
        fs::read(source.join("notes.txt")).unwrap(),
        b"other profile"
    );
}

#[cfg(unix)]
#[test]
fn unsafe_output_name_or_windows_alias_aborts_before_publishing() {
    for path in ["CON.txt", "a:b", "nested\\file", "bad."] {
        let w = Workspace::new();
        w.add("safe.txt", b"safe");
        // Some macOS filesystems refuse names with a colon outright.
        if fs::write(w.input.join(path), b"bad").is_err() {
            continue;
        }
        assert!(
            import(&w.library, FIRST, Group::Output, &w.input).is_err(),
            "{path}"
        );
        assert!(files(&w.dir(FIRST, Group::Output)).is_empty());
    }
    let w = Workspace::new();
    w.add("a.txt", b"ascii");
    w.add("ａ.txt", b"wide");
    if fs::read_dir(&w.input).unwrap().count() == 2 {
        assert!(import(&w.library, FIRST, Group::Output, &w.input).is_err());
        assert!(files(&w.dir(FIRST, Group::Output)).is_empty());
    }
}

#[cfg(unix)]
#[test]
fn symlinks_in_sources_or_profile_parents_never_reach_the_other_profile() {
    use std::os::unix::fs::symlink;
    let w = Workspace::new();
    let other = w.dir(SECOND, Group::Output);
    fs::write(other.join("file.txt"), b"untouched").unwrap();
    let first = w.dir(FIRST, Group::Output);
    w.add("safe.txt", b"ok");
    symlink(&other, w.input.join("subfolder")).unwrap();
    assert!(import(&w.library, FIRST, Group::Output, &w.input).is_err());
    assert!(files(&first).is_empty());
    fs::remove_file(w.input.join("subfolder")).unwrap();
    symlink(other.join("file.txt"), w.input.join("link.txt")).unwrap();
    assert!(import(&w.library, FIRST, Group::Output, &w.input).is_err());
    assert!(files(&first).is_empty());
    fs::remove_file(w.input.join("link.txt")).unwrap();
    fs::remove_dir(&first).unwrap();
    symlink(&other, &first).unwrap();
    assert!(folder(&w.library, FIRST, Group::Output).is_err());
    assert!(import(&w.library, FIRST, Group::Output, &w.input).is_err());
    assert!(export(&w.library, FIRST, Group::Output, &w.output).is_err());
    assert_eq!(files(&other).len(), 1);
    assert_eq!(fs::read(other.join("file.txt")).unwrap(), b"untouched");
}
