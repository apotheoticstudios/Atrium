//! Settings files that newer versions of some SKSE plugins only read from a folder of their own,
//! and older ones only at the top of Data. Mods bring them for the older ones, so a deployment puts
//! them where the installed version looks. The library keeps them as they are.
use super::is_digest;
use crate::{launcher::version_of, Result};
use rusqlite::{Connection, OptionalExtension};
use std::path::Path;

pub(super) struct Place {
    /// Key of the plugin in Data.
    pub dll: &'static str,
    /// The first major version that reads the folder.
    since: u32,
    /// How the keys of its settings files end.
    ending: &'static str,
    pub folder: &'static str,
}
/// From the source code of each plugin at <https://github.com/powerof3>. Spell Perk Item Distributor
/// still reads *_DISTR.ini at the top of Data.
pub(super) const PLACES: [Place; 4] = [
    Place {
        dll: "skse/plugins/po3_keyworditemdistributor.dll",
        since: 5,
        ending: "_kid.ini",
        folder: "KeywordItemDistributor",
    },
    Place {
        dll: "skse/plugins/po3_baseobjectswapper.dll",
        since: 4,
        ending: "_swap.ini",
        folder: "BaseObjectSwapper",
    },
    Place {
        dll: "skse/plugins/po3_animobjectswapper.dll",
        since: 3,
        ending: "_anio.ini",
        folder: "AnimObjectSwapper",
    },
    Place {
        dll: "skse/plugins/po3_craftingrecipedistributor.dll",
        since: 5,
        ending: "_crd.ini",
        folder: "CraftingRecipeDistributor",
    },
];

impl Place {
    /// Whether this file of the library is a version of the plugin that reads the folder.
    pub fn counts(&self, library: &Path, digest: &str) -> bool {
        // Only a well-formed digest may name a file in the library.
        let version = is_digest(digest).then(|| library.join("blobs").join(digest));
        let version = version.and_then(|dll| version_of(&dll));
        let major = version.and_then(|v| v.split('.').next()?.parse::<u32>().ok());
        major.is_some_and(|major| major >= self.since)
    }
    fn is_settings(&self, name: &str) -> bool {
        name.ends_with(self.ending) && !name.contains('/')
    }
    /// The key in the folder of a file at the top of Data.
    pub fn inside(&self, key: &str) -> Option<String> {
        let own = self.is_settings(key);
        own.then(|| format!("{}/{key}", self.folder.to_ascii_lowercase()))
    }
    /// The key at the top of Data of a file in the folder.
    pub fn outside<'a>(&self, key: &'a str) -> Option<&'a str> {
        let (folder, name) = key.split_once('/')?;
        let own = folder.eq_ignore_ascii_case(self.folder) && self.is_settings(name);
        own.then_some(name)
    }
}

/// The key at the top of Data of a settings file in one of the folders.
fn outside(key: &str) -> Option<&str> {
    PLACES.iter().find_map(|place| place.outside(key))
}

/// The key of the file that this mod has, if a deployment puts it elsewhere and `key` is there.
pub(crate) fn own_key<'a>(db: &Connection, variant: &str, key: &'a str) -> Result<Option<&'a str>> {
    let Some(top) = outside(key) else {
        return Ok(None);
    };
    let mut has = db.prepare_cached(
        "SELECT 1 FROM variant_files
         WHERE variant_id=?1 AND path_key IN (?2,'data/'||?2,'root/data/'||?2)",
    )?;
    let own = !has.exists([variant, key])? && has.exists([variant, top])?;
    Ok(own.then_some(top))
}

/// Whether an older version of Atrium deployed such files to the top of Data, where the plugin that
/// it deployed with them does not look. `data` is how the keys of files in Data begin.
pub(crate) fn misplaced(db: &Connection, library: &Path, data: &str) -> Result<bool> {
    let mut find = db.prepare_cached("SELECT digest FROM managed_files WHERE path_key=?1")?;
    let mut top = db.prepare_cached(
        "SELECT 1 FROM managed_files WHERE path_key GLOB ?1||'*'||?2 AND path_key NOT GLOB ?1||'*/*'",
    )?;
    for place in &PLACES {
        let dll = format!("{data}{}", place.dll);
        let dll = find
            .query_row([dll], |r| r.get::<_, String>(0))
            .optional()?;
        if dll.is_some_and(|digest| place.counts(library, &digest))
            && top.exists([data, place.ending])?
        {
            return Ok(true);
        }
    }
    Ok(false)
}
