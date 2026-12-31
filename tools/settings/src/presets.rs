//! What a mod brings as a choice for many of its settings at once, such as `Quality.json` in the
//! folder `configsPresets` beside them. Only the settings that such a file names are changed.
use crate::entries;
use crate::menus::{Page, Setting};
use crate::value::Kind;
use serde::Serialize;
use serde_json::Value;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// More of them are something else.
const MOST: usize = 12;

#[derive(Serialize)]
pub struct Preset {
    title: String,
    /// The IDs of the settings, each with its value.
    values: Vec<(String, Value)>,
}

fn lower(name: Option<&OsStr>) -> String {
    let name = name.unwrap_or_default().to_string_lossy();
    name.to_lowercase()
}

/// The folders in this one that can have some.
pub fn folders(folder: &Path) -> Vec<PathBuf> {
    let mut all = entries(folder).unwrap_or_default();
    all.retain(|path| lower(path.file_name()).contains("preset") && path.is_dir());
    all
}

/// `file` has the settings, and `read` all of them in another file of this form. `shared` are the
/// `folders` in the one that all plugins share, which is long, so it is only looked through once.
pub fn read(
    file: &Path,
    shared: &[PathBuf],
    pages: &[Page],
    read: impl Fn(&Path) -> Vec<Setting>,
) -> Vec<Preset> {
    let folder = file.parent().unwrap_or(file);
    let folders = match lower(folder.file_name()) == "plugins" {
        true => {
            let name = lower(file.file_stem());
            let is_own = |path: &&PathBuf| lower(path.file_name()).starts_with(&name);
            shared.iter().filter(is_own).cloned().collect()
        }
        false => folders(folder),
    };
    let known: Vec<_> = pages.iter().flat_map(|page| &page.settings).collect();
    let mut all = Vec::new();
    for folder in folders {
        for preset in entries(&folder).unwrap_or_default() {
            if preset.extension() != file.extension() || !preset.is_file() {
                continue;
            }
            let named = read(&preset);
            let values: Vec<_> = named.iter().filter_map(|one| value(&known, one)).collect();
            // It is for something else, or for another version of the mod.
            if values.len() < 2 || values.len() * 2 < named.len() {
                continue;
            }
            let title = preset.file_stem().unwrap_or_default().to_string_lossy();
            all.push(Preset {
                title: title.into(),
                values,
            });
        }
    }
    if all.len() > MOST { Vec::new() } else { all }
}

/// Nothing if the mod has no such setting, or if it is a key, which belongs to the player.
fn value(known: &[&Setting], new: &Setting) -> Option<(String, Value)> {
    let old = known
        .iter()
        .find(|old| old.id.eq_ignore_ascii_case(&new.id))?;
    let value = match (&old.kind, &new.value) {
        (Kind::Key { .. }, _) => return None,
        // Only a comment beside the settings says that this is a switch.
        (Kind::Toggle, Value::Number(on)) => (on.as_i64()? == 1).into(),
        (_, value) => value.clone(),
    };
    let is_same = std::mem::discriminant(&value) == std::mem::discriminant(&old.value);
    is_same.then(|| (old.id.clone(), value))
}
