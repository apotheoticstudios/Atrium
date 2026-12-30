//! SKSE plugins and MCM save settings into the files of their mods while Skyrim runs. What became
//! of such a file belongs to the profile that was deployed then, and wins there over the file of
//! the mod, whatever version that has. Deleting the file in the game folder is the way back.
use super::*;
use plan::Owned;
use std::collections::BTreeMap;

/// Digests by the key of the path.
type Kept = BTreeMap<String, String>;

pub(super) struct Settings {
    /// The profile that is deployed now. Without one, nobody knows whose settings these are.
    deployed: Option<String>,
    /// Those of this profile and of the next one, as they are after the deployment.
    all: BTreeMap<String, Kept>,
    /// The paths of those that `backups` does not have yet, by key.
    changed: BTreeMap<String, String>,
}

impl Settings {
    pub fn read(db: &Connection, deployed: Option<&str>, next: Option<&str>) -> Result<Self> {
        let mut all = BTreeMap::new();
        let mut find =
            db.prepare("SELECT path_key,digest FROM kept_settings WHERE profile_id=?1")?;
        for profile in deployed.into_iter().chain(next) {
            let rows = find.query_map([profile], |r| Ok((r.get(0)?, r.get(1)?)))?;
            all.insert(profile.to_owned(), rows.collect::<rusqlite::Result<_>>()?);
        }
        Ok(Self {
            deployed: deployed.map(str::to_owned),
            all,
            changed: BTreeMap::new(),
        })
    }

    /// Takes over what became of a deployed file. Returns false if that is not up to Atrium.
    pub fn follow(&mut self, key: &str, path: &str, old: &Owned, now: Option<&String>) -> bool {
        let own = self.deployed.as_ref().filter(|_| is_setting(key));
        let Some(own) = own.and_then(|id| self.all.get_mut(id)) else {
            return false;
        };
        match now {
            None => drop(own.remove(key)),
            Some(now) if *now == old.digest && !own.contains_key(key) => (),
            Some(now) => {
                if own.insert(key.to_owned(), now.clone()).as_ref() != Some(now) {
                    self.changed.insert(key.to_owned(), path.to_owned());
                }
            }
        }
        true
    }

    /// What the profile has in the place of the file of the mod. `now` is what is there.
    pub fn instead_of(
        &mut self,
        library: &Path,
        profile: &str,
        key: &str,
        of_mod: &str,
        now: Option<&String>,
    ) -> Option<String> {
        let own = self.all.get_mut(profile)?;
        let kept = own.get(key)?.clone();
        let same = kept == of_mod;
        if !same && (now == Some(&kept) || preview::verified_backup(library, &kept)) {
            return Some(kept);
        }
        own.remove(key);
        if self.deployed.as_deref() == Some(profile) {
            self.changed.remove(key);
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
        let kept = self.all.get(profile).and_then(|own| own.get(key));
        kept.is_some() && kept == digest
    }

    /// The path and the digest of what `backups` needs before anything moves.
    pub fn changed(&self) -> impl Iterator<Item = (&String, &String)> {
        let own = self.deployed.as_ref().and_then(|id| self.all.get(id));
        let digest = move |key| own.and_then(|own| own.get(key));
        let changed = self.changed.iter();
        changed.filter_map(move |(key, path)| Some((path, digest(key)?)))
    }

    pub fn save(&self, tx: &Connection) -> Result<()> {
        let mut add = tx.prepare("INSERT INTO kept_settings VALUES(?1,?2,?3)")?;
        for (profile, own) in &self.all {
            tx.execute("DELETE FROM kept_settings WHERE profile_id=?1", [profile])?;
            for (key, digest) in own {
                add.execute([profile, key, digest])?;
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
        "nemesis_engine/nemesis.ini",
    ];
    tools.contains(&in_data)
        || is_text(in_data) && (in_data.starts_with("skse/plugins/") || in_data.starts_with("mcm/"))
}

#[cfg(test)]
#[test]
fn only_settings_of_plugins_and_mcm_are_followed() {
    for path in [
        "Data/SKSE/Plugins/hcInteraction.ini",
        "skse/plugins/a/b.JSON",
        "Data/MCM/Settings/Oak.ini",
        "Data/CalienteTools/BodySlide/Config.xml",
        "Data/Nemesis_Engine/nemesis.ini",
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
