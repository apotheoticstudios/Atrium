//! Which page and file of Nexus Mods a version came from. Nothing here uses the network.
use crate::{
    journal::retry, launcher::small_text, library, path_key::check_path, preview::real_directory,
    Failure, Result, Store,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};
use url::Url;

/// What Nexus Mods calls the only game Atrium handles.
pub const GAME: &str = "skyrimspecialedition";

/// What a download says about itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Origin {
    pub mod_id: u32,
    pub file_id: Option<u32>,
    pub name: String,
    pub version: String,
    /// Unix time in seconds.
    pub uploaded: Option<i64>,
}

/// A version with a known page on Nexus Mods.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub variant_id: String,
    pub mod_id: u32,
    pub file_id: Option<u32>,
    pub filename: Option<String>,
    /// Unix time of the last look for an update.
    pub checked: Option<i64>,
    pub outcome: Option<Outcome>,
    /// The user does not want this file as an update. A newer one shows again.
    pub ignored: Option<u32>,
}

/// A file that replaces another one.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewerFile {
    pub file_id: u32,
    pub name: String,
    pub version: String,
    pub uploaded: i64,
    pub about: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Outcome {
    Current,
    Newer {
        file_id: u32,
        name: String,
        version: String,
        uploaded: i64,
        /// What the author says about it, such as the versions of Skyrim that it is for. None if
        /// an older Atrium looked, which did not keep this.
        #[serde(default)]
        about: Option<String>,
        /// The updates between this one and the version in the library, newest first. One of them
        /// has to do if this one is for another Skyrim.
        #[serde(default)]
        before: Vec<NewerFile>,
    },
    /// The author took this file down or marked it as old without naming a successor.
    Withdrawn,
    /// The page is gone or hidden, or no file on it is clearly this one.
    Unknown,
}

/// Reads an upload or reset time, the numbers of which always come in the same order. All the
/// times Nexus Mods writes this way are in UTC.
pub fn unix_time(text: &str) -> Option<i64> {
    let mut parts = [0i64; 6];
    let numbers = text.split(|c: char| !c.is_ascii_digit());
    for (part, number) in parts.iter_mut().zip(numbers) {
        *part = match number.len() {
            0 => 0,
            1..=4 => number.parse().ok()?,
            _ => return None,
        };
    }
    let [year, month, day, hour, minute, second] = parts;
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    // Years that begin in March have the leap day at their end.
    let (year, month) = if month < 3 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let days = year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + day;
    Some((days - 719_469) * 86_400 + hour * 3600 + minute * 60 + second)
}

/// A number that is long enough to be the ID of a mod and not part of a version by accident.
fn mod_id(text: &str) -> Option<u32> {
    let plausible = text.len() >= 2 && !text.starts_with('0');
    (plausible && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// Reads the two kinds of names that Nexus Mods gives to downloads. Other names say nothing,
/// even with numbers in them, since a wrong page is worse than none.
pub fn from_name(filename: &str) -> Option<Origin> {
    let (stem, extension) = filename.rsplit_once('.')?;
    if !["zip", "7z", "rar", "exe"]
        .iter()
        .any(|known| extension.eq_ignore_ascii_case(known))
    {
        return None;
    }
    let stem = without_copy(stem);
    spaced(stem).or_else(|| dashed(stem))
}

/// Browsers add a number like ` (1)` to a name that is taken.
fn without_copy(stem: &str) -> &str {
    let copy = stem
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once('('))
        .filter(|(_, n)| (1..=3).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()));
    copy.map_or(stem, |(rest, _)| rest.trim_end())
}

/// Whether two names mean the same download, for example after a browser numbered one of them.
pub fn same_download(a: &str, b: &str) -> bool {
    let split = |name: &str| {
        let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
        (without_copy(stem).to_lowercase(), extension.to_lowercase())
    };
    split(a) == split(b)
}

