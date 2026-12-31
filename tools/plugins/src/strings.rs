//! The names that the game shows. Its own plugins and some mods keep them in files with
//! translations: `Strings\Skyrim_English.STRINGS`, in the Data folder or in an archive.
use crate::Data;
use crate::archive::Archive;
use crate::file::{text, u32_at};
use std::collections::HashMap;
use std::fs;

/// The texts of one plugin by their numbers.
#[derive(Default)]
pub struct Strings {
    bytes: Vec<u8>,
    places: HashMap<u32, usize>,
}

impl Strings {
    /// Without the file, or if it is damaged, there are just no names.
    pub fn read(plugin: &str, data: &Data) -> Self {
        let found = Self::find(plugin, data).and_then(Self::parse);
        found.unwrap_or_default()
    }

    fn find(plugin: &str, data: &Data) -> Option<Vec<u8>> {
        let plugin = plugin.rsplit_once('.')?.0;
        let start = format!("{}_", plugin.to_lowercase());
        let loose = || {
            let files = data.files("Strings").ok()?.into_iter();
            let files = files.map(|(name, path)| (name.to_lowercase(), path));
            fs::read(choose(files, &start)?).ok()
        };
        let archives = [plugin, "Skyrim - Patch", "Skyrim - Interface"];
        let mut archives = archives
            .iter()
            .filter_map(|name| data.find(&format!("{name}.bsa")));
        loose().or_else(|| {
            archives.find_map(|path| {
                let (mut archive, files) = Archive::open(&path, |folder| folder == "strings")?;
                let names = files.into_iter().filter_map(|(file, place)| {
                    Some((file.strip_prefix("strings\\")?.to_string(), place))
                });
                archive.unpack(choose(names, &start)?, usize::MAX)
            })
        })
    }

    fn parse(bytes: Vec<u8>) -> Option<Self> {
        let count = u32_at(&bytes, 0)? as usize;
        let start = count.checked_mul(8)?.checked_add(8)?;
        let entries = bytes.get(8..start)?.chunks(8);
        let place = |entry| Some((u32_at(entry, 0)?, start + u32_at(entry, 4)? as usize));
        let places = entries.filter_map(place).collect();
        Some(Self { bytes, places })
    }

    pub fn get(&self, field: &[u8]) -> String {
        let place = u32_at(field, 0).and_then(|number| self.places.get(&number));
        let found = place.and_then(|place| self.bytes.get(*place..));
        found.map(text).unwrap_or_default()
    }
}

/// The file with the names for a plugin. The names of the files are in lower case.
///
/// shortcut: English if it is there. The game itself takes `sLanguage` from its INI file, read
/// that if somebody plays in another language and has the English texts too.
fn choose<T>(files: impl Iterator<Item = (String, T)>, start: &str) -> Option<T> {
    let language = |name: &str| {
        let language = name.strip_prefix(start)?.strip_suffix(".strings")?;
        Some((language != "english", language.to_string()))
    };
    let files = files.filter_map(|(name, file)| Some((language(&name)?, file)));
    files.min_by(|a, b| a.0.cmp(&b.0)).map(|(_, file)| file)
}
