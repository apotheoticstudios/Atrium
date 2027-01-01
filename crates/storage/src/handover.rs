//! Gives the INI files, the load order and the saves of a profile to Skyrim, which only looks for
//! them in Documents and AppData, and takes back what changed there.
//!
//! - What was there before is kept and comes back when the profile leaves the game.
//! - The record is saved before a file is written, and every file is replaced in one step. A file
//!   that still is what it was before is never taken for a change of the game. So the one from
//!   before comes back between the texts of two records.
//! - INI files are compared by setting, and load orders by plugin. Only what the game changed goes
//!   into the profile. A load order that lost most of its plugins is damage and is not taken over.
//! - A profile without an INI file of its own uses the shared one.
//! - Atrium can set the size in which Skyrim runs. It is only in the file that the game gets, so the
//!   profile and the shared file keep theirs.
//! - Saves are copied both ways if the profile does not share them. Skyrim deletes old autosaves
//!   itself, so a save that is gone also leaves the profile. The last ones stay in `removed`.
//!
//! shortcut: saves take their space twice. A junction from Documents into the library would avoid
//! that, once somebody can test it on Windows.
#[cfg(test)]
mod random_tests;
#[cfg(test)]
mod tests;

use crate::{
    backups, check,
    events::{FileChange, Happened},
    ini,
    ini::IniSetting,
    journal,
    launcher::is_regular,
    library, logs,
    path_key::fold,
    plugins::{self, Line},
    profile_data::{self, Group, INI},
    runs::{store_name, Places},
    screen::{self, PREFS},
    unpack::hex,
    Failure, Inspect, Result, Store, Target,
};
use rusqlite::params;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};

const LIST: &str = "plugins.txt";
const SAVES: &str = "saves";
/// Removed saves that stay.
const MOST_REMOVED: usize = 50;
/// The largest INI file or load order.
const TEXT: u64 = 16 << 20;

const DISABLED: Failure = Failure::new(
    "GAME_DISABLED",
    "Atrium does not change Skyrim's own files yet. That starts once it was tested on Windows.",
);

struct Handed {
    path: PathBuf,
    profile: String,
    name: String,
    written: Vec<u8>,
    original: Option<Vec<u8>>,
}

/// Changes one setting in an INI file of a profile.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IniChange {
    /// Skyrim.ini, SkyrimPrefs.ini or SkyrimCustom.ini.
    pub file: String,
    pub section: String,
    pub key: String,
    /// None removes it.
    pub value: Option<String>,
}

pub(crate) const WRITE_PROTECTED: Failure = Failure::new(
    "WRITE_PROTECTED",
    "Atrium cannot write this file. Remove its write protection and close programs that use it, then try again.",
);
/// A small file, or None if there is none.
pub(crate) fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    crate::runs::watch::read(path, TEXT)
        .map(Some)
        .ok_or_else(|| {
            let failure = Failure::new(
                "UNREADABLE",
                "Atrium cannot read this file. It is a link, in use, or much too large.",
            );
            failure.about(name)
        })
}
/// Puts a new file with this text there.
pub(crate) fn write(path: &Path, text: &[u8]) -> Result<()> {
    let folder = path.parent().unwrap_or(path);
    let put = || {
        fs::create_dir_all(folder)?;
        let mut file = tempfile::Builder::new()
            .prefix(".atrium-")
            .tempfile_in(folder)?;
        file.write_all(text)?;
        file.as_file().sync_all()?;
        journal::put(file, path)
    };
    put().map_err(|error: std::io::Error| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        logs::error(format!("Writing {name}: {error}"));
        WRITE_PROTECTED.about(name)
    })
}
/// Makes a file that has the text `now` what it was before.
fn put(path: &Path, now: Option<&[u8]>, original: Option<&[u8]>) -> Result<()> {
    match original {
        _ if now == original => Ok(()),
        Some(original) => write(path, original),
        None => Ok(journal::retry(|| fs::remove_file(path))?),
    }
}

