use crate::{
    fomod::{Choice, Installer},
    journal::{hand_over_folder, retry},
    unpack, Failure, Result, Store,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File, TryLockError},
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Archive {
    pub filename: String,
    pub bytes: u64,
    pub expanded_bytes: u64,
    pub file_count: usize,
    pub digest: String,
    pub nexus: Option<NexusFile>,
}
/// A file on Nexus Mods, by the numbers that it has there.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NexusFile {
    pub mod_id: u32,
    pub file_id: u32,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    pub name: String,
    pub version: String,
    pub category: String,
    pub author: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub variant_id: String,
    pub already_imported: bool,
    /// The library had lost or damaged files of this ZIP and has them again.
    pub repaired: bool,
}
#[derive(Clone, Serialize)]
pub struct Progress {
    pub stage: &'static str,
    pub done: u64,
    /// 0 if unknown.
    pub total: u64,
    /// Whether answering false still stops the operation and leaves everything as it was.
    pub cancellable: bool,
}
#[derive(Debug, Serialize)]
pub struct LibraryFile {
    pub path: String,
    pub bytes: u64,
    pub digest: String,
}
impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        eprintln!("Atrium library: {error}");
        if error.kind() == ErrorKind::StorageFull {
            return crate::DISK_FULL;
        }
        Self::new(
            "IO",
            "Could not read or write a file. Close other programs that use it, and check permissions and free space.",
        )
    }
}

impl Metadata {
    fn validate(self) -> Result<Self> {
        let field = |s: String, n: usize, default: &str| -> Result<String> {
            let trimmed = s.trim();
            let value = if trimmed.is_empty() { default } else { trimmed };
            if value.is_empty() || value.chars().count() > n || value.chars().any(char::is_control)
            {
                return Err(Failure::new(
                    "INVALID_METADATA",
                    "Enter a mod name and version within the field limits.",
                ));
            }
            Ok(value.to_owned())
        };
        Ok(Self {
            name: field(self.name, 64, "")?,
            version: field(self.version, 40, "")?,
            author: field(self.author, 80, "Unknown")?,
            category: field(self.category, 40, "Other")?,
        })
    }
}
fn key(s: &str) -> String {
    s.nfkc().flat_map(char::to_lowercase).collect()
}

// No archive-controlled component is ever used to name a disk object.
pub(super) fn object(root: &Path, digest: &str, archive: bool) -> Result<PathBuf> {
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Failure::new(
            "INVALID_HASH",
            "The library index is damaged.",
        ));
    }
    Ok(if archive {
        root.join("archives").join(format!("{digest}.zip"))
    } else {
        root.join("blobs").join(digest)
    })
}
fn directory(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    if !crate::preview::real_directory(dir) {
        return Err(Failure::new(
            "INVALID_LIBRARY",
            "The library must use local directories.",
        ));
    }
    Ok(())
}

// Serialize filesystem changes across app instances. Keep this lock until
// cleanup finishes, including when an operation returns early.
pub(super) fn lock(root: &Path) -> Result<File> {
    directory(root)?;
    let guard = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("writer.lock"))?;
    // On a Mac, a program that is just being started shares the lock for a moment.
    let locked = retry(|| match guard.try_lock() {
        Err(TryLockError::WouldBlock) => Err(ErrorKind::ResourceBusy.into()),
        done => Ok(done?),
    });
    locked.map_err(|_| {
        Failure::new(
            "LIBRARY_BUSY",
            "Another library operation is running. Try again shortly.",
        )
    })?;
    for name in ["archives", "blobs", "staging"] {
        directory(&root.join(name))?
    }
    Ok(guard)
}

// Before it changes the library, an import lists the file names of the objects it adds in
// its staging folder, and a removal lists the ones it deletes.
const OBJECTS: &str = "objects";
fn record(stage: &Path, names: &[String]) -> Result<()> {
    Ok(fs::write(stage.join(OBJECTS), names.join("\n"))?)
}

