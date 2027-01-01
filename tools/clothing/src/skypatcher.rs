//! Reads which NPCs get an outfit from SkyPatcher. SPID overrides it, so we must not.
use crate::person::{Fits, Person, all, any, same, without};
use crate::spid::What;
use atrium_plugins::{Data, Game, Id};
use std::collections::BTreeMap;
use std::{fs, io};

/// In lower case, and what it is in the game.
type Value = (String, Option<Id>);

/// A line that gives outfits.
#[derive(Debug)]
pub struct Line {
    pub place: String,
    pub gives: Vec<(What, Id)>,
    /// The filters with their values.
    filters: Vec<(String, Vec<Value>)>,
}

/// `filterByRaces=Skyrim.esm|13746,NordRace:outfitDefault=Mod.esp|800`
fn line(game: &Game, place: String, text: &str) -> Option<Line> {
    let (mut gives, mut filters) = (Vec::new(), Vec::new());
    if text.trim_start().starts_with(';') {
        return None;
    }
    for part in text.split(':') {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim().to_lowercase(), value.trim());
        if value.is_empty() || same(value, "none") {
            continue;
        }
        let what = match key.as_str() {
            "outfitdefault" => Some(What::Outfit),
            "outfitsleep" => Some(What::Sleep),
            _ => None,
        };
        if let Some(what) = what {
            let outfit = find(game, value).and_then(|id| game.outfit(id));
            gives.extend(outfit.map(|outfit| (what, outfit.id)));
        } else if key.starts_with("filterby") || key.starts_with("restrictto") {
            let values = value.split(',').map(str::trim);
            let values = values.map(|text| (text.to_lowercase(), find(game, text)));
            filters.push((key, values.collect()));
        }
    }
    (!gives.is_empty()).then_some(Line {
        place,
        gives,
        filters,
    })
}

/// All rules for outfits, also those in folders in the folder. Many mods bring such files for those
/// who have SkyPatcher. Without it they do nothing.
pub fn read(game: &Game, data: &Data) -> io::Result<Vec<Line>> {
    if data.find("SKSE/Plugins/SkyPatcher.dll").is_none() {
        return Ok(Vec::new());
    }
    let mut files = data.files_below("SKSE/Plugins/SkyPatcher/npc")?;
    files.retain(|(name, _)| name.rsplit('/').next().unwrap_or(name).contains(".ini"));
    files.sort();
    let mut all = Vec::new();
    for (name, path) in files {
        let text = fs::read(&path)?;
        for (text, number) in String::from_utf8_lossy(&text).lines().zip(1..) {
            let place = format!("SkyPatcher: {name}, line {number}");
            all.extend(line(game, place, text));
        }
    }
    Ok(all)
}

fn find(game: &Game, text: &str) -> Option<Id> {
    match text.split_once('|') {
        Some((plugin, id)) => {
            let id = id.trim();
            let id = id.strip_prefix("0x").unwrap_or(id);
            game.find(&format!("0x{id}~{plugin}"))
        }
        None => game.find(text),
    }
}

/// The filters that choose somebody. All others only take somebody away.
const CHOOSE: [&str; 9] = [
    "filterbynpcs",
    "filterbyraces",
    "filterbydefaultoutfits",
    "filterbyclass",
    "filterbycombatstyle",
    "filterbytemplate",
    "filterbyfactions",
    "filterbykeywords",
    "filterbyeditoridcontains",
];

impl Line {
    /// One kind of filter is enough, other than with SPID. Only what excludes and restricts must
    /// hold as well, and not even that for NPCs with their ID in the line.
    pub fn fits(&self, game: &Game, person: &Person) -> Fits {
        let not = |fits: Fits| fits.map(|fits| !fits);
        let has = |(_, id): &Value| id.map_or(Some(false), |id| person.has(id, without(game, id)));
        let called = |(_, id): &Value| match id.and_then(|id| game.other(id)) {
            Some(keyword) => person.is_called(&keyword.editor_id.to_lowercase()),
            None => Some(false),
        };
        let editor_id = person.npc.editor_id.to_lowercase();
        let like = |(text, _): &Value| Some(editor_id.contains(text));
        let own = |(_, id): &Value| Some(*id == Some(person.npc.id));
        let home = game.home(person.npc.id).map_or("", |home| &home.name);
        let is_home = |(name, _): &Value| Some(same(name, home));

        let mut named = false;
        let (mut kinds, mut must) = (BTreeMap::<_, Vec<_>>::new(), Vec::new());
        for (key, values) in &self.filters {
            let one = |test: &dyn Fn(&Value) -> Fits| any(values.iter().map(test));
            let each = |test: &dyn Fn(&Value) -> Fits| all(values.iter().map(test));
            let fits = match key.as_str() {
                "filterbymodnames" if one(&is_home) == Some(false) => return Some(false),
                "filterbymodnames" => continue,
                "filterbynpcs" => one(&own),
                "filterbyraces"
                | "filterbydefaultoutfits"
                | "filterbyclass"
                | "filterbyfactionsor"
                | "restricttoraces" => one(&has),
                "filterbyfactions" => each(&has),
                "filterbykeywords" => each(&called),
                "filterbykeywordsor" => one(&called),
                "filterbyeditoridcontains" => each(&like),
                "filterbyeditoridcontainsor" => one(&like),
                "filterbygender" | "restricttogender" if values[0].0 == "female" => {
                    person.is_female()
                }
                "filterbygender" | "restricttogender" => not(person.is_female()),
                "filterbynpcsexcluded" => not(one(&own)),
                "filterbyfactionsexcluded" | "filterbyclassexclude" => not(one(&has)),
                "filterbykeywordsexcluded" => not(one(&called)),
                "filterbyeditoridcontainsexcluded" => not(one(&like)),
                // Nothing here knows the others.
                _ => None,
            };
            if key == "filterbynpcs" && fits == Some(true) {
                named = true;
            }
            // "filterByFactions" and "filterByFactionsOr" are one kind.
            let kind = key.trim_end_matches("or");
            if CHOOSE.contains(&kind) {
                kinds.entry(kind).or_default().push(fits);
            } else {
                must.push(fits);
            }
        }
        if named {
            return Some(true);
        }
        // Without a filter that chooses, it is about everybody.
        let chosen = match kinds.is_empty() {
            true => Some(true),
            false => any(kinds.into_values().map(all)),
        };
        all([chosen, all(must)])
    }
}
