//! Tells Pandora where the game is and where its output goes.
//!
//! Since 4.2 it ignores `--output`, and a saved folder of the game counts more than `--tesv`. What
//! counts is its `Settings.json`, which is beside the program since 4.4 and was in %LOCALAPPDATA%
//! before. Every version has a folder there, so both places get the same.
use crate::{
    handover::{read, write, WRITE_PROTECTED},
    runs::Places,
    Failure, Result, Store, Target,
};
use serde_json::{json, Map, Value};
use std::path::Path;

const FILE: &str = "Settings.json";
/// What it calls Skyrim, also the one for VR.
const GAME: &str = "SkyrimSE";
const DAMAGED: Failure = Failure::new(
    "PANDORA_SETTINGS",
    "These settings of Pandora are damaged, so it would write into the game folder. Delete this file, then try again.",
);

impl Store {
    /// Gives Pandora the folders of this profile. It must not start if that fails.
    pub(crate) fn settle_pandora(
        &self,
        program: &Path,
        target: &Target,
        output: &str,
        places: &Places,
    ) -> Result<()> {
        let data = self.folder_for(Some(target), program, "data")?;
        let beside = program.parent().map(Path::to_owned);
        let local = places.local.as_ref();
        let local = local.map(|local| local.join("Pandora Behaviour Engine"));
        for folder in beside.into_iter().chain(local) {
            settle(&folder.join(FILE), data.as_deref(), output)?;
        }
        Ok(())
    }
}

fn settle(path: &Path, data: Option<&str>, output: &str) -> Result<()> {
    let old = read(path)?;
    let text = old.as_deref().unwrap_or_default();
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    let damaged = || DAMAGED.about(path.display());
    // Pandora takes an empty file for none.
    let mut settings = match text {
        [] => Value::Null,
        text => serde_json::from_slice(text).map_err(|_| damaged())?,
    };
    let before = settings.clone();
    let mut set = || {
        let games = inside(&mut settings)?.entry("games").or_insert(Value::Null);
        let game = inside(inside(games)?.entry(GAME).or_insert(Value::Null))?;
        if let Some(data) = data {
            game.insert("gameDataPath".into(), json!(data));
        }
        game.insert("outputPath".into(), json!(output));
        Some(())
    };
    set().ok_or_else(damaged)?;
    if settings == before {
        return Ok(());
    }
    // Windows would refuse to replace it.
    if old.is_some() && path.metadata()?.permissions().readonly() {
        return Err(WRITE_PROTECTED.about(path.display()));
    }
    // This makes a new file. The old one can be the same as one in the library.
    write(
        path,
        &serde_json::to_vec_pretty(&settings).map_err(|_| damaged())?,
    )
}
/// The entries of an object, or of a new one in place of nothing.
fn inside(value: &mut Value) -> Option<&mut Map<String, Value>> {
    if value.is_null() {
        *value = json!({});
    }
    value.as_object_mut()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const DATA: Option<&str> = Some(r"D:\Skyrim\Data");
    fn saved(path: &Path) -> Value {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn its_settings_keep_everything_else() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Pandora/Settings.json");
        let game = json!({ "gameDataPath": DATA, "outputPath": "one" });
        // It never ran, or it left an empty file.
        settle(&path, DATA, "one").unwrap();
        assert_eq!(saved(&path), json!({ "games": { "SkyrimSE": game } }));
        fs::write(&path, "").unwrap();
        settle(&path, DATA, "one").unwrap();
        assert_eq!(saved(&path), json!({ "games": { "SkyrimSE": game } }));

        let old = r#"{"app":{"theme":"Dark","size":1.5},"new":[1,null],
            "games":{"Other":{"outputPath":"x"},"SkyrimSE":{"outputPath":"y","extra":true}}}"#;
        fs::write(&path, format!("\u{feff}{old}")).unwrap();
        settle(&path, DATA, "two").unwrap();
        let expected = json!({
            "app": { "theme": "Dark", "size": 1.5 },
            "new": [1, null],
            "games": {
                "Other": { "outputPath": "x" },
                "SkyrimSE": { "gameDataPath": DATA, "outputPath": "two", "extra": true },
            },
        });
        assert_eq!(saved(&path), expected);
        // Without a chosen game, Pandora goes on looking for it itself.
        settle(&path, None, "three").unwrap();
        assert_eq!(
            saved(&path)["games"]["SkyrimSE"]["gameDataPath"],
            json!(DATA)
        );
    }

    #[test]
    fn settings_that_cannot_be_read_or_written_stay_as_they_are() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        for text in ["{", "[]", r#"{"games":3}"#, r#"{"games":{"SkyrimSE":"x"}}"#] {
            fs::write(&path, text).unwrap();
            let failure = settle(&path, DATA, "one").unwrap_err();
            assert_eq!(failure.code, "PANDORA_SETTINGS");
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(settle(&path, DATA, "one").unwrap_err().code, "UNREADABLE");
        fs::remove_dir(&path).unwrap();

        settle(&path, DATA, "one").unwrap();
        let writable = path.metadata().unwrap().permissions();
        let mut locked = writable.clone();
        locked.set_readonly(true);
        fs::set_permissions(&path, locked).unwrap();
        // Nothing has to change.
        settle(&path, DATA, "one").unwrap();
        let failure = settle(&path, DATA, "two").unwrap_err();
        assert_eq!(failure.code, "WRITE_PROTECTED");
        assert_eq!(saved(&path)["games"]["SkyrimSE"]["outputPath"], "one");
        fs::set_permissions(&path, writable).unwrap();
    }

    #[test]
    fn a_file_of_the_library_does_not_change() {
        let dir = tempfile::tempdir().unwrap();
        let (own, path) = (dir.path().join("blob"), dir.path().join(FILE));
        fs::write(&own, "{}").unwrap();
        fs::hard_link(&own, &path).unwrap();
        settle(&path, DATA, "one").unwrap();
        assert_eq!(fs::read_to_string(&own).unwrap(), "{}");
        assert_eq!(saved(&path)["games"]["SkyrimSE"]["outputPath"], "one");
    }
}