/// `Name 12345 1.2 2026-08-03T09-41Z aB3dE9xYz`, since the middle of 2026. The ID stands right
/// before the version, which can be a plain number as well.
fn spaced(stem: &str) -> Option<Origin> {
    let mut parts = stem.rsplitn(5, ' ');
    let (token, time, version) = (parts.next()?, parts.next()?, parts.next()?);
    let (id, name) = (parts.next()?, parts.next()?.trim());
    let shape = "0000-00-00T00-00Z";
    let dated = time.len() == shape.len()
        && time.bytes().zip(shape.bytes()).all(|(b, wanted)| {
            if wanted == b'0' {
                b.is_ascii_digit()
            } else {
                b == wanted
            }
        });
    let random = token.split('-').next().unwrap_or_default();
    if !dated
        || random.is_empty()
        || !random.bytes().all(|b| b.is_ascii_alphanumeric())
        || version.is_empty()
        || name.is_empty()
    {
        return None;
    }
    Some(Origin {
        mod_id: mod_id(id)?,
        file_id: None,
        name: name.to_owned(),
        version: version.to_owned(),
        uploaded: Some(unix_time(time)?),
    })
}

/// `Name-12345-1-2-1600000000`. The version lost its dots, and the last part is the upload time.
fn dashed(stem: &str) -> Option<Origin> {
    let (rest, time) = stem.rsplit_once('-')?;
    let uploaded = time.parse().ok();
    let uploaded = uploaded.filter(|&at| time.len() == 10 && at >= 1_000_000_000)?;
    let parts: Vec<&str> = rest.split('-').collect();
    let at = (1..parts.len()).find(|&i| mod_id(parts[i]).is_some())?;
    let (name, version) = (parts[..at].join("-"), &parts[at + 1..]);
    // In `Area-51-Extended-12345-1-0` the first number belongs to the name, but nothing says so
    // for certain.
    let word = version
        .iter()
        .position(|part| !part.bytes().any(|b| b.is_ascii_digit()));
    let unclear = word.is_some_and(|word| {
        version[word..]
            .iter()
            .any(|part| part.len() > parts[at].len() && mod_id(part).is_some())
    });
    if name.trim().is_empty() || unclear {
        return None;
    }
    Some(Origin {
        mod_id: mod_id(parts[at])?,
        file_id: None,
        name: name.trim().to_owned(),
        version: version.join("."),
        uploaded: Some(uploaded),
    })
}

/// Reads the address of a mod page, with the file if the address names one.
pub fn from_address(text: &str) -> Option<Origin> {
    let text = text.trim();
    let url = Url::parse(text)
        .or_else(|_| Url::parse(&format!("https://{text}")))
        .ok()?;
    let host = url.host_str()?;
    let sub = match host.strip_suffix("nexusmods.com")? {
        "" => "",
        sub => sub.strip_suffix('.')?,
    };
    let mut path = url.path_segments()?.peekable();
    // Old addresses had the game in the name of the server.
    if !sub.eq_ignore_ascii_case(GAME) {
        path.next_if_eq(&"games");
        if !path.next()?.eq_ignore_ascii_case(GAME) {
            return None;
        }
    }
    if path.next()? != "mods" {
        return None;
    }
    let mod_id = path.next()?.parse().ok().filter(|&id| id > 0)?;
    let file_id = url
        .query_pairs()
        .find(|(name, _)| name == "file_id")
        .and_then(|(_, id)| id.parse().ok())
        .filter(|&id| id > 0);
    Some(Origin {
        mod_id,
        file_id,
        ..Origin::default()
    })
}

/// Reads the file that Mod Organizer keeps beside a download.
fn from_meta(text: &str) -> Option<Origin> {
    let mut origin = Origin::default();
    let mut general = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            general = line.eq_ignore_ascii_case("[General]");
        }
        let Some((key, value)) = line.split_once('=').filter(|_| general) else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        match key.trim().to_ascii_lowercase().as_str() {
            "gamename"
                if !value.is_empty()
                    && !["SkyrimSE", GAME]
                        .iter()
                        .any(|game| value.eq_ignore_ascii_case(game)) =>
            {
                return None
            }
            "repository" if !value.is_empty() && !value.eq_ignore_ascii_case("Nexus") => {
                return None
            }
            "modid" => origin.mod_id = value.parse().unwrap_or(0),
            "fileid" => origin.file_id = value.parse().ok().filter(|&id| id > 0),
            // A backslash starts an escape such as \x00e9. The name of the download is as good.
            "name" if !value.contains('\\') => origin.name = value.to_owned(),
            "version" if !value.contains('\\') => origin.version = value.to_owned(),
            _ => (),
        }
    }
    (origin.mod_id > 0).then_some(origin)
}