/// Cleans up after an operation that was stopped, which leaves its staging folder behind.
/// Only deletes objects listed there that no version uses. Opening the library does not
/// depend on any of this, so problems are logged and tried again on the next start.
pub(super) fn sweep(db: &Connection, root: &Path) {
    let log = |result: Result<()>| {
        if let Err(failure) = result {
            eprintln!("Atrium library cleanup: {}", failure.code);
        }
    };
    let stages: Vec<_> = fs::read_dir(root.join("staging"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            ["import-", "profile-", "remove-"]
                .iter()
                .any(|prefix| name.to_string_lossy().starts_with(prefix))
        })
        .collect();
    if stages.is_empty() {
        return;
    }
    // Another window may be using these, and it holds the lock for as long as it does.
    let _guard = match lock(root) {
        Ok(guard) => guard,
        Err(failure) => return log(Err(failure)),
    };
    // Undoing a deployment can need files of a version that no profile has any more.
    if let Err(failure) = crate::deployment::idle(db) {
        return log(Err(failure));
    }
    for stage in stages {
        log(discard(db, root, &stage.path()));
    }
}

fn discard(db: &Connection, root: &Path, stage: &Path) -> Result<()> {
    let mut archives = db.prepare("SELECT 1 FROM archives WHERE digest=?1")?;
    let mut files = db.prepare("SELECT 1 FROM variant_files WHERE digest=?1")?;
    let listed = fs::read_to_string(stage.join(OBJECTS)).unwrap_or_default();
    let mut locked = None;
    for name in listed.lines() {
        let (digest, archive) = match name.strip_suffix(".zip") {
            Some(digest) => (digest, true),
            None => (name, false),
        };
        // Being stopped can also cut the list short in the middle of a name.
        let Ok(path) = object(root, digest, archive) else {
            continue;
        };
        let used = if archive { &mut archives } else { &mut files };
        if used.exists([digest])? {
            continue;
        }
        match fs::remove_file(path) {
            Err(error) if error.kind() != ErrorKind::NotFound => locked = Some(error),
            _ => (),
        }
    }
    // Keep the list for another try if a file could not be deleted.
    match locked {
        Some(error) => Err(error.into()),
        None => Ok(fs::remove_dir_all(stage)?),
    }
}

const CHUNK: usize = 64 * 1024;
/// Whether an object has the contents that its name promises.
fn intact(
    path: &Path,
    digest: &str,
    bytes: u64,
    mut each: impl FnMut(u64) -> Result<()>,
) -> Result<bool> {
    let meta = path.symlink_metadata();
    if !meta.is_ok_and(|meta| meta.is_file() && meta.len() == bytes) {
        return Ok(false);
    }
    let Ok(mut file) = File::open(path) else {
        return Ok(false);
    };
    let mut hash = Sha256::new();
    let mut buf = [0; CHUNK];
    let mut done = 0;
    loop {
        each(done)?;
        match file.read(&mut buf) {
            Ok(0) => return Ok(unpack::hex(hash) == digest),
            Ok(n) => {
                done += n as u64;
                hash.update(&buf[..n]);
            }
            Err(_) => return Ok(false),
        }
    }
}

#[derive(Default)]
struct Published(Vec<PathBuf>);
impl Published {
    /// Moves a verified staged file into the library unless a good copy is there already.
    /// Returns whether the library needed it.
    fn put(
        &mut self,
        src: &Path,
        dest: PathBuf,
        digest: &str,
        bytes: u64,
        progress: &mut unpack::Report<'_>,
    ) -> Result<bool> {
        let shared = intact(&dest, digest, bytes, |done| {
            if bytes <= CHUNK as u64 {
                return Ok(());
            }
            unpack::report(progress, "Verifying shared file", done, bytes)
        })?;
        if shared {
            return Ok(false);
        }
        // Another version may use a damaged object, so a rollback must not take back its repair.
        let damaged = dest.symlink_metadata().is_ok();
        retry(|| fs::rename(src, &dest))?;
        if !damaged {
            self.0.push(dest);
        }
        Ok(true)
    }
}
impl Drop for Published {
    fn drop(&mut self) {
        for path in &self.0 {
            if let Err(e) = retry(|| fs::remove_file(path)) {
                eprintln!("Import rollback: {e}")
            }
        }
    }
}