impl Store {
    fn handed(&self) -> Result<Vec<Handed>> {
        let sql = "SELECT path,profile_id,name,written,original FROM handed_over ORDER BY path";
        let mut find = self.0.prepare(sql)?;
        let rows = find.query_map([], |r| {
            Ok(Handed {
                path: PathBuf::from(r.get::<_, String>(0)?),
                profile: r.get(1)?,
                name: r.get(2)?,
                written: r.get(3)?,
                original: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    fn record(&self, handed: &Handed) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO handed_over(path,profile_id,name,written,original)
             VALUES(?1,?2,?3,?4,?5)",
            params![
                handed.path.to_string_lossy(),
                handed.profile,
                handed.name,
                handed.written,
                handed.original
            ],
        )?;
        Ok(())
    }

    /// Whether a profile keeps its saves for itself.
    pub fn has_own_saves(&self, id: &str) -> Result<bool> {
        let sql = "SELECT 1 FROM own_saves WHERE profile_id=?1";
        Ok(self.0.prepare(sql)?.exists([id])?)
    }
    pub fn set_own_saves(&self, target: &Target, own: bool) -> Result<()> {
        check(&self.0, target)?;
        let sql = match own {
            true => "INSERT OR IGNORE INTO own_saves VALUES(?1)",
            false => "DELETE FROM own_saves WHERE profile_id=?1",
        };
        self.0.execute(sql, [&target.id])?;
        Ok(())
    }

    /// The settings in each INI file of a profile.
    pub fn ini_settings(&self, target: &Target) -> Result<Vec<(String, Vec<IniSetting>)>> {
        let _guard = library::lock(&self.1)?;
        check(&self.0, target)?;
        let folder = profile_data::folder(&self.1, &target.id, Group::Ini)?;
        let mut files = Vec::new();
        for name in INI {
            if let Some(text) = read(&folder.join(name))? {
                files.push((name.to_owned(), ini::read(&plugins::decode(&text))));
            }
        }
        Ok(files)
    }
    /// Changes settings in the INI files of a profile. The game gets them with the next start.
    pub fn set_ini(&self, target: &Target, changes: &[IniChange]) -> Result<()> {
        let _guard = library::lock(&self.1)?;
        check(&self.0, target)?;
        let folder = profile_data::folder(&self.1, &target.id, Group::Ini)?;
        let mut texts = BTreeMap::new();
        for change in changes {
            let name = INI
                .iter()
                .find(|name| name.eq_ignore_ascii_case(&change.file));
            let bad = |text: &str| text.chars().any(char::is_control);
            let value = change.value.as_deref().unwrap_or_default();
            let odd = change.key.trim().is_empty()
                || change.key.contains('=')
                || change.key.trim().starts_with([';', '#', '['])
                || change.section.contains([']', '['])
                || [&change.section, &change.key, value].into_iter().any(bad);
            let name = name.filter(|_| !odd).ok_or(Failure::new(
                "INVALID_SETTING",
                "Enter a section, a name and a value that fit on one line of an INI file.",
            ))?;
            if !texts.contains_key(name) {
                texts.insert(name, read(&folder.join(name))?.unwrap_or_default());
            }
            let text = texts.entry(name).or_default();
            let value = change.value.as_deref().map(plugins::encode);
            ini::set(text, &change.section, &change.key, value.as_deref());
        }
        for (name, text) in texts {
            write(&folder.join(name), &text)?;
        }
        Ok(())
    }

    /// Gives Skyrim the files of this profile, right before it starts, with this width and height.
    pub fn hand_over(
        &mut self,
        target: &Target,
        places: &Places,
        size: Option<[u32; 2]>,
    ) -> Result<()> {
        if !cfg!(any(test, feature = "game-folder")) {
            return Err(DISABLED);
        }
        let request = Inspect {
            target: target.clone(),
            draft: None,
        };
        let analysis = self.inspect(request, None)?.analysis;
        let _guard = library::lock(&self.1)?;
        check(&self.0, target)?;
        let event = self
            .2
            .begin("settings", "Settings for Skyrim", Some(target));
        let result = self.give(target, places, size, analysis.as_ref());
        if let Ok(changes) = &result {
            event.files(None, changes.iter().cloned());
        }
        event.end(result.map(drop))
    }
    fn give(
        &mut self,
        target: &Target,
        places: &Places,
        size: Option<[u32; 2]>,
        analysis: Option<&crate::preview::Analysis>,
    ) -> Result<Vec<FileChange>> {
        self.take_all()?;
        let game = self.selected_game()?.filter(|game| game.valid);
        let game = game.ok_or(Failure::new("NO_GAME", "Choose your Skyrim folder first."))?;
        let store = store_name(Path::new(&game.folder));
        let own_saves = self.has_own_saves(&target.id)?;

        let mut wanted = Vec::new();
        if let Some(documents) = &places.documents {
            let folder = documents.join("My Games").join(store);
            let mine = profile_data::folder(&self.1, &target.id, Group::Ini)?;
            for name in INI {
                let path = folder.join(name);
                let mut text = read(&mine.join(name))?;
                if own_saves && name == "SkyrimCustom.ini" {
                    let shared = self.shared(&path)?;
                    let text = text.get_or_insert_with(|| shared.unwrap_or_default());
                    let saves = format!("Saves\\Atrium\\{}\\", target.id);
                    ini::set(text, "General", "sLocalSavePath", Some(saves.as_bytes()));
                    ini::set(text, "General", "bUseMyGamesDirectory", Some(b"1"));
                }
                wanted.push((path, name, text));
            }
            let saves = folder.join("Saves/Atrium").join(&target.id);
            if own_saves {
                let mine = profile_data::folder(&self.1, &target.id, Group::Saves)?;
                fs::create_dir_all(&saves)?;
                let (here, there) = (self::saves(&mine)?, self::saves(&saves)?);
                // Somebody can delete a save while the profile is not in the game, which still has
                // its copy. Without another one in `removed`, it stays.
                let removed = self::saves(&mine.join("removed")).unwrap_or_default();
                for (name, file) in &there {
                    let old = removed.get(name).filter(|_| !here.contains_key(name));
                    if old.is_some_and(|old| !old.differs(file)) {
                        journal::retry(|| fs::remove_file(saves.join(&file.name)))?;
                    }
                }
                for (name, file) in &here {
                    if there.get(name).is_none_or(|known| known.differs(file)) {
                        copy(&mine.join(&file.name), &saves.join(&file.name))?;
                    }
                }
                let written = marks(&self::saves(&saves)?);
                self.record(&Handed {
                    path: saves,
                    profile: target.id.clone(),
                    name: SAVES.into(),
                    written: serde_json::json!(written).to_string().into_bytes(),
                    original: None,
                })?;
            }
        }
        if let (Some(local), Some(analysis)) = (&places.local, analysis) {
            let plugins = self.load_order(&target.id, analysis)?;
            // Skyrim loads its own files first whatever a list says.
            let lines = plugins.iter().filter(|plugin| !plugin.fixed);
            let lines = lines.map(|plugin| Line {
                name: plugin.name.clone(),
                enabled: plugin.enabled,
            });
            let text = plugins::write(&lines.collect::<Vec<_>>());
            wanted.push((local.join(store).join("Plugins.txt"), LIST, Some(text)));
        }

        let mut changes = Vec::new();
        for (path, name, text) in wanted {
            changes.extend(match name {
                PREFS => self.give_prefs(target, &path, text, size)?,
                _ => self.give_text(target, &path, name, text)?,
            });
        }
        Ok(changes)
    }
    /// The file that a profile without one of its own uses.
    fn shared(&self, path: &Path) -> Result<Option<Vec<u8>>> {
        let handed = self.handed()?.into_iter().find(|one| one.path == path);
        handed.map_or_else(|| read(path), |handed| Ok(handed.original))
    }
    /// Skyrim can start in the size that it has, so nothing about the size ends in a failure.
    fn give_prefs(
        &self,
        target: &Target,
        path: &Path,
        text: Option<Vec<u8>>,
        size: Option<[u32; 2]>,
    ) -> Result<Option<FileChange>> {
        let plain = match &text {
            Some(text) => Some(text.clone()),
            None => self.shared(path)?,
        };
        match (size, plain.clone()) {
            (Some(size), Some(mut sized)) => {
                screen::set(&mut sized, size);
                match self.give_text(target, path, PREFS, Some(sized)) {
                    Err(failure) => screen::tell(failure.message),
                    done => return done,
                }
            }
            (Some(_), None) => screen::tell(format!(
                "there is no {PREFS} yet. Skyrim's launcher makes it"
            )),
            (None, _) => (),
        }
        self.give_text(target, path, PREFS, text)
            .or_else(|failure| {
                // An earlier start can have left another size in a file that is write-protected now.
                let now = read(path)?.zip(plain);
                if !now.is_some_and(|(now, plain)| screen::is_only_size(&now, &plain)) {
                    return Err(failure);
                }
                screen::tell(failure.message);
                Ok(None)
            })
    }
    /// Puts this text there, or without one what was there before Atrium.
    fn give_text(
        &self,
        target: &Target,
        path: &Path,
        name: &str,
        text: Option<Vec<u8>>,
    ) -> Result<Option<FileChange>> {
        let now = read(path)?;
        let old = self.handed()?.into_iter().find(|one| one.path == path);
        let Some(text) = text else {
            return old.map_or(Ok(None), |old| self.put_back(&old, now.as_deref()));
        };
        let is_known = old.is_some();
        let original = old.map_or_else(|| now.clone(), |handed| handed.original);
        // What is there now was in the last record. If Atrium stops before it writes the new text,
        // it would look like a change of the game, which the original never does.
        if is_known && now.as_ref() != Some(&text) {
            put(path, now.as_deref(), original.as_deref())?;
        }
        self.record(&Handed {
            path: path.to_owned(),
            profile: target.id.clone(),
            name: name.into(),
            written: text.clone(),
            original,
        })?;
        // Only the catalogue knows whose file this is and what was there, and it can break. An
        // earlier try may have failed here, so what it left is no reason to skip this.
        backups::note(&self.0)?;
        if now.as_ref() == Some(&text) {
            return Ok(None);
        }
        write(path, &text)?;
        Ok(Some(change(name, now.as_deref(), Some(&text))))
    }

    /// Takes over into the profile what the game or its launcher changed. Call it after a run and
    /// when Atrium starts.
    pub fn take_back(&mut self) -> Result<()> {
        if self.handed()?.is_empty() {
            return Ok(());
        }
        // Nobody asks again before the next Launch, and the user can change the same things until then.
        let _guard = library::wait(&self.1, &mut |_| true)?;
        self.take_all()
    }
    fn take_all(&self) -> Result<()> {
        for handed in self.handed()? {
            // The files of a profile stay on disk after it is deleted, but nobody needs them.
            let sql = "SELECT 1 FROM profiles WHERE id=?1";
            if self.0.prepare(sql)?.exists([&handed.profile])? {
                self.take_one(handed)?;
            }
        }
        Ok(())
    }
    fn take_one(&self, mut handed: Handed) -> Result<()> {
        if handed.name == SAVES {
            return self.take_saves(handed);
        }
        let Some(now) = read(&handed.path)? else {
            return Ok(());
        };
        // Atrium stopped before it wrote the file, or something else put the old one back.
        if now == handed.written || Some(&now) == handed.original.as_ref() {
            return Ok(());
        }
        if handed.name == LIST {
            let (old, new) = (plugins::parse(&handed.written), plugins::parse(&now));
            if old != new {
                if 2 * new.len() < old.len() {
                    logs::error(
                        "Plugins.txt lost most of its plugins, so the profile keeps its load order",
                    );
                    return Ok(());
                }
                let saved = self.saved_lines(&handed.profile)?;
                let lines = plugins::with_rest(new, saved, |line| line.key());
                profile_data::save_plugin_list(&self.1, &handed.profile, &plugins::write(&lines))?;
                self.remember_now(&handed.profile, "changed by Skyrim")?;
            }
        } else {
            let folder = profile_data::folder(&self.1, &handed.profile, Group::Ini)?;
            let mine = folder.join(&handed.name);
            let Some(mut settings) = ini::difference(&handed.written, &now) else {
                return Ok(());
            };
            let own = read(&mine)?;
            let is_own = own.is_some();
            let mut text = own.or(handed.original.take()).unwrap_or_default();
            if handed.name == PREFS && screen::get(&handed.written) != screen::get(&text) {
                // The size is from Atrium, so the profile keeps its own whatever the game makes of it.
                settings.retain(|(section, key, _)| !screen::is_size(section, key));
            }
            for (section, key, value) in &settings {
                ini::set(&mut text, section, key, value.as_deref());
            }
            if is_own {
                // Two steps, but doing this again changes nothing.
                write(&mine, &text)?;
                let sql = "SELECT original FROM handed_over WHERE path=?1";
                handed.original = self
                    .0
                    .query_row(sql, [handed.path.to_string_lossy()], |r| r.get(0))?;
            } else {
                handed.original = Some(text);
            }
            let count = settings.len();
            logs::write(
                logs::Level::Info,
                logs::Source::Atrium,
                format!(
                    "{}: took over {count} settings that Skyrim changed",
                    handed.name
                ),
            );
        }
        handed.written = now;
        self.record(&handed)?;
        self.note_outside();
        Ok(())
    }
    fn take_saves(&self, mut handed: Handed) -> Result<()> {
        let known: BTreeMap<String, Mark> =
            serde_json::from_slice(&handed.written).unwrap_or_default();
        let mine = profile_data::folder(&self.1, &handed.profile, Group::Saves)?;
        // Nothing at all there is more likely a missing drive than a wish.
        let there = match saves(&handed.path) {
            Ok(there) if !there.is_empty() => there,
            _ => return Ok(()),
        };
        let (here, now) = (saves(&mine)?, marks(&there));
        for (name, file) in &there {
            // Somebody can put another one of this name into the profile, which the game did not
            // write to since.
            let played = known.get(name) != now.get(name);
            if here.get(name).is_none_or(|own| played && own.differs(file)) {
                copy(&handed.path.join(&file.name), &mine.join(&file.name))?;
            }
        }
        let gone = known.keys().filter(|name| !there.contains_key(*name));
        let gone: Vec<_> = gone.filter_map(|name| here.get(name)).collect();
        set_aside(&mine, &gone)?;
        handed.written = serde_json::json!(now).to_string().into_bytes();
        self.record(&handed)
    }

    /// Moves saves of a profile to its folder `removed`, together with what SKSE stored for them.
    pub fn remove_saves(&self, target: &Target, files: &[String]) -> Result<()> {
        let _guard = library::lock(&self.1)?;
        check(&self.0, target)?;
        self.take_all()?;
        let mine = profile_data::folder(&self.1, &target.id, Group::Saves)?;
        let here = saves(&mine)?;
        let gone = pick(&here, files)?;
        // The game would bring back the copy that it has.
        for handed in self.handed()? {
            if handed.name == SAVES && handed.profile == target.id {
                for file in &gone {
                    let copy = handed.path.join(&file.name);
                    if copy.try_exists()? {
                        journal::retry(|| fs::remove_file(&copy))?;
                    }
                }
            }
        }
        set_aside(&mine, &gone)
    }

    /// Copies saves of a profile to another one, which keeps those of the same name that it has.
    pub fn copy_saves(&self, from: &Target, files: &[String], to: &Target) -> Result<()> {
        let _guard = library::lock(&self.1)?;
        check(&self.0, from)?;
        check(&self.0, to)?;
        self.take_all()?;
        let folder = |target: &Target| profile_data::folder(&self.1, &target.id, Group::Saves);
        let (source, dest) = (folder(from)?, folder(to)?);
        let (here, there) = (saves(&source)?, saves(&dest)?);
        let picked = pick(&here, files)?;
        if let Some(taken) = picked
            .iter()
            .find(|file| there.contains_key(&fold(&file.name)))
        {
            let failure = Failure::new("SAVE_EXISTS", "The other profile has a save of this name.");
            return Err(failure.about(&taken.name));
        }
        for file in picked {
            copy(&source.join(&file.name), &dest.join(&file.name))?;
        }
        Ok(())
    }

    /// Gives the settings back after a purge. That is done already, so a file that cannot be
    /// written now is no failure of it, and `settle_settings` tries again.
    pub(crate) fn leave_game(&mut self) {
        if let Err(failure) = self.give_back() {
            let text = format!("Settings from before: {} {}", failure.code, failure.message);
            logs::error(text);
        }
    }
    /// What was left to do when Atrium quit. Call this when it starts, unless Skyrim still runs.
    pub fn settle_settings(&mut self) -> Result<()> {
        match self.deployment_state()?.deployed {
            Some(_) => self.take_back(),
            None => self.give_back(),
        }
    }

    /// Puts everything back that was there before a profile came into the game.
    pub fn give_back(&mut self) -> Result<()> {
        if self.handed()?.is_empty() {
            return Ok(());
        }
        let _guard = library::wait(&self.1, &mut |_| true)?;
        let event = self.2.begin("settings", "Settings from before", None);
        let put = || -> Result<Vec<FileChange>> {
            self.take_all()?;
            let mut changes = Vec::new();
            for handed in self.handed()? {
                if handed.name == SAVES {
                    let sql = "DELETE FROM handed_over WHERE path=?1";
                    self.0.execute(sql, [handed.path.to_string_lossy()])?;
                    continue;
                }
                let now = read(&handed.path)?;
                changes.extend(self.put_back(&handed, now.as_deref())?);
            }
            Ok(changes)
        };
        let result = put();
        if let Ok(changes) = &result {
            event.files(None, changes.iter().cloned());
        }
        event.end(result.map(drop))
    }
    fn put_back(&self, handed: &Handed, now: Option<&[u8]>) -> Result<Option<FileChange>> {
        let original = handed.original.as_deref();
        put(&handed.path, now, original)?;
        let sql = "DELETE FROM handed_over WHERE path=?1";
        self.0.execute(sql, [handed.path.to_string_lossy()])?;
        self.note_outside();
        Ok((now != original).then(|| change(&handed.name, now, original)))
    }
}

/// For the record, with the names that `runs` gives to these folders.
fn change(name: &str, before: Option<&[u8]>, after: Option<&[u8]>) -> FileChange {
    let digest = |text: Option<&[u8]>| text.map(|text| hex(Sha256::new_with_prefix(text)));
    let folder = if name == LIST { "AppData" } else { "Documents" };
    FileChange {
        path: format!(
            "{folder}/{}",
            if name == LIST { "Plugins.txt" } else { name }
        ),
        kind: match (before, after) {
            (None, _) => Happened::Added,
            (_, None) => Happened::Removed,
            _ => Happened::Changed,
        },
        before: digest(before),
        after: digest(after),
        bytes: after.map(|text| text.len() as u64),
        written: None,
        source: None,
        from: None,
    }
}

/// Moves saves of a profile to `removed`, where the last ones stay.
fn set_aside(mine: &Path, files: &[&SaveFile]) -> Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let removed = mine.join("removed");
    fs::create_dir_all(&removed)?;
    for file in files {
        journal::retry(|| fs::rename(mine.join(&file.name), removed.join(&file.name)))?;
    }
    let mut old: Vec<_> = saves(&removed)?.into_values().collect();
    old.sort_by_key(|file| std::cmp::Reverse(file.written));
    for file in old.into_iter().skip(MOST_REMOVED) {
        fs::remove_file(removed.join(file.name))?;
    }
    Ok(())
}
/// The wanted saves of a folder, each with what SKSE stored for it.
fn pick<'a>(from: &'a BTreeMap<String, SaveFile>, wanted: &[String]) -> Result<Vec<&'a SaveFile>> {
    let mut picked = Vec::new();
    for name in wanted {
        let key = fold(name);
        picked.push(
            from.get(&key)
                .ok_or_else(|| Failure::new("MISSING_SAVE", "This save is gone.").about(name))?,
        );
        let start = key.strip_suffix(".ess").unwrap_or(&key);
        picked.extend(from.get(&format!("{start}.skse")));
    }
    Ok(picked)
}

