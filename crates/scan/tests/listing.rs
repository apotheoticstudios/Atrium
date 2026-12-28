//! Lists and compares real folders.
use atrium_scan::{changes, list, Change, Changes, Kind, Listing, Numbers};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    thread::sleep,
    time::{Duration, UNIX_EPOCH},
};
use tempfile::TempDir;

struct Lab {
    _dir: TempDir,
    root: PathBuf,
}

impl Lab {
    fn new(files: &[&str]) -> Self {
        let dir = TempDir::new().unwrap();
        // On Windows, only the complete form reaches long paths.
        let root = fs::canonicalize(dir.path()).unwrap().join("game");
        fs::create_dir(&root).unwrap();
        let lab = Self { _dir: dir, root };
        for path in files {
            lab.write(path, path);
        }
        lab
    }

    fn at(&self, path: &str) -> PathBuf {
        let mut full = self.root.clone();
        full.extend(path.split('/'));
        full
    }

    fn write(&self, path: &str, text: &str) {
        fs::create_dir_all(self.at(path).parent().unwrap()).unwrap();
        fs::write(self.at(path), text).unwrap();
    }

    /// Waits until a further change certainly gets another time.
    fn list(&self) -> Listing {
        sleep(Duration::from_millis(150));
        list(&self.root, |_| false, |_| true).unwrap()
    }
}

fn paths(listing: &Listing) -> Vec<String> {
    listing.files().map(|(path, _)| path).collect()
}

fn gaps(listing: &Listing) -> Vec<(&str, bool)> {
    let gaps = listing.gaps.iter();
    gaps.map(|gap| (&*gap.path, gap.error.is_some())).collect()
}

fn only<'a, 'b>(changes: &'b Changes<'a>) -> &'b Change<'a> {
    assert!(changes.certain);
    assert_eq!(changes.list.len(), 1, "{changes:?}");
    &changes.list[0]
}

