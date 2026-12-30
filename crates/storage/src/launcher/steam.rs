//! What Steam has to do with the version of Skyrim: the files that each version has, whether it has
//! downloaded them, and when it updates the game. Atrium reads its files, asks it for downloads,
//! opens `steam://` links and changes one value in its manifest. It never sees the account.
use super::{install::values, is_regular, small_text};
use crate::{
    journal::{checkpoint, fault, retry},
    preview::real_directory,
    Failure, Result,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// A version of the game, and what Steam calls the state of each of its three parts then.
pub(super) struct Release {
    pub version: &'static str,
    manifests: [&'static str; 3],
    /// The size of all of its files, if somebody measured a complete download.
    pub bytes: Option<u64>,
}
const DEPOTS: [u32; 3] = [489831, 489832, 489833];
/// The numbers are from games/skyrim_se.json of github.com/Omni-guides/JackifyGameDowngrader.
pub(super) const RELEASES: [Release; 3] = [
    Release {
        version: "1.6.1170",
        manifests: [
            "8442952117333549665",
            "8042843504692938467",
            "1914580699073641964",
        ],
        bytes: None,
    },
    Release {
        version: "1.6.640",
        manifests: [
            "3660787314279169352",
            "2756691988703496654",
            "5291801952219815735",
        ],
        bytes: Some(15_345_519_558),
    },
    Release {
        version: "1.5.97",
        manifests: [
            "7848722008564294070",
            "8702665189575304780",
            "2289561010626853674",
        ],
        bytes: None,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Arrival {
    /// Not there, or not all of it, and Steam does nothing about it.
    Waiting,
    Downloading,
    Done,
}
/// One of the three parts of a version.
#[derive(Debug, Serialize)]
pub struct Part {
    /// For the console of Steam.
    pub command: String,
    pub state: Arrival,
    #[serde(skip)]
    pub folder: PathBuf,
}

/// The end of a file that only grows.
pub(crate) fn tail(path: &Path, most: u64) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(most)))
        .ok()?;
    let mut bytes = Vec::new();
    file.take(most).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// What Steam said last about a part, and the local time.
enum Said {
    Started(String),
    /// With the name of its state.
    Finished(String, String),
}

/// Only takes the lines about these downloads. Others can have data of the account.
fn said(log: &str) -> [Option<Said>; 3] {
    let mut last = [None, None, None];
    for line in log.lines() {
        // Such as "[2026-12-29 09:57:58] Depot download complete : ".
        let Some((time, line)) = line
            .strip_prefix('[')
            .and_then(|line| line.split_once("] "))
        else {
            continue;
        };
        for (depot, last) in DEPOTS.iter().zip(&mut last) {
            if line.starts_with(&format!("Downloading depot {depot} ")) {
                *last = Some(Said::Started(time.to_owned()));
            } else if line.starts_with("Depot download failed") {
                last.take_if(|said| matches!(said, Said::Started(_)));
            } else if line.starts_with("Depot download complete") {
                let end = line.split_once(&format!("depot_{depot}\" (manifest "));
                let manifest = end.and_then(|(_, end)| end.split_once(')'));
                if let Some((manifest, _)) = manifest {
                    *last = Some(Said::Finished(manifest.to_owned(), time.to_owned()));
                }
            }
        }
    }
    last
}

/// When something was last written into a folder that Steam fills.
pub(super) fn touched(folder: &Path) -> Option<SystemTime> {
    let mut last = folder.metadata().ok()?.created().ok();
    let (_, files) = crate::place::walk(folder).ok()?;
    for (path, _) in files {
        let changed = folder.join(path).metadata().ok()?.modified().ok();
        last = last.max(changed);
    }
    last
}

/// Where the console of Steam puts what it downloads.
pub(super) const DOWNLOADS: &str = "steamapps/content/app_489830";

/// How far Steam is with the parts of a version. `steam` has the folders where it may be, and
/// `since` is when it started, if it runs. What it did before that has ended with it.
pub(super) fn parts(
    db: &Connection,
    steam: &[PathBuf],
    since: Option<SystemTime>,
    release: &Release,
) -> Vec<Part> {
    let root = steam.iter().find(|root| real_directory(&root.join("logs")));
    let mut log = String::new();
    // A new start of Steam can begin a new file.
    for name in ["console_log.previous.txt", "console_log.txt"] {
        let bytes = root.and_then(|root| tail(&root.join("logs").join(name), 4 << 20));
        log += &String::from_utf8_lossy(&bytes.unwrap_or_default());
        log.push('\n');
    }
    // The log has whole seconds, so this is a little after the time in it.
    let utc = |local: &str| {
        let sql = "SELECT unixepoch(?1,'utc')";
        let seconds = db.query_row(sql, [local], |r| r.get::<_, Option<u64>>(0));
        Some(UNIX_EPOCH + Duration::from_secs(seconds.ok()?? + 2))
    };
    let parts = DEPOTS.iter().zip(release.manifests).zip(said(&log));
    let parts = parts.map(|((depot, manifest), said)| {
        let content = root.map(|root| root.join(DOWNLOADS));
        let folder = content.unwrap_or_default().join(format!("depot_{depot}"));
        let state = match said {
            Some(Said::Started(time)) if since.is_some_and(|since| utc(&time) >= Some(since)) => {
                Arrival::Downloading
            }
            // The line can be about an older download, whose files are gone by now.
            Some(Said::Finished(is, time)) if is == manifest && real_directory(&folder) => {
                match touched(&folder) {
                    Some(touched) if utc(&time) >= Some(touched) => Arrival::Done,
                    _ => Arrival::Waiting,
                }
            }
            _ => Arrival::Waiting,
        };
        Part {
            command: format!("download_depot 489830 {depot} {manifest}"),
            state,
            folder,
        }
    });
    parts.collect()
}

/// The file in which Steam keeps what it knows about this copy of Skyrim. None if it does not know
/// this one, and then it never updates it either.
pub(super) fn manifest(game: &Path) -> Option<PathBuf> {
    let path = game.parent()?.parent()?.join("appmanifest_489830.acf");
    let folder = values(&small_text(&path)?, "installdir").next()?;
    let name = game.file_name()?.to_str()?;
    let common = game.parent()?.file_name()?.to_str()?;
    let is_it = folder.eq_ignore_ascii_case(name) && common.eq_ignore_ascii_case("common");
    is_it.then_some(path)
}

/// How far Steam is with the game.
#[derive(Debug, PartialEq, Serialize)]
pub struct Progress {
    /// It has nothing to do.
    pub idle: bool,
    pub done: u64,
    /// 0 if Steam does not say.
    pub total: u64,
}
pub(super) fn progress(manifest: &Path) -> Option<Progress> {
    let text = small_text(manifest)?;
    let number = |key| values(&text, key).next()?.parse::<u64>().ok();
    Some(Progress {
        idle: number("StateFlags")? == 4,
        done: number("BytesDownloaded").unwrap_or_default(),
        total: number("BytesToDownload").unwrap_or_default(),
    })
}

/// When Steam updates the game: "0" always, "1" when Steam starts it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Updates {
    pub behavior: Option<String>,
    pub read_only: bool,
}
const BEHAVIOR: &str = "AutoUpdateBehavior";
const UNREADABLE: Failure = Failure::new(
    "STEAM_MANIFEST",
    "Atrium cannot read what Steam wrote about Skyrim. Have Steam check the files of the game first.",
);

pub(super) fn updates(manifest: &Path) -> Result<Updates> {
    let text = small_text(manifest).ok_or(UNREADABLE)?;
    let behavior = values(&text, BEHAVIOR).next();
    Ok(Updates {
        behavior,
        read_only: manifest.metadata()?.permissions().readonly(),
    })
}

/// Everything else in the file stays as it is. Steam has to be closed, because it writes the file
/// again when it ends.
pub(super) fn set_updates(manifest: &Path, wanted: &Updates) -> Result<()> {
    let text = small_text(manifest).ok_or(UNREADABLE)?;
    let next = wanted
        .behavior
        .as_ref()
        .map(|value| with_value(&text, BEHAVIOR, value));
    if let Some(next) = next.filter(|next| *next != text) {
        // Windows does not replace a file that is read-only.
        let write = || {
            set_read_only(manifest, false)?;
            let folder = manifest.parent().unwrap_or(manifest);
            let mut file = tempfile::NamedTempFile::new_in(folder)?;
            file.write_all(next.as_bytes())?;
            file.as_file().sync_all()?;
            let file = file.into_temp_path();
            checkpoint("manifest")?;
            retry(|| fs::rename(&file, manifest))
        };
        write().map_err(fault)?;
    }
    let lock = || {
        checkpoint("manifest")?;
        set_read_only(manifest, wanted.read_only)
    };
    lock().map_err(fault)
}
/// Keeps the text if it does not have the key.
fn with_value(text: &str, key: &str, value: &str) -> String {
    let mut found = false;
    let lines = text.split_inclusive('\n').map(|line| {
        let mut parts: Vec<_> = line.split('"').collect();
        if !found && parts.len() == 5 && parts[1].eq_ignore_ascii_case(key) {
            found = true;
            parts[3] = value;
        }
        parts.join("\"")
    });
    lines.collect()
}
#[allow(clippy::permissions_set_readonly_false)]
fn set_read_only(path: &Path, on: bool) -> io::Result<()> {
    if !is_regular(path) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut permissions = path.metadata()?.permissions();
    if permissions.readonly() != on {
        permissions.set_readonly(on);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

/// The Steam that runs right now, and since when.
pub(super) fn running(steam: &[PathBuf]) -> Option<(PathBuf, SystemTime)> {
    let mut programs = steam.iter().map(|root| root.join("steam.exe"));
    programs.find_map(|program| {
        let since = atrium_run::since(&program)?;
        Some((program, since))
    })
}

/// Has the Steam that runs download a part. This second `steam.exe` only hands that over and ends.
pub(crate) fn order(program: &Path, part: &Part) -> io::Result<()> {
    let mut command = Command::new(program);
    command
        .args(format!("+{}", part.command).split(' '))
        .spawn()?;
    // Steam took two of them with this much time in between. Nobody knows about less.
    std::thread::sleep(Duration::from_secs(3));
    Ok(())
}

/// Where a link into Steam leads.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Page {
    Main,
    Exit,
}
impl Page {
    pub fn link(self) -> &'static str {
        match self {
            // This also starts Steam.
            Self::Main => "steam://open/main",
            Self::Exit => "steam://exit",
        }
    }
}
/// Steam compares all files with the newest version and downloads what differs. A plain update is
/// not enough: after a change of the version, the manifest still names the newest one.
pub(super) const VALIDATE: &str = "steam://validate/489830";