/// What a download says about itself, through the file beside it or through its name.
pub fn origin(archive: &Path) -> Option<Origin> {
    let filename = archive.file_name()?;
    let mut beside = OsString::from(filename);
    beside.push(".meta");
    let name = from_name(&filename.to_string_lossy());
    let Some(mut meta) = small_text(&archive.with_file_name(beside)).and_then(|t| from_meta(&t))
    else {
        return name;
    };
    if let Some(name) = name {
        meta.uploaded = name.uploaded;
        if meta.name.is_empty() {
            meta.name = name.name;
        }
        if meta.version.is_empty() {
            meta.version = name.version;
        }
    }
    Some(meta)
}

pub(crate) fn link(
    db: &Connection,
    variant: &str,
    mod_id: u32,
    file_id: Option<u32>,
) -> Result<()> {
    db.execute(
        "INSERT INTO nexus_files(variant_id,mod_id,file_id) VALUES(?1,?2,?3)
         ON CONFLICT(variant_id) DO UPDATE
         SET mod_id=excluded.mod_id,file_id=excluded.file_id,checked=NULL,outcome=NULL
         WHERE file_id IS NULL AND excluded.file_id IS NOT NULL",
        params![variant, mod_id, file_id],
    )?;
    Ok(())
}

/// Where an archive says that it comes from. `website` is what its installer names, if it does.
pub(crate) fn named(archive: &Path, website: Option<&str>) -> Option<Origin> {
    origin(archive).or_else(|| from_address(website?))
}

/// Called for each import. `website` is what the installer of the archive names, if it does.
pub(crate) fn remember(
    db: &Connection,
    variant: &str,
    archive: &Path,
    website: Option<&str>,
) -> Result<()> {
    if let Some(origin) = named(archive, website) {
        return link(db, variant, origin.mod_id, origin.file_id);
    }
    // Another version of the same mod most likely comes from the same page.
    let page = db
        .query_row(
            "SELECT n.mod_id FROM nexus_files n JOIN variants v ON v.id=n.variant_id
             WHERE v.mod_id=(SELECT mod_id FROM variants WHERE id=?1)
             ORDER BY v.rowid DESC LIMIT 1",
            [variant],
            |r| r.get(0),
        )
        .optional()?;
    page.map_or(Ok(()), |page| link(db, variant, page, None))
}

/// For the archives that were imported before Atrium knew about Nexus Mods.
pub(crate) fn catch_up(db: &Connection) -> Result<()> {
    let mut archives = db.prepare("SELECT variant_id,filename FROM archives")?;
    let mut rows = archives.query([])?;
    while let Some(row) = rows.next()? {
        if let Some(origin) = from_name(&row.get::<_, String>(1)?) {
            link(db, &row.get::<_, String>(0)?, origin.mod_id, None)?;
        }
    }
    Ok(())
}

/// Checks a file name from the internet. Returns nothing if Windows could not use it as is.
pub fn safe_name(raw: &str) -> Option<String> {
    check_path(raw, false)
        .map(|(name, _)| name)
        .filter(|name| !name.contains('/'))
}

/// Moves or deletes a file that just arrived. Virus scanners like to look into those right then,
/// so this tries again for two seconds.
pub fn patient<T>(action: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    retry(action)
}

