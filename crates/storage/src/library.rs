use crate::{unpack, Failure, Result, Store};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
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
}
#[derive(Clone, Serialize)]
pub struct Progress {
    pub stage: &'static str,
    pub done: u64,
    pub total: u64,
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
        Self::new(
            "IO",
            "Could not read or write a library file. Check permissions and free space.",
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
fn object(root: &Path, digest: &str, archive: bool) -> Result<PathBuf> {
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
    guard.try_lock().map_err(|_| {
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

fn existing(db: &Connection, digest: &str) -> Result<Option<ImportResult>> {
    Ok(db
        .query_row(
            "SELECT variant_id FROM archives WHERE digest=?1",
            [digest],
            |r| {
                Ok(ImportResult {
                    variant_id: r.get(0)?,
                    already_imported: true,
                })
            },
        )
        .optional()?)
}

#[derive(Default)]
struct Published(Vec<PathBuf>);
impl Published {
    fn put(
        &mut self,
        src: &Path,
        dest: PathBuf,
        digest: &str,
        bytes: u64,
        progress: &mut unpack::Report<'_>,
    ) -> Result<()> {
        if dest.try_exists()? {
            // Check an existing blob before reusing it, including a file left
            // between a rename and a commit by an interrupted import.
            let meta = dest.symlink_metadata()?;
            if meta.is_file() && meta.len() == bytes {
                let mut file = File::open(&dest)?;
                let mut hash = Sha256::new();
                let mut buf = [0; 64 * 1024];
                let mut done = 0;
                loop {
                    if bytes > buf.len() as u64 {
                        unpack::report(progress, "Verifying shared file", done, bytes)?;
                    }
                    let n = file.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    done += n as u64;
                    hash.update(&buf[..n]);
                }
                if unpack::hex(hash) == digest {
                    return Ok(());
                }
            }
            return Err(Failure::new(
                "DAMAGED_OBJECT",
                "An existing library file failed verification. The import was stopped.",
            ));
        }
        fs::rename(src, &dest)?;
        self.0.push(dest);
        Ok(())
    }
}
impl Drop for Published {
    fn drop(&mut self) {
        for path in &self.0 {
            if let Err(e) = fs::remove_file(path) {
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

    pub fn import_zip(
        &mut self,
        source: &Path,
        details: Metadata,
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
        if let Some(known) = existing(&self.0, &digest)? {
            return Ok(known);
        }
        let members = unpack::extract(stage.path(), &mut progress)?;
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
                            "That name and version already refer to another ZIP. Choose a different version.",
                        ));
                    }
                    details.name = name;
                    family = Some(r.get::<_, String>(0)?);
                }
            }
        }
        let id = format!("zip-{digest}");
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
        let mut published = Published::default();
        {
            let mut insert = tx.prepare(
                "INSERT INTO variant_files(variant_id,path_key,display_path,digest,bytes)
                 VALUES(?1,?2,?3,?4,?5)",
            )?;
            let mut seen = std::collections::HashSet::new();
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
        unpack::report(&mut progress, "Saving archive", 1, 1)?;
        tx.commit()?;
        published.0.clear();
        Ok(ImportResult {
            variant_id: id,
            already_imported: false,
        })
    }

    pub fn remove_version(&mut self, id: &str) -> Result<()> {
        let _guard = lock(&self.1)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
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
        let mut obsolete = vec![object(&self.1, &digest, true)?];
        {
            let mut q = tx.prepare(
                "SELECT DISTINCT f.digest FROM variant_files f
                 WHERE f.variant_id=?1 AND NOT EXISTS(
                     SELECT 1 FROM variant_files other
                     WHERE other.digest=f.digest AND other.variant_id<>?1
                 )",
            )?;
            for item in q.query_map([id], |r| r.get::<_, String>(0))? {
                obsolete.push(object(&self.1, &item?, false)?)
            }
        }
        tx.execute("DELETE FROM variants WHERE id=?1", [id])?;
        tx.commit()?;
        // No source ZIP or other user's file is ever a removal target.
        let mut failed = false;
        for path in obsolete {
            if let Err(e) = fs::remove_file(path) {
                failed |= e.kind() != std::io::ErrorKind::NotFound;
            }
        }
        if failed {
            return Err(Failure::new(
                "CLEANUP",
                "Version removed, but some unreferenced files were locked. Reload the library.",
            ));
        }
        Ok(())
    }
}