struct SaveFile {
    name: String,
    bytes: u64,
    written: Option<SystemTime>,
}
impl SaveFile {
    /// Drives round times differently, some to two seconds.
    fn differs(&self, other: &Self) -> bool {
        let apart = self.written.zip(other.written).map(|(a, b)| {
            a.duration_since(b)
                .unwrap_or_else(|error| error.duration())
                .as_secs()
        });
        self.bytes != other.bytes || apart.is_none_or(|seconds| seconds > 2)
    }
}
/// The size of a save and when it was written, in milliseconds since 1970.
type Mark = (u64, Option<u64>);
fn marks(saves: &BTreeMap<String, SaveFile>) -> BTreeMap<String, Mark> {
    let mark = |file: &SaveFile| {
        let since = file.written?.duration_since(SystemTime::UNIX_EPOCH).ok()?;
        Some(since.as_millis() as u64)
    };
    let all = saves.iter();
    all.map(|(name, file)| (name.clone(), (file.bytes, mark(file))))
        .collect()
}
/// The saves directly in a folder, by the key of their name.
fn saves(folder: &Path) -> Result<BTreeMap<String, SaveFile>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !Group::Saves.takes(&name) || !is_regular(&entry.path()) {
            continue;
        }
        let meta = entry.metadata()?;
        let file = SaveFile {
            bytes: meta.len(),
            written: meta.modified().ok(),
            name: name.clone(),
        };
        files.insert(fold(&name), file);
    }
    Ok(files)
}
/// Replaces a save in one step and keeps its time.
pub(crate) fn copy(from: &Path, to: &Path) -> Result<()> {
    let mut input = File::open(from)?;
    let folder = to.parent().unwrap_or(to);
    let mut file = tempfile::Builder::new()
        .prefix(".atrium-")
        .tempfile_in(folder)?;
    std::io::copy(&mut input, file.as_file_mut())?;
    file.as_file().set_modified(input.metadata()?.modified()?)?;
    file.as_file().sync_all()?;
    Ok(journal::put(file, to)?)
}
