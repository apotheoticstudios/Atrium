//! Settings files that newer versions of some SKSE plugins only read from a folder of their own,
//! and older ones only at the top of Data. Mods bring them for the older ones, so a deployment puts
//! them where the installed version looks. The library keeps them as they are.
use super::{data_path, is_digest};
use crate::{launcher::version_of, Result};
use rusqlite::{Connection, OptionalExtension};
use std::{collections::HashMap, path::Path};

pub(super) struct Place {
    /// Key of the plugin in Data.
    pub dll: &'static str,
    /// The first major version that reads the folder.
    since: u32,
    /// What the names of its settings files contain.
    mark: &'static str,
    pub folder: &'static str,
}
/// From the source code of each plugin at <https://github.com/powerof3>.
pub(super) const PLACES: [Place; 4] = [
    Place {
        dll: "skse/plugins/po3_keyworditemdistributor.dll",
        since: 5,
        mark: "_KID",
        folder: "KeywordItemDistributor",
    },
    Place {
        dll: "skse/plugins/po3_baseobjectswapper.dll",
        since: 4,
        mark: "_SWAP",
        folder: "BaseObjectSwapper",
    },
    Place {
        dll: "skse/plugins/po3_animobjectswapper.dll",
        since: 3,
        mark: "_ANIO",
        folder: "AnimObjectSwapper",
    },
    Place {
        dll: "skse/plugins/po3_craftingrecipedistributor.dll",
        since: 5,
        mark: "_CRD",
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
    /// Whether the plugin reads a file with this path in Data, as `get_configs` of CLibUtil decides.
    /// The case matters: `Swapper.ini` is for a plugin Swapper.esp. Spell Perk Item Distributor
    /// still reads its files at the top of Data.
    pub fn takes(&self, path: &str) -> bool {
        path.ends_with(".ini")
            && path.contains(self.mark)
            && !path.contains("_DISTR")
            && !path.contains('/')
    }
    /// The key in the folder of a file with this key at the top of Data.
    pub fn inside(&self, key: &str) -> String {
        format!("{}/{key}", self.folder.to_ascii_lowercase())
    }
}

/// The plugins that get files from the top of Data, by the key that these have there.
#[derive(Default)]
pub(super) struct Moved(HashMap<String, &'static Place>);
impl Moved {
    /// Every mod has the same file under a key, so one that spells it right is enough.
    pub fn add<'a>(
        &mut self,
        place: &'static Place,
        files: impl Iterator<Item = (&'a str, &'a str)>,
    ) {
        let own = files.filter(|(_, path)| place.takes(path));
        self.0.extend(own.map(|(key, _)| (key.to_owned(), place)));
    }
    pub fn get(&self, key: &str) -> Option<&'static Place> {
        self.0.get(key).copied()
    }
    /// The key at the top of Data of a file that is in the folder now.
    pub fn outside<'a>(&self, key: &'a str) -> Option<&'a str> {
        let (_, name) = key.split_once('/')?;
        let place = self.get(name)?;
        (place.inside(name) == key).then_some(name)
    }
}

/// The key of the file that this mod has, if a deployment puts it elsewhere and `key` is there.
pub(crate) fn own_key<'a>(db: &Connection, variant: &str, key: &'a str) -> Result<Option<&'a str>> {
    let top = key.split_once('/').map(|(_, name)| name);
    let Some(top) = top.filter(|name| PLACES.iter().any(|place| place.inside(name) == key)) else {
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
        "SELECT substr(path_key,length(?1)+1) FROM managed_files
         WHERE path_key GLOB ?1||'*'||?2||'*.ini' AND path_key NOT GLOB ?1||'*/*'",
    )?;
    // The names count as the mods spell them. The file on the drive can have another one.
    let mut mods = db.prepare_cached(
        "SELECT f.display_path FROM deployment d
         JOIN profile_mods r ON r.profile_id=d.profile_id AND r.enabled
         JOIN variant_files f ON f.variant_id=r.variant_id
             AND f.path_key IN (?1,'data/'||?1,'root/data/'||?1)",
    )?;
    for place in &PLACES {
        let dll = format!("{data}{}", place.dll);
        let dll = find
            .query_row([dll], |r| r.get::<_, String>(0))
            .optional()?;
        if !dll.is_some_and(|digest| place.counts(library, &digest)) {
            continue;
        }
        let keys = top.query_map([data, &place.mark.to_ascii_lowercase()], |r| r.get(0))?;
        for key in keys.collect::<rusqlite::Result<Vec<String>>>()? {
            let mut paths = mods.query([key])?;
            while let Some(r) = paths.next()? {
                let path = data_path(&r.get::<_, String>(0)?);
                if path.is_some_and(|(path, _)| place.takes(&path)) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}
