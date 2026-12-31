//! SKSE plugins and MCM save settings into the files of their mods while Skyrim runs. What became
//! of such a file belongs to the profile that was deployed then, and wins there over the file of
//! the same mod, whatever version that has. Deleting the file in the game folder is the way back.
//! Another mod that has the file too does not get these settings.
use super::*;
use plan::Owned;
use std::collections::BTreeMap;

/// Digests by `name`.
type Kept = BTreeMap<String, String>;

/// How `kept_settings` calls the file of a mod. Older versions of Atrium did not save the mod, and
/// carry these rows along without using them. No path has this character.
fn name(key: &str, from: Option<&String>) -> String {
    from.map_or(key.to_owned(), |id| format!("{key}|{id}"))
}
/// Its rows for this profile have the mod that each deployed file is from, instead of a digest. If
/// one has a `name` instead of a key, it is from `note_saved` and has the path of the file.
const FROM: &str = "";

pub(super) struct Settings {
    /// The profile that is deployed now. Without one, nobody knows whose settings these are.
    deployed: Option<String>,
    /// Those of this profile and of the next one, as they are after the deployment.
    all: BTreeMap<String, Kept>,
    /// The paths of those that `backups` does not have yet, by name.
    changed: BTreeMap<String, String>,
    /// The mod that each file is from, by the key of its path: now, and after the deployment.
    from: BTreeMap<String, String>,
    next: BTreeMap<String, String>,
}

impl Store {
    /// Notes that a mod has the files with these paths in Data now, as they are in the game folder.
    /// What becomes of them until the next deployment is newer than that mod.
    pub(crate) fn note_saved<'a>(
        &self,
        variant_id: &str,
        paths: impl IntoIterator<Item = &'a str>,
    ) -> Result<()> {
        let data = match Location::load(&self.0)?.game {
            true => "Data/",
            false => "",
        };
        let sql = "INSERT OR REPLACE INTO kept_settings
                   SELECT ?1,?2||'|'||mod_id,?3 FROM variants WHERE id=?4";
        let mut add = self.0.prepare(sql)?;
        for path in paths {
            let path = format!("{data}{path}");
            add.execute([FROM, &key(&path)?, &path, variant_id])?;
        }
        Ok(())
    }
}

impl Store {
    /// What a profile has in the place of a file of this mod, if there is anything. The key is the
    /// one in Data.
    pub(crate) fn kept_file(
        &self,
        profile: &str,
        key: &str,
        variant_id: &str,
    ) -> Result<Option<PathBuf>> {
        let key = match Location::load(&self.0)?.game {
            true => format!("data/{key}"),
            false => key.to_owned(),
        };
        let sql = "SELECT digest FROM kept_settings WHERE profile_id=?1 AND
                   path_key IN (?2,?2||'|'||(SELECT mod_id FROM variants WHERE id=?3))
                   ORDER BY length(path_key) DESC LIMIT 1";
        let mut find = self.0.prepare(sql)?;
        let rows = find.query_map([profile, &key, variant_id], |r| r.get::<_, String>(0));
        let mut found = rows?;
        let digest = found.next().transpose()?;
        let digest = digest.filter(|digest| preview::verified_backup(&self.1, digest));
        Ok(digest.map(|digest| self.1.join("backups").join(digest)))
    }
}

impl Settings {
    pub fn read(db: &Connection, deployed: Option<&str>, next: Option<&str>) -> Result<Self> {
        let mut all = BTreeMap::new();
        let mut find =
            db.prepare("SELECT path_key,digest FROM kept_settings WHERE profile_id=?1")?;
        for profile in deployed.into_iter().chain(next).chain([FROM]) {
            let rows = find.query_map([profile], |r| Ok((r.get(0)?, r.get(1)?)))?;
            all.insert(profile.to_owned(), rows.collect::<rusqlite::Result<_>>()?);
        }
        Ok(Self {
            deployed: deployed.map(str::to_owned),
            from: all.remove(FROM).unwrap_or_default(),
            all,
            changed: BTreeMap::new(),
            next: BTreeMap::new(),
        })
    }

    /// Notes the mod that a file is from after the deployment.
    pub fn now_from(&mut self, key: &str, id: &str) {
        if is_setting(key) {
            self.next.insert(key.to_owned(), id.to_owned());
        }
    }

    /// Takes over what became of the files that went into a mod since the last deployment.
    pub fn follow_saved(&mut self, folder: &Path) {
        let own = self.deployed.as_ref().and_then(|id| self.all.get_mut(id));
        let Some(own) = own else { return };
        for (name, path) in self.from.iter().filter(|(name, _)| name.contains('|')) {
            match preview::digest(&folder.join(path)) {
                None => drop(own.remove(name)),
                Some(now) => {
                    if own.insert(name.clone(), now.clone()).as_ref() != Some(&now) {
                        self.changed.insert(name.clone(), path.clone());
                    }
                }
            }
        }
    }