#[cfg(unix)]
fn link_folder(to: &Path, link: &Path) {
    std::os::unix::fs::symlink(to, link).unwrap();
}
#[cfg(windows)]
fn link_folder(to: &Path, link: &Path) {
    // Unlike a symbolic link, a junction needs no special rights. mklink does not know `\\?\`.
    let plain = |path: &Path| path.to_str().unwrap().replacen(r"\\?\", "", 1);
    let done = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J", &plain(link), &plain(to)])
        .status()
        .unwrap();
    assert!(done.success());
}

#[test]
fn every_file_is_listed_with_what_the_folder_knows() {
    let lab = Lab::new(&[
        "SkyrimSE.exe",
        "Data/Skyrim.esm",
        "Data/Textures/Stein.dds",
        "Data/meshes/\u{E9}\u{1F5FF}.nif",
    ]);
    fs::create_dir_all(lab.at("Data/empty/empty")).unwrap();
    lab.write("Data/nothing.txt", "");
    let before = fs::metadata(lab.at("Data/Skyrim.esm")).unwrap();
    let listing = lab.list();
    assert_eq!(
        paths(&listing),
        [
            "SkyrimSE.exe",
            "Data/Skyrim.esm",
            "Data/nothing.txt",
            "Data/Textures/Stein.dds",
            "Data/meshes/\u{E9}\u{1F5FF}.nif",
        ]
    );
    assert_eq!(listing.gaps, []);
    // As on every drive that Skyrim is normally on. Most other tests need it too.
    assert!(listing.numbers != Numbers::None && listing.change_times);
    for (path, file) in listing.files() {
        let size = if path.ends_with("nothing.txt") {
            0
        } else {
            path.len() as u64
        };
        assert_eq!((file.size, file.link), (size, false), "{path}");
        assert!(file.changed.is_some() && file.number.is_some(), "{path}");
    }
    let written = before
        .modified()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap();
    let from_1601 = 116_444_736_000_000_000 + (written.as_nanos() / 100) as i64;
    assert_eq!(listing.folders["Data"][0].written, from_1601);

    let again = lab.list();
    let same = changes(&listing, &again);
    assert_eq!((same.list, same.unchanged, same.certain), (vec![], 5, true));
    assert_eq!(listing, again);
}

/// Windows puts fewer than 300 of these into one answer.
#[test]
fn a_folder_with_many_files_is_listed_completely() {
    let names = (0..1000).map(|at| format!("Data/{}{at:03}", "x".repeat(60)));
    let names: Vec<_> = names.collect();
    let lab = Lab::new(&names.iter().map(|name| &**name).collect::<Vec<_>>());
    assert_eq!(paths(&lab.list()), names);
}

#[test]
fn an_empty_folder_and_things_that_are_no_folder() {
    let lab = Lab::new(&[]);
    let mut told = Vec::new();
    let empty = list(
        &lab.root,
        |_| false,
        |found| {
            told.push(found);
            true
        },
    );
    let empty = empty.unwrap();
    assert!(empty.folders.is_empty() && empty.gaps.is_empty());
    assert_eq!(told.last(), Some(&0));

    lab.write("file", "");
    link_folder(&lab.root, &lab.root.with_file_name("link"));
    let code = |path: &Path| list(path, |_| false, |_| true).unwrap_err().code;
    assert_eq!(code(&lab.at("file")), "INVALID_FOLDER");
    assert_eq!(code(&lab.root.with_file_name("link")), "INVALID_FOLDER");
    assert_eq!(
        code(&lab.root.with_file_name("link").join("")),
        "INVALID_FOLDER"
    );
    assert_eq!(code(&lab.at("missing")), "UNREADABLE_FOLDER");
}

#[test]
fn a_change_with_the_old_date_set_back_is_noticed() {
    let lab = Lab::new(&["Data/Mod.esp", "Data/other"]);
    let earlier = lab.list();
    let date = fs::metadata(lab.at("Data/Mod.esp"))
        .unwrap()
        .modified()
        .unwrap();
    let file = File::options()
        .write(true)
        .open(lab.at("Data/Mod.esp"))
        .unwrap();
    std::io::Write::write_all(&mut &file, b"DATA/MOD.ESP").unwrap();
    file.set_modified(date).unwrap();
    drop(file);
    let later = lab.list();
    let changes = changes(&earlier, &later);
    let change = only(&changes);
    let Kind::Changed(differs) = change.kind else {
        panic!("{change:?}")
    };
    assert!(differs.changed && !differs.size && !differs.written && !differs.number);
    assert_eq!(
        (&*change.path, change.read, changes.unchanged),
        ("Data/Mod.esp", true, 1)
    );
}

#[test]
fn another_file_of_the_same_size_and_date_is_noticed() {
    let lab = Lab::new(&["Data/Mod.esp"]);
    let new = lab.root.with_file_name("new");
    fs::write(&new, "data/mod.esp").unwrap();
    let date = fs::metadata(lab.at("Data/Mod.esp"))
        .unwrap()
        .modified()
        .unwrap();
    File::options()
        .write(true)
        .open(&new)
        .unwrap()
        .set_modified(date)
        .unwrap();
    let earlier = lab.list();
    // Many tools keep the old file under another name.
    fs::rename(lab.at("Data/Mod.esp"), lab.at("Data/Mod.esp.bak")).unwrap();
    fs::rename(new, lab.at("Data/Mod.esp")).unwrap();
    let later = lab.list();
    let changes = changes(&earlier, &later);
    assert!(changes.certain);
    let [replaced, backup] = &changes.list[..] else {
        panic!("{changes:?}")
    };
    let Kind::Changed(differs) = replaced.kind else {
        panic!("{replaced:?}")
    };
    assert!(differs.number && !differs.size && !differs.written && replaced.read);
    assert_eq!(replaced.path, "Data/Mod.esp");
    let from = "Data/Mod.esp".to_owned();
    assert_eq!(
        (&*backup.path, &backup.kind),
        ("Data/Mod.esp.bak", &Kind::Moved { from })
    );
}

#[test]
fn files_and_folders_with_another_name_are_recognised() {
    let lab = Lab::new(&["Data/a/1.nif", "Data/a/b/2.nif", "Data/3.nif", "Data/4.nif"]);
    let earlier = lab.list();
    fs::rename(lab.at("Data/a"), lab.at("Data/c")).unwrap();
    fs::rename(lab.at("Data/3.nif"), lab.at("Data/c/5.nif")).unwrap();
    let later = lab.list();
    let changes = changes(&earlier, &later);
    let moved: Vec<_> = changes
        .list
        .iter()
        .map(|change| match &change.kind {
            Kind::Moved { from } => (&*change.path, &**from),
            _ => panic!("{change:?}"),
        })
        .collect();
    assert_eq!(
        moved,
        [
            ("Data/c/1.nif", "Data/a/1.nif"),
            ("Data/c/5.nif", "Data/3.nif"),
            ("Data/c/b/2.nif", "Data/a/b/2.nif")
        ]
    );
    // Nothing happened to files in a folder with a new name.
    assert!(!changes.list[0].read && !changes.list[2].read);
    assert_eq!(changes.unchanged, 1);
}

#[test]
fn another_spelling_is_the_same_file() {
    let lab = Lab::new(&[
        "Data/Textures/Stein.dds",
        "Data/\u{C9}t\u{E9}.txt",
        "Data/x",
    ]);
    let earlier = lab.list();
    for (from, to) in [("Data/Textures", "Data/textures"), ("Data", "DATA")] {
        fs::rename(lab.at(from), lab.at("between")).unwrap();
        fs::rename(lab.at("between"), lab.at(to)).unwrap();
    }
    let later = lab.list();
    assert_eq!(
        paths(&later),
        [
            "DATA/x",
            "DATA/\u{C9}t\u{E9}.txt",
            "DATA/textures/Stein.dds"
        ]
    );
    let same = changes(&earlier, &later);
    assert_eq!((&same.list[..], same.unchanged), (&[][..], 3));
    lab.write("DATA/textures/Stein.dds", "new");
    let later = lab.list();
    let changes = changes(&earlier, &later);
    assert_eq!(only(&changes).path, "DATA/textures/Stein.dds");
}

#[test]
fn links_are_listed_but_not_followed() {
    let lab = Lab::new(&["Data/real/file", "outside"]);
    let outside = lab.root.with_file_name("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("secret"), "x").unwrap();
    link_folder(&outside, &lab.at("Data/link"));
    link_folder(&lab.root, &lab.at("Data/circle"));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.join("secret"), lab.at("Data/file")).unwrap();
        std::os::unix::fs::symlink("nowhere", lab.at("Data/dangling")).unwrap();
    }
    let earlier = lab.list();
    let links: Vec<_> = earlier
        .files()
        .filter(|(_, file)| file.link)
        .map(|(path, _)| path)
        .collect();
    let mut expected = vec!["Data/circle", "Data/link"];
    if cfg!(unix) {
        expected.splice(1..1, ["Data/dangling", "Data/file"]);
    }
    assert_eq!(links, expected);
    assert_eq!(paths(&earlier).len(), links.len() + 2);
    assert_eq!(earlier.gaps, []);

    // Whatever is behind a new link, its files were not removed, and a link is never read.
    fs::rename(lab.at("Data/real"), outside.join("real")).unwrap();
    link_folder(&outside.join("real"), &lab.at("Data/real"));
    let later = lab.list();
    let changes = changes(&earlier, &later);
    let [link, file] = &changes.list[..] else {
        panic!("{changes:?}")
    };
    assert_eq!(
        (&*link.path, &link.kind, link.read),
        ("Data/real", &Kind::Added, false)
    );
    assert_eq!(
        (&*file.path, &file.kind, file.read),
        ("Data/real/file", &Kind::Unknown, false)
    );
}