impl Store {
    pub fn list_files(&self, id: &str) -> Result<Vec<LibraryFile>> {
        let mut stmt = self.0.prepare(
            "SELECT display_path,bytes,digest FROM variant_files
             WHERE variant_id=?1 ORDER BY path_key",
        )?;
        let rows = stmt.query_map([id], |r| {
            Ok(LibraryFile {
                path: r.get(0)?,
                bytes: r.get(1)?,
                digest: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Imports everything in a ZIP, as it is.
    pub fn import_zip(
        &mut self,
        source: &Path,
        details: Metadata,
        progress: impl FnMut(Progress) -> bool,
    ) -> Result<ImportResult> {
        self.import(source, details, None, progress)
    }

    /// Imports only what the installer of a ZIP copies for these choices, to where it copies it.
    pub fn import_chosen(
        &mut self,
        source: &Path,
        details: Metadata,
        installer: &Installer,
        choices: &[Choice],
        progress: impl FnMut(Progress) -> bool,
    ) -> Result<ImportResult> {
        self.import(source, details, Some((installer, choices)), progress)
    }

    fn import(
        &mut self,
        source: &Path,
        details: Metadata,
        chosen: Option<(&Installer, &[Choice])>,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<ImportResult> {
        let mut details = details.validate()?;
        let filename = source
            .file_name()
            .ok_or_else(|| Failure::new("NOT_ZIP", "Select a ZIP file."))?
            .to_string_lossy()
            .into_owned();
        let root = &self.1;
        let _guard = lock(root)?;
        let stage = tempfile::Builder::new()
            .prefix("import-")
            .tempdir_in(root.join("staging"))?;
        let zip = stage.path().join("source.zip");
        let (digest, bytes) = unpack::copy_archive(source, &zip, &mut progress)?;
        let plan = chosen
            .map(|(installer, choices)| installer.pick(&zip, choices))
            .transpose()?;
        let id = match &plan {
            None => format!("zip-{digest}"),
            Some(plan) => plan.id(&digest),
        };
        let wanted = |key: &str| plan.as_ref().is_none_or(|plan| plan.needs(key));
        let known = "SELECT EXISTS(SELECT 1 FROM archives WHERE variant_id=?1)";
        if self.0.query_row(known, [&id], |r| r.get(0))? {
            let repaired = self.repair(&id, stage.path(), &digest, bytes, wanted, &mut progress)?;
            return Ok(ImportResult {
                variant_id: id,
                already_imported: true,
                repaired,
            });
        }
        let mut members =
            unpack::open(&zip, &mut progress)?.extract(stage.path(), wanted, &mut progress)?;
        if let Some(plan) = &plan {
            members = plan.place(&members);
        }
        let expanded: u64 = members.iter().map(|m| m.bytes).sum();
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let name_key = key(&details.name);
        let mut family = None;
        {
            let mut stmt = tx.prepare("SELECT mod_id,name,version FROM variants")?;
            let mut rows = stmt.query([])?;
            while let Some(r) = rows.next()? {
                let name: String = r.get(1)?;
                if key(&name) == name_key {
                    if key(&r.get::<_, String>(2)?) == key(&details.version) {
                        return Err(Failure::new(
                            "VERSION_EXISTS",
                            "That name and version belong to another ZIP, or to other choices from this one. Choose a different version.",
                        ));
                    }
                    details.name = name;
                    family = Some(r.get::<_, String>(0)?);
                }
            }
        }
        let family = match family {
            Some(id) => id,
            None => tx.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?,
        };
        tx.execute(
            "INSERT INTO variants(id,mod_id,name,version,category,author) VALUES(?1,?2,?3,?4,?5,?6)",
            params![id,family,details.name,details.version,details.category,details.author],
        )?;
        tx.execute(
            "INSERT INTO archives(variant_id,digest,filename,bytes,expanded_bytes,file_count)
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![id, digest, filename, bytes, expanded, members.len()],
        )?;
        let mut added = Vec::new();
        for m in &members {
            if !object(root, &m.digest, false)?.try_exists()? {
                added.push(m.digest.clone());
            }
        }
        if !object(root, &digest, true)?.try_exists()? {
            added.push(format!("{digest}.zip"));
        }
        record(stage.path(), &added)?;
        let mut published = Published::default();
        {
            let mut insert = tx.prepare(
                "INSERT INTO variant_files(variant_id,path_key,display_path,digest,bytes)
                 VALUES(?1,?2,?3,?4,?5)",
            )?;
            let mut seen = HashSet::new();
            for (i, m) in members.iter().enumerate() {
                unpack::report(
                    &mut progress,
                    "Indexing files",
                    i as u64,
                    members.len() as u64,
                )?;
                if seen.insert(&m.digest) {
                    published.put(
                        &stage.path().join(&m.digest),
                        object(root, &m.digest, false)?,
                        &m.digest,
                        m.bytes,
                        &mut progress,
                    )?;
                }
                insert.execute(params![id, m.key, m.path, m.digest, m.bytes])?;
            }
        }
        published.put(
            &zip,
            object(root, &digest, true)?,
            &digest,
            bytes,
            &mut progress,
        )?;
        unpack::report(&mut progress, "Saving archive", 0, 1)?;
        unpack::announce(&mut progress, "Saving archive", 1, 1);
        // The commit flushes the drive, and these with it.
        for folder in ["blobs", "archives"] {
            hand_over_folder(&root.join(folder))?;
        }
        tx.commit()?;
        published.0.clear();
        Ok(ImportResult {
            variant_id: id,
            already_imported: false,
            repaired: false,
        })
    }

    /// Checks every object of a known version, and replaces them from the staged copy of its ZIP
    /// if one is missing or damaged.
    fn repair(
        &self,
        id: &str,
        stage: &Path,
        digest: &str,
        bytes: u64,
        wanted: impl Fn(&str) -> bool,
        progress: &mut unpack::Report<'_>,
    ) -> Result<bool> {
        let files = self.list_files(id)?;
        let total = files.iter().map(|f| f.bytes).sum();
        let mut checked = 0;
        let mut damaged = false;
        for f in &files {
            let blob = object(&self.1, &f.digest, false)?;
            damaged = !intact(&blob, &f.digest, f.bytes, |done| {
                unpack::report(progress, "Checking library files", checked + done, total)
            })?;
            if damaged {
                break;
            }
            checked += f.bytes;
        }
        let mut published = Published::default();
        let staged = stage.join("source.zip");
        if damaged {
            for m in unpack::open(&staged, progress)?.extract(stage, wanted, progress)? {
                let blob = object(&self.1, &m.digest, false)?;
                published.put(&stage.join(&m.digest), blob, &m.digest, m.bytes, progress)?;
            }
        }
        let zip = object(&self.1, digest, true)?;
        damaged |= published.put(&staged, zip, digest, bytes, progress)?;
        published.0.clear();
        Ok(damaged)
    }

    /// Remembers where the ZIP of a version came from, unless that is known already.
    pub fn set_nexus_file(&mut self, id: &str, file: NexusFile) -> Result<()> {
        self.0.execute(
            "UPDATE archives SET nexus_mod=?2,nexus_file=?3 WHERE variant_id=?1 AND nexus_mod IS NULL",
            params![id, file.mod_id, file.file_id],
        )?;
        Ok(())
    }

    pub fn remove_version(&mut self, id: &str) -> Result<()> {
        let _guard = lock(&self.1)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Undoing a deployment can need files of a version that no profile has any more.
        crate::deployment::idle(&tx)?;
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM profile_mods WHERE variant_id=?1)",
            [id],
            |r| r.get::<_, bool>(0),
        )? {
            return Err(Failure::new(
                "IN_USE",
                "Remove this version from every profile and save before deleting it.",
            ));
        }
        let digest = tx
            .query_row(
                "SELECT digest FROM archives WHERE variant_id=?1",
                [id],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .ok_or_else(|| {
                Failure::new("MISSING_VERSION", "This version is no longer available.")
            })?;
        let mut names = vec![format!("{digest}.zip")];
        {
            let mut q = tx.prepare(
                "SELECT f.digest FROM
                 (SELECT DISTINCT digest FROM variant_files WHERE variant_id=?1) f
                 WHERE NOT EXISTS(
                     SELECT 1 FROM variant_files other
                     WHERE other.digest=f.digest AND other.variant_id<>?1
                 )",
            )?;
            for item in q.query_map([id], |r| r.get(0))? {
                names.push(item?)
            }
        }
        tx.execute("DELETE FROM variants WHERE id=?1", [id])?;
        let stage = tempfile::Builder::new()
            .prefix("remove-")
            .tempdir_in(self.1.join("staging"))?
            .keep();
        record(&stage, &names)?;
        tx.commit()?;
        // No source ZIP or other user's file is ever a removal target. The version is gone
        // whatever happens here, and the next start finishes with a file that is locked now.
        if let Err(failure) = discard(&self.0, &self.1, &stage) {
            eprintln!("Atrium library cleanup: {}", failure.code);
        }
        Ok(())
    }
}