impl Store {
    /// The versions with a known page, of one profile or of the whole library.
    pub fn nexus_sources(&self, profile: Option<&str>) -> Result<Vec<Source>> {
        let mut query = self.0.prepare(
            "SELECT n.variant_id,n.mod_id,n.file_id,a.filename,n.checked,n.outcome,n.ignored
             FROM nexus_files n LEFT JOIN archives a ON a.variant_id=n.variant_id
             WHERE ?1 IS NULL
                OR n.variant_id IN (SELECT variant_id FROM profile_mods WHERE profile_id=?1)
             ORDER BY n.rowid",
        )?;
        let sources = query.query_map([profile], |r| {
            Ok(Source {
                variant_id: r.get(0)?,
                mod_id: r.get(1)?,
                file_id: r.get(2)?,
                filename: r.get(3)?,
                checked: r.get(4)?,
                outcome: r
                    .get::<_, Option<String>>(5)?
                    .and_then(|text| serde_json::from_str(&text).ok()),
                ignored: r.get(6)?,
            })
        })?;
        Ok(sources.collect::<rusqlite::Result<_>>()?)
    }

    /// Sets or clears the page and file that a version came from.
    pub fn set_nexus_source(
        &mut self,
        variant: &str,
        source: Option<(u32, Option<u32>)>,
    ) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM nexus_files WHERE variant_id=?1", [variant])?;
        if let Some((mod_id, file_id)) = source {
            let exists = tx
                .prepare("SELECT 1 FROM variants WHERE id=?1")?
                .exists([variant])?;
            if !exists {
                return Err(removed());
            }
            link(&tx, variant, mod_id, file_id)?;
        }
        Ok(tx.commit()?)
    }

    /// Saves what a look for updates found. Skips versions whose page changed in the meantime.
    pub fn save_nexus_outcomes(&mut self, sources: &[Source]) -> Result<()> {
        let tx = self.0.transaction()?;
        {
            let mut update = tx.prepare(
                "UPDATE nexus_files SET file_id=?3,checked=?4,outcome=?5
                 WHERE variant_id=?1 AND mod_id=?2 AND (file_id IS NULL OR file_id=?3)",
            )?;
            for source in sources {
                let outcome = source
                    .outcome
                    .as_ref()
                    .and_then(|outcome| serde_json::to_string(outcome).ok());
                update.execute(params![
                    source.variant_id,
                    source.mod_id,
                    source.file_id,
                    source.checked,
                    outcome
                ])?;
            }
        }
        Ok(tx.commit()?)
    }

    /// Hides the update that the last look found for a version, or shows it again.
    pub fn ignore_update(&self, variant: &str, ignore: bool) -> Result<()> {
        self.0.execute(
            "UPDATE nexus_files SET ignored=CASE WHEN ?2 THEN json_extract(outcome,'$.fileId') END
             WHERE variant_id=?1",
            params![variant, ignore],
        )?;
        Ok(())
    }

    /// The name in the library of a version that this file is an update of. An import only counts
    /// as the same mod under the same name.
    pub fn updated_name(&self, mod_id: u32, file_id: u32) -> Result<Option<String>> {
        let mut query = self.0.prepare(
            "SELECT v.name,n.outcome FROM nexus_files n JOIN variants v ON v.id=n.variant_id
             WHERE n.mod_id=?1 AND n.outcome IS NOT NULL ORDER BY v.rowid DESC",
        )?;
        let mut rows = query.query([mod_id])?;
        while let Some(row) = rows.next()? {
            let outcome = serde_json::from_str(&row.get::<_, String>(1)?);
            if matches!(outcome, Ok(Outcome::Newer { file_id: newer, .. }) if newer == file_id) {
                return Ok(row.get(0)?);
            }
        }
        Ok(None)
    }

    /// Where the library keeps the archive of a version.
    pub fn archive_path(&self, variant: &str) -> Result<PathBuf> {
        let digest: Option<String> = self
            .0
            .query_row(
                "SELECT digest FROM archives WHERE variant_id=?1",
                [variant],
                |r| r.get(0),
            )
            .optional()?;
        let stored = library::stored(&self.1, &digest.ok_or_else(removed)?)?;
        Ok(stored.ok_or_else(removed)?.0)
    }

    /// The private folder for downloads, which is created if needed.
    pub fn downloads_folder(&self) -> Result<PathBuf> {
        let folder = self.1.join("downloads");
        fs::create_dir_all(&folder)?;
        if !real_directory(&self.1) || !real_directory(&folder) {
            return Err(Failure::new(
                "INVALID_LIBRARY",
                "The library must use local directories.",
            ));
        }
        Ok(folder)
    }
}