/// Makes a folder unreadable until the result is dropped.
#[cfg(unix)]
fn lock(folder: &Path) -> impl Drop {
    use std::os::unix::fs::PermissionsExt;
    struct Locked(PathBuf);
    impl Drop for Locked {
        fn drop(&mut self) {
            fs::set_permissions(&self.0, fs::Permissions::from_mode(0o700)).unwrap();
        }
    }
    fs::set_permissions(folder, fs::Permissions::from_mode(0o0)).unwrap();
    Locked(folder.to_owned())
}
#[cfg(windows)]
fn lock(folder: &Path) -> File {
    use std::os::windows::fs::OpenOptionsExt;
    let mut options = File::options();
    // FILE_FLAG_BACKUP_SEMANTICS opens folders. Nobody else may open this one meanwhile.
    options.read(true).share_mode(0).custom_flags(0x0200_0000);
    options.open(folder).unwrap()
}

#[test]
fn nothing_is_said_about_files_in_unreadable_folders() {
    let lab = Lab::new(&["Data/locked/deep/a", "Data/locked/b", "Data/open/c"]);
    let earlier = lab.list();
    let locked = lock(&lab.at("Data/locked"));
    fs::remove_file(lab.at("Data/open/c")).unwrap();
    let later = lab.list();
    assert_eq!(gaps(&later), [("Data/locked", true)]);
    assert_eq!(paths(&later), Vec::<String>::new());
    let kinds = |changes: &Changes| -> Vec<_> {
        let list = changes.list.iter();
        list.map(|change| {
            (
                change.path.clone(),
                format!("{:?}", change.kind),
                change.read,
            )
        })
        .collect()
    };
    let expected = |c: &str, read| {
        [
            ("Data/locked/b".to_owned(), "Unknown".to_owned(), read),
            ("Data/locked/deep/a".to_owned(), "Unknown".to_owned(), read),
            ("Data/open/c".to_owned(), c.to_owned(), read),
        ]
    };
    assert_eq!(
        kinds(&changes(&earlier, &later)),
        expected("Removed", false)
    );
    assert_eq!(kinds(&changes(&later, &earlier)), expected("Added", true));
    let whole = lock(&lab.root);
    assert_eq!(
        list(&lab.root, |_| false, |_| true).unwrap_err().code,
        "UNREADABLE_FOLDER"
    );
    drop(whole);
    drop(locked);
    assert_eq!(gaps(&lab.list()), []);
}