    /// Takes over what became of a deployed file. Returns false if that is not up to Atrium.
    pub fn follow(&mut self, key: &str, path: &str, old: &Owned, now: Option<&String>) -> bool {
        let own = self.deployed.as_ref().filter(|_| is_setting(key));
        let Some(own) = own.and_then(|id| self.all.get_mut(id)) else {
            return false;
        };
        let name = name(key, self.from.get(key));
        match now {
            None => drop(own.remove(&name)),
            Some(now) if *now == old.digest && !own.contains_key(&name) => (),
            Some(now) => {
                if own.insert(name.clone(), now.clone()).as_ref() != Some(now) {
                    self.changed.insert(name, path.to_owned());
                }
            }
        }
        true
    }

    /// What the profile has in the place of the file of the mod, which `now_from` got before. `now`
    /// is what is there.
    pub fn instead_of(
        &mut self,
        library: &Path,
        profile: &str,
        key: &str,
        of_mod: &str,
        now: Option<&String>,
    ) -> Option<String> {
        let own = self.all.get_mut(profile)?;
        let name = name(key, self.next.get(key));
        // One without a mod goes to the first that has the file.
        if let Some(kept) = own.remove(key) {
            own.entry(name.clone()).or_insert(kept);
            if let Some(path) = self.changed.remove(key) {
                self.changed.insert(name.clone(), path);
            }
        }
        let kept = own.get(&name)?.clone();
        let same = kept == of_mod;
        if !same && (now == Some(&kept) || preview::verified_backup(library, &kept)) {
            return Some(kept);
        }
        own.remove(&name);
        if self.deployed.as_deref() == Some(profile) {
            self.changed.remove(&name);
        }
        if !same {
            logs::error(format!(
                "Settings: the kept {key} is damaged or gone, so the one of the mod counts"
            ));
        }
        None
    }

    /// Whether the profile has its own settings with these contents there.
    pub fn has(&self, profile: &str, key: &str, digest: Option<&String>) -> bool {
        let name = name(key, self.next.get(key));
        let kept = self.all.get(profile).and_then(|own| own.get(&name));
        kept.is_some() && kept == digest
    }

    /// The path and the digest of what `backups` needs before anything moves.
    pub fn changed(&self) -> impl Iterator<Item = (&String, &String)> {
        let own = self.deployed.as_ref().and_then(|id| self.all.get(id));
        let digest = move |name| own.and_then(|own| own.get(name));
        let changed = self.changed.iter();
        changed.filter_map(move |(name, path)| Some((path, digest(name)?)))
    }

    pub fn save(&self, tx: &Connection) -> Result<()> {
        let mut add = tx.prepare("INSERT INTO kept_settings VALUES(?1,?2,?3)")?;
        let all = self.all.iter().map(|(profile, own)| (&**profile, own));
        for (profile, own) in all.chain([(FROM, &self.next)]) {
            tx.execute("DELETE FROM kept_settings WHERE profile_id=?1", [profile])?;
            for (name, digest) in own {
                add.execute([profile, name, digest])?;
            }
        }
        Ok(())
    }
}

/// Whether the name says that a file has settings. Copies of these are small.
pub(super) fn is_text(path: &str) -> bool {
    let end = path.rsplit('.').next().unwrap_or_default();
    ["ini", "json", "toml", "txt", "xml", "yaml"]
        .iter()
        .any(|settings| end.eq_ignore_ascii_case(settings))
}
/// Whether plugins write to this file while Skyrim runs, or BodySlide or Nemesis does. Elsewhere,
/// such as in meshes, it can be the work of a tool.
fn is_setting(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let in_data = path.strip_prefix("data/").unwrap_or(&path);
    let tools = [
        "calientetools/bodyslide/config.xml",
        "calientetools/bodyslide/bodyslide.xml",
        "calientetools/bodyslide/buildselection.xml",
        "nemesis_engine/nemesis.ini",
    ];
    // Most of that folder is for the menus of the game. Those of plugins have a folder of their own.
    let looks = in_data
        .strip_prefix("interface/")
        .filter(|name| name.contains('/'));
    tools.contains(&in_data)
        || is_text(in_data) && (in_data.starts_with("skse/plugins/") || in_data.starts_with("mcm/"))
        || looks.is_some_and(|name| name.ends_with(".ini") || name == "modex/user/settings.json")
}

#[cfg(test)]
#[test]
fn only_settings_of_plugins_and_mcm_are_followed() {
    for path in [
        "Data/SKSE/Plugins/hcInteraction.ini",
        "skse/plugins/a/b.JSON",
        "Data/MCM/Settings/Oak.ini",
        "Data/CalienteTools/BodySlide/Config.xml",
        "Data/CalienteTools/BodySlide/BodySlide.xml",
        "Data/CalienteTools/BodySlide/BuildSelection.xml",
        "Data/Nemesis_Engine/nemesis.ini",
        "Data/Interface/PhotoMode/styles.ini",
        "Data/Interface/Modex/user/settings.json",
    ] {
        assert!(is_setting(path), "{path}");
    }
    for path in [
        "Data/SKSE/Plugins/a.dll",
        "Data/SKSE/Plugins/a.log",
        "Data/meshes/a.txt",
        "Data/CalienteTools/BodySlide/SliderPresets/a.xml",
        "Data/Interface/MCM/a.json",
        "Data/Nemesis_Engine/mod/oak/info.ini",
        "enbseries.ini",
    ] {
        assert!(!is_setting(path), "{path}");
    }
}
