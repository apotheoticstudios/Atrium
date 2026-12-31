//! Several archives that are unpacked at once, while the library takes them one after another.
use atrium_storage::{
    installer::Package, several, Failure, LibraryFile, Metadata, Progress, Store,
};
use sevenz_rust2::{encoder_options::Lzma2Options, ArchiveEntry, ArchiveWriter, SourceReader};
use std::{
    env, fs,
    fs::File,
    io::Write,
    path::{Path, PathBuf},
    process::{exit, Command},
    sync::{
        atomic::{AtomicUsize, Ordering::SeqCst},
        mpsc::channel,
    },
    thread,
    time::Duration,
};
use tempfile::{tempdir, TempDir};
use zip::{write::SimpleFileOptions, ZipWriter};

struct World {
    dir: TempDir,
    store: Store,
}
type Result<T> = std::result::Result<T, Failure>;
type Files = Vec<(String, Vec<u8>)>;
/// Every mod has a file that all of them have, and one that is large enough to go to the drive
/// before all of it is there.
fn contents(at: usize) -> Files {
    let large = (0..700_000u32).flat_map(|n| (n * (at as u32 + 3)).to_le_bytes());
    let mut files = vec![
        ("textures/shared.dds".into(), b"the same in all".to_vec()),
        (format!("textures/{at}.dds"), large.collect()),
        (format!("Mod {at}.esp"), vec![at as u8; 40]),
    ];
    files.extend((0..60).map(|n| (format!("meshes/{at}/{n}.nif"), vec![n as u8; 100 + at])));
    files
}
/// Two of three are 7z archives.
fn pack(dir: &Path, at: usize) -> PathBuf {
    let files = contents(at);
    if at.is_multiple_of(3) {
        let path = dir.join(format!("Mod {at}.zip"));
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for (name, bytes) in &files {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        return path;
    }
    let path = dir.join(format!("Mod {at}.7z"));
    let mut writer = ArchiveWriter::new(File::create(&path).unwrap()).unwrap();
    writer.set_content_methods(vec![Lzma2Options::from_level(1).into()]);
    let entries = files.iter().map(|(name, _)| ArchiveEntry::new_file(name));
    let bodies = files.iter().map(|(_, body)| SourceReader::new(&body[..]));
    let (entries, bodies) = (entries.collect(), bodies.collect());
    writer.push_archive_entries(entries, bodies).unwrap();
    writer.finish().unwrap();
    path
}
fn details(at: usize) -> Metadata {
    Metadata {
        name: format!("Mod {at}"),
        version: "1".into(),
        category: String::new(),
        author: String::new(),
    }
}
/// What the desktop does with each of them.
fn ahead(staging: &Path, path: &Path, mut go_on: impl FnMut(Progress) -> bool) -> Result<Package> {
    let package = Package::open_in(Some(staging), path, None, &mut go_on)?;
    package.unpack(staging, true, go_on)?;
    Ok(package)
}

impl World {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let store = Store::open(&dir.path().join("local.db")).unwrap();
        Self { dir, store }
    }
    fn count(&self, folder: &str) -> usize {
        let folder = self.dir.path().join("local.library").join(folder);
        fs::read_dir(folder).map_or(0, Iterator::count)
    }
    /// Every file of the mod with this number, and nothing is wrong with the library.
    fn files(&self, id: &str) -> Vec<(String, u64, String)> {
        assert_eq!(self.store.verify(|_| true).unwrap().damaged, []);
        let all = self.store.list_files(id).unwrap().into_iter();
        all.map(
            |LibraryFile {
                 path,
                 bytes,
                 digest,
             }| (path, bytes, digest),
        )
        .collect()
    }
}