#[test]
fn folders_can_be_left_out() {
    let lab = Lab::new(&["Data/.atrium-1f/file", "Data/file", "Data/.atrium-file"]);
    let listing = list(
        &lab.root,
        |path| path.starts_with("Data/.atrium-"),
        |_| true,
    )
    .unwrap();
    assert_eq!(paths(&listing), ["Data/.atrium-file", "Data/file"]);
    assert_eq!(gaps(&listing), [("Data/.atrium-1f", false)]);
}

#[test]
fn a_folder_that_vanishes_meanwhile_is_a_gap() {
    let lab = Lab::new(&["Data/gone/file", "Data/stays/file"]);
    let vanish = |path: &str| {
        if path == "Data/gone" {
            fs::remove_dir_all(lab.at(path)).unwrap();
        }
        false
    };
    let listing = list(&lab.root, vanish, |_| true).unwrap();
    assert_eq!(paths(&listing), ["Data/stays/file"]);
    assert_eq!(gaps(&listing), [("Data/gone", true)]);
}

#[test]
fn a_listing_can_be_stopped() {
    let lab = Lab::new(&[&("a/".repeat(100) + "file")]);
    let stopped = list(&lab.root, |_| false, |_| false);
    assert_eq!(stopped.unwrap_err().code, "CANCELLED");
    // Also in the middle. Each of the 100 folders takes a while here.
    let (folders, mut reports) = (AtomicUsize::new(0), 0);
    let slow = |_: &str| {
        folders.fetch_add(1, Ordering::Relaxed);
        sleep(Duration::from_millis(10));
        false
    };
    let stopped = list(&lab.root, slow, |_| {
        reports += 1;
        reports < 2
    });
    assert_eq!(stopped.unwrap_err().code, "CANCELLED");
    assert!(folders.into_inner() < 100);
}

#[test]
fn deep_folders_and_long_names() {
    // More than three times what older Windows programs can open.
    let folder = ["a folder with a name"; 25].join("/");
    let long = format!("{folder}/{}.txt", "x".repeat(200));
    let lab = Lab::new(&[&long, "top/file", &format!("second/{folder}/file")]);
    assert!(paths(&lab.list()).contains(&long));
    // One in the other, both are deeper than anything sensible.
    let inner = format!("{folder}/second");
    fs::rename(lab.at("second"), lab.at(&inner)).unwrap();
    let listing = lab.list();
    assert_eq!(paths(&listing), [&*long, "top/file"]);
    let [(gap, true)] = gaps(&listing)[..] else {
        panic!("{:?}", listing.gaps)
    };
    assert!(gap.len() > 900 && format!("{inner}/{folder}/file").starts_with(gap));
}

#[test]
fn names_that_are_no_text_are_gaps() {
    #[cfg(unix)]
    let name = <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(b"a\xFF");
    #[cfg(windows)]
    let name =
        <std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(&[0x61, 0xD800]);
    let lab = Lab::new(&["Data/file"]);
    if fs::write(lab.at("Data").join(name), "").is_err() && cfg!(target_os = "macos") {
        // Macs refuse such names. The tests of the entries that Windows writes have some.
        return;
    }
    let listing = lab.list();
    assert_eq!(paths(&listing), ["Data/file"]);
    assert_eq!(gaps(&listing), [("Data/a\u{FFFD}", true)]);
}