fn removed() -> Failure {
    Failure::new(
        "MISSING_VERSION",
        "This version is no longer in the library. Reload to see the latest list.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: &str = "Quiet Rivers 2 - Lite 48213 2 2026-08-03T09-41Z aB3dE9xYz.zip";
    const OLD: &str = "Quiet Rivers-48213-1-2-0-1600000000.7z";
    const META: &str = "[General]\r\ngameName=SkyrimSE\r\nmodID=48213\r\nfileID=900123\r\nname=\"Quiet Rivers\"\r\nversion=1.2.0\r\nrepository=Nexus\r\n[Other]\r\nmodID=1\r\n";
    const PAGE: &str =
        "https://www.nexusmods.com/skyrimspecialedition/mods/48213?tab=files&file_id=900123";

    fn found(name: &str) -> Option<(u32, String, String, Option<i64>)> {
        from_name(name).map(|o| (o.mod_id, o.name, o.version, o.uploaded))
    }
    fn expect(
        id: u32,
        name: &str,
        version: &str,
        uploaded: i64,
    ) -> Option<(u32, String, String, Option<i64>)> {
        Some((id, name.into(), version.into(), Some(uploaded)))
    }

    #[test]
    fn both_kinds_of_download_names() {
        assert_eq!(
            found(OLD),
            expect(48213, "Quiet Rivers", "1.2.0", 1_600_000_000)
        );
        assert_eq!(
            found(NEW),
            expect(48213, "Quiet Rivers 2 - Lite", "2", 1_785_750_060)
        );
        for (name, id, version) in [
            ("A-B - Patch-48213-v1-2b-1600000000.ZIP", 48213, "v1.2b"),
            ("Pines-48213-1-2-1600000000 (1).zip", 48213, "1.2"),
            ("Pines-48213-1-2-1600000000(12).rar", 48213, "1.2"),
            ("Pines-48213-1600000000.7z", 48213, ""),
            ("Pines-48213-2020-01-02-1600000000.7z", 48213, "2020.01.02"),
            ("Pines-48213-beta-10-1600000000.7z", 48213, "beta.10"),
            (
                "Pines 2020 48213 1.0-RC1 2026-08-03T09-41Z aB3dE9xYz-1-0-RC1.rar",
                48213,
                "1.0-RC1",
            ),
            (
                "Pines 48213 1.0 2026-08-03T09-41Z aB3dE9xYz (2).zip",
                48213,
                "1.0",
            ),
        ] {
            let origin = from_name(name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(
                (origin.mod_id, origin.version.as_str()),
                (id, version),
                "{name}"
            );
        }
    }

    #[test]
    fn similar_names_say_nothing() {
        for name in [
            "",
            "zip",
            ".zip",
            "Pines.zip",
            "Pines 1.2.zip",
            "Pines-1-2-1600000000.zip",
            "Pines-48213-1-2.zip",
            "Pines-48213-1-2-160000000.zip",
            "Pines-48213-1-2-+160000000.zip",
            "Pines-48213-1-2-1600000000",
            "Pines-48213-1-2-1600000000.txt",
            "-48213-1-2-1600000000.zip",
            "Pines-0048213-1-2-1600000000.zip",
            "Pines-99999999999-1-2-1600000000.zip",
            "Area-51-Extended-48213-1-0-1600000000.zip",
            "Pines 48213 1.0 2026-08-03T09-41 aB3dE9xYz.zip",
            "Pines 48213 1.0 2026-13-24T11-59Z aB3dE9xYz.zip",
            "Pines 48213 1.0 2026-08-03T09-41Z.zip",
            "Pines 48213 2026-08-03T09-41Z aB3dE9xYz.zip",
            "48213 1.0 2026-08-03T09-41Z aB3dE9xYz.zip",
            "2026-08-03 48213 1.0 backup.zip",
        ] {
            assert_eq!(from_name(name), None, "{name}");
        }
    }

    #[test]
    fn copies_are_the_same_download() {
        assert!(same_download("Quiet Rivers.zip", "quiet rivers (1).ZIP"));
        assert!(!same_download("Quiet Rivers.zip", "Quiet Rivers 1.zip"));
        assert!(!same_download("Quiet Rivers.zip", "Quiet Rivers.7z"));
    }

    #[test]
    fn times_in_every_spelling() {
        for (text, time) in [
            ("1970-01-01T00-00Z", Some(0)),
            ("2000-02-29T23-59Z", Some(951_868_740)),
            ("2019-02-01T12:00:00+00:00", Some(1_549_022_400)),
            ("2019-02-02 00:00:00 +0000", Some(1_549_065_600)),
            ("2026-12-27", Some(1_798_329_600)),
            ("", None),
            ("soon", None),
            ("2026-00-01", None),
            ("2026-01-01T24:00:00", None),
            ("20260101000000", None),
        ] {
            assert_eq!(unix_time(text), time, "{text}");
        }
    }

    #[test]
    fn addresses_of_mod_pages() {
        for (text, ids) in [
            (PAGE, Some((48213, Some(900_123)))),
            (
                " www.nexusmods.com/skyrimspecialedition/mods/48213/ ",
                Some((48213, None)),
            ),
            (
                "https://next.nexusmods.com/games/SkyrimSpecialEdition/mods/7",
                Some((7, None)),
            ),
            (
                "http://skyrimspecialedition.nexusmods.com/mods/7/?",
                Some((7, None)),
            ),
            ("https://www.nexusmods.com/skyrim/mods/48213", None),
            (
                "https://www.nexusmods.com/skyrimspecialedition/mods/0",
                None,
            ),
            (
                "https://www.nexusmods.com/skyrimspecialedition/users/48213",
                None,
            ),
            (
                "https://evilnexusmods.com/skyrimspecialedition/mods/48213",
                None,
            ),
            (
                "https://nexusmods.com.example/skyrimspecialedition/mods/48213",
                None,
            ),
            ("mailto:someone@nexusmods.com", None),
            ("", None),
        ] {
            let found = from_address(text).map(|o| (o.mod_id, o.file_id));
            assert_eq!(found, ids, "{text}");
        }
    }

    #[test]
    fn files_of_mod_organizer() {
        let origin = from_meta(META).unwrap();
        assert_eq!((origin.mod_id, origin.file_id), (48213, Some(900_123)));
        assert_eq!(
            (origin.name.as_str(), origin.version.as_str()),
            ("Quiet Rivers", "1.2.0")
        );
        for text in [
            "",
            "modID=48213",
            "[General]\nmodID=0\nfileID=0",
            "[General]\nmodID=-3",
            "[General]\ngameName=Skyrim\nmodID=48213",
            "[General]\nmodID=48213\nrepository=Example",
        ] {
            assert_eq!(from_meta(text), None, "{text}");
        }
    }

    #[test]
    fn damaged_text_never_panics() {
        for text in [NEW, OLD, META, PAGE] {
            let read = |bytes: &[u8]| {
                let text = String::from_utf8_lossy(bytes);
                let _ = (from_name(&text), from_meta(&text), from_address(&text));
                let _ = (unix_time(&text), safe_name(&text));
            };
            for at in 0..text.len() {
                read(&text.as_bytes()[..at]);
                read(&text.as_bytes()[at..]);
                for byte in [
                    0, b'-', b' ', b'0', b'9', b'(', b')', b'%', b'/', 0xc3, 0xff,
                ] {
                    let mut bytes = text.as_bytes().to_vec();
                    bytes[at] = byte;
                    read(&bytes);
                }
            }
        }
    }
}