#[test]
fn what_is_unpacked_at_once_is_the_same_as_one_after_another() {
    const COUNT: usize = 9;
    const BAD: usize = 4;
    const GIVEN_UP: usize = 5;
    let input = tempdir().unwrap();
    let paths: Vec<_> = (0..COUNT).map(|at| pack(input.path(), at)).collect();
    let mut bytes = fs::read(&paths[BAD]).unwrap();
    let middle = bytes.len() / 3;
    bytes[middle] ^= 0x55;
    fs::write(&paths[BAD], bytes).unwrap();

    let (mut old, mut new) = (World::new(), World::new());
    let staging = new.store.staging().unwrap();
    let (running, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let opened: Vec<Result<Package>> = thread::scope(|scope| {
        let threads: Vec<_> = paths
            .iter()
            .enumerate()
            .map(|(at, path)| {
                let (staging, running, most) = (&staging, &running, &most);
                scope.spawn(move || {
                    several(
                        at as u64 + 1,
                        || true,
                        || {
                            most.fetch_max(running.fetch_add(1, SeqCst) + 1, SeqCst);
                            let package = ahead(staging, path, |step| {
                                at != GIVEN_UP || step.stage != "Extracting files"
                            });
                            running.fetch_sub(1, SeqCst);
                            package
                        },
                    )
                })
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert!(most.into_inner() <= 5);
    let code = |result: &Result<Package>| result.as_ref().err().map(|failure| failure.code);
    assert_eq!(code(&opened[GIVEN_UP]), Some("CANCELLED"));
    // Each has a folder with its files and one with the copy of the archive. The damaged one only
    // has the copy, and the one that was given up left nothing.
    assert_eq!(new.count("staging"), 2 * (COUNT - 2) + 1);
    assert_eq!(new.count("blobs"), 0, "the library is as it was");

    for (at, (path, package)) in paths.iter().zip(&opened).enumerate() {
        let before = old.store.import_zip(path, details(at), |_| true);
        let after = match package {
            Ok(package) => new
                .store
                .import_package(package, details(at), &[], None, |step| {
                    assert!(
                        at == BAD || !step.stage.starts_with("Reading"),
                        "{}",
                        step.stage
                    );
                    true
                }),
            Err(_) => {
                assert_eq!(at, GIVEN_UP);
                continue;
            }
        };
        match (before, after) {
            (Ok(before), Ok(after)) => {
                assert_eq!(before.variant_id, after.variant_id);
                let files = new.files(&after.variant_id);
                assert_eq!(files.len(), contents(at).len());
                assert_eq!(files, old.files(&after.variant_id));
            }
            (Err(before), Err(after)) => {
                assert_eq!((before.code, after.code, at), ("BAD_ZIP", "BAD_ZIP", BAD))
            }
            other => panic!("{at}: {other:?}"),
        }
    }
    drop(opened);
    assert_eq!(new.count("staging"), 0);
    // Each has two files of its own, and all have 60 in common if they are as long.
    let shared = 1 + (COUNT - 2) * (2 + 60);
    assert_eq!(new.count("blobs"), shared);
}

/// Ends this process while one archive is unpacked, two are being unpacked and one is moving into
/// the library.
fn killed(dir: &Path) -> ! {
    let mut store = Store::open(&dir.join("local.db")).unwrap();
    let staging = store.staging().unwrap();
    let (send, get) = channel();
    let mut done = [0, 1].map(|at| ahead(&staging, &pack(dir, at), |_| true).unwrap());
    for at in [2, 3] {
        let (send, staging, path) = (send.clone(), staging.clone(), pack(dir, at));
        thread::spawn(move || {
            ahead(&staging, &path, |step| {
                if step.stage == "Extracting files" && step.done > 0 {
                    send.send(()).unwrap();
                    thread::sleep(Duration::from_secs(600));
                }
                true
            })
        });
    }
    get.recv().unwrap();
    get.recv().unwrap();
    let import = &mut done[0];
    let result = store.import_package(import, details(0), &[], None, |step| {
        if step.stage == "Saving archive" {
            exit(9);
        }
        true
    });
    panic!("{result:?}");
}

#[test]
fn a_kill_with_several_running_leaves_nothing_behind() {
    const KILLED: &str = "ATRIUM_TEST_KILLED";
    if let Some(dir) = env::var_os(KILLED) {
        killed(Path::new(&dir));
    }
    let mut world = World::new();
    let name = "a_kill_with_several_running_leaves_nothing_behind";
    let mut child = Command::new(env::current_exe().unwrap());
    child.args(["--exact", name]).env(KILLED, world.dir.path());
    assert_eq!(child.output().unwrap().status.code(), Some(9));
    let folders = "two of each whole archive, one of each other, and an import";
    assert_eq!(world.count("staging"), 7, "{folders}");
    assert!(world.count("blobs") > 60);

    world.store = Store::open(&world.dir.path().join("local.db")).unwrap();
    for folder in ["staging", "blobs", "archives"] {
        assert_eq!(world.count(folder), 0, "{folder}");
    }
    let paths = [0, 1, 2, 3].map(|at| pack(world.dir.path(), at));
    let staging = world.store.staging().unwrap();
    for (at, path) in paths.iter().enumerate() {
        let package = ahead(&staging, path, |_| true).unwrap();
        let done = world
            .store
            .import_package(&package, details(at), &[], None, |_| true);
        let done = done.unwrap();
        assert!(!done.already_imported);
        assert_eq!(world.files(&done.variant_id).len(), contents(at).len());
    }
}
