//! What the files of other mods and of the user say to OBody NG and OSkin NG. Never changed. How
//! the files add up, and what decides, is as in OBody NG 5.3.3 and OSkin NG 1.3.0.
use crate::bodygen::BodyGen;
use crate::files::Files;
use crate::general::Item;
use crate::rules::{Sex, Who, is_fine, lists};
use atrium_plugins::{Data, Game, Id, Npc, Part};
use serde::Deserialize;
use serde::de::{DeserializeOwned, Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::Value;
use shared::person::any;
use std::collections::{HashMap, HashSet};
use std::fmt::{self, Formatter};
use std::path::Path;
use std::{fs, io};

pub const OBODY: &str = "SKSE/Plugins/OBody/obody_includes";
pub const OSKIN: &str = "SKSE/Plugins/OSkin/oskin_includes";
const PACKS: &str = "SKSE/Plugins/OSkin/oskin_packs";
/// Our own file in both folders. OSkin NG asks the files from the last name to the first, and what the
/// user chose here counts before other mods. Only its own file from the game, `~ZZZ`, is later.
pub const OWN: &str = "~Atrium looks.json";
/// Its name until 2027-01-01, which is still there until the looks are made again.
pub const OLD: &str = "Atrium looks.json";

/// All files with settings in a folder, without ours, in the order of both mods.
fn settings<T: DeserializeOwned>(data: &Data, folder: &str) -> io::Result<Vec<(String, T)>> {
    let mut all = Vec::new();
    for (name, file) in data.files(folder)? {
        let small = name.to_lowercase();
        if small.ends_with(".json") && ![OWN, OLD].iter().any(|own| small == own.to_lowercase()) {
            all.extend(json_of(&file)?.map(|json| (name, json)));
        }
    }
    Ok(all)
}

/// None if it is damaged. The mod that it is for cannot read it either, and `damaged` names it.
fn json_of<T: DeserializeOwned>(file: &Path) -> io::Result<Option<T>> {
    let bytes = fs::read(file)?;
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    Ok(serde_json::from_slice(text).ok())
}

/// The files with settings that nobody can read, with the folder that they are in.
pub fn damaged(data: &Data) -> io::Result<Vec<String>> {
    let main = [OBODY_MAIN, OSKIN_MAIN].into_iter();
    let main = main.map(|name| (name.to_owned(), data.find(&format!("SKSE/Plugins/{name}"))));
    let mut all: Vec<_> = main
        .filter_map(|(name, file)| Some((name, file?)))
        .collect();
    for folder in [OBODY, OSKIN, PACKS] {
        let folder_name = folder.rsplit('/').next().unwrap_or_default();
        let files = data.files(folder)?.into_iter();
        all.extend(files.map(|(name, file)| (format!("{folder_name}/{name}"), file)));
    }
    let mut damaged = Vec::new();
    for (name, file) in all {
        if name.to_lowercase().ends_with(".json") && json_of::<Value>(&file)?.is_none() {
            damaged.push(name);
        }
    }
    Ok(damaged)
}

/// The settings of the user, and the files that mods add to them, with their names.
fn all_settings<T: DeserializeOwned>(
    data: &Data,
    main: &str,
    folder: &str,
) -> io::Result<Vec<(String, T)>> {
    let mut all = Vec::new();
    if let Some(main) = data.find(&format!("SKSE/Plugins/{main}")) {
        all.extend(json_of(&main)?.map(|json| (String::new(), json)));
    }
    let more = settings(data, folder)?.into_iter();
    all.extend(more.map(|(name, value)| (name.to_lowercase(), value)));
    Ok(all)
}

const OBODY_MAIN: &str = "OBody_presetDistributionConfig.json";
const OSKIN_MAIN: &str = "OSkin_skinDistributionConfig.json";

/// Folders of other mods that OSkin NG takes as packs, by name.
pub fn skin_packs(data: &Data) -> io::Result<Vec<(String, Value)>> {
    let mut packs = Vec::new();
    for (file, mut value) in settings::<Value>(data, PACKS)? {
        match value.get_mut("packs").map(Value::take) {
            Some(Value::Object(several)) => packs.extend(several),
            Some(_) => (),
            None => {
                let name = Path::new(&file).file_stem().unwrap_or_default();
                let name = name.to_string_lossy();
                packs.push((name.into_owned(), value));
            }
        }
    }
    Ok(packs)
}

pub fn skin_mixes(data: &Data) -> io::Result<Vec<(String, Value)>> {
    let mut mixes = Vec::new();
    for (_, mut file) in all_settings::<Value>(data, OSKIN_MAIN, OSKIN)? {
        if let Some(Value::Object(some)) = file.get_mut("skinMixes").map(Value::take) {
            mixes.extend(some);
        }
    }
    Ok(mixes)
}

/// JSON with the entries of an object in their order, since the first that fits counts.
#[derive(Clone, Deserialize)]
#[serde(untagged)]
enum Json {
    Object(Entries),
    List(Vec<Json>),
    Text(String),
    Flag(bool),
    Other(IgnoredAny),
}

#[derive(Clone, Default)]
struct Entries(Vec<(String, Json)>);

impl<'de> Deserialize<'de> for Entries {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct InOrder;
        impl<'de> Visitor<'de> for InOrder {
            type Value = Entries;

            fn expecting(&self, to: &mut Formatter) -> fmt::Result {
                to.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Entries, A::Error> {
                let mut all = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    all.push(entry);
                }
                Ok(Entries(all))
            }
        }
        from.deserialize_map(InOrder)
    }
}

impl Json {
    fn entries(&self) -> &[(String, Json)] {
        match self {
            Self::Object(entries) => &entries.0,
            _ => &[],
        }
    }

    /// Nothing if it is not there.
    fn get(&self, key: &str) -> &Json {
        let entry = self.entries().iter().find(|(name, _)| name == key);
        entry.map_or(&Self::Other(IgnoredAny), |(_, value)| value)
    }

    fn is_there(&self, key: &str) -> bool {
        self.entries().iter().any(|(name, _)| name == key)
    }

    /// The entries of a list, or the names in an object.
    fn texts(&self) -> Vec<String> {
        match self {
            Self::List(all) => {
                let texts = all.iter().filter_map(|value| match value {
                    Self::Text(text) => Some(text.clone()),
                    _ => None,
                });
                texts.collect()
            }
            _ => self
                .entries()
                .iter()
                .map(|(name, _)| name.clone())
                .collect(),
        }
    }

    /// Single NPCs by plugin and ID, the ID in a list or as a name.
    fn npcs(&self, game: &Game) -> Vec<(Id, &Json)> {
        let mut npcs = Vec::new();
        for (plugin, ids) in self.entries() {
            let named = ids.entries().iter().map(|(id, value)| (id.clone(), value));
            let listed = ids.texts().into_iter().map(|id| (id, ids));
            let all: Vec<_> = match ids {
                Self::Object(_) => named.collect(),
                _ => listed.collect(),
            };
            let find = |id| game.find(&format!("0x{id}~{plugin}"));
            npcs.extend(
                all.into_iter()
                    .filter_map(|(id, value)| Some((find(id)?, value))),
            );
        }
        npcs
    }
}

/// What both mods can tell NPCs apart by, besides single ones.
#[derive(Clone, Copy)]
enum By {
    Faction,
    Class,
    /// All that have the NPC.
    Plugin,
    /// The one that made the NPC.
    Home,
    Race,
}

/// In the order in which OBody NG asks.
const GROUPS: [(By, &str); 4] = [
    (By::Faction, "faction"),
    (By::Class, "class"),
    (By::Plugin, "npcPlugin"),
    (By::Race, "race"),
];
const LEFT_OUT: [(By, &str); 3] = [
    (By::Home, "blacklistedNpcsPlugin"),
    (By::Race, "blacklistedRaces"),
    (By::Class, "blacklistedClasses"),
];
const ENDS: [(Sex, &str); 2] = [(Sex::Female, "Female"), (Sex::Male, "Male")];

/// The EditorIDs or the plugins that surely fit an NPC, whatever the game picks for it.
fn known(game: &Game, npc: &Npc, by: By) -> Vec<String> {
    let of_all = |part, ids: &dyn Fn(&Npc) -> Vec<Id>| {
        let sources = game.sources(npc, part);
        let mut all = sources.iter().map(|from| ids(from));
        let mut same = all.next().unwrap_or_default();
        for more in all {
            same.retain(|id| more.contains(id));
        }
        same
    };
    let name = |id: Id| match game.race(id) {
        Some(race) => Some(race.editor_id.clone()),
        None => game.other(id).map(|other| other.editor_id.clone()),
    };
    let ids = match by {
        By::Faction => of_all(Part::Factions, &|from| from.factions.clone()),
        By::Race => of_all(Part::Traits, &|from| from.race.into_iter().collect()),
        By::Class => npc.class.into_iter().collect(),
        By::Plugin => return game.plugins_of(npc.id).map(|p| p.name.clone()).collect(),
        By::Home => {
            return game
                .home(npc.id)
                .map(|p| p.name.clone())
                .into_iter()
                .collect();
        }
    };
    ids.into_iter().filter_map(name).collect()
}

/// Presets by the name of who gets them. An entry of a later file takes the place of an earlier.
type Named = Vec<(String, Vec<String>)>;

fn put(all: &mut Named, name: &str, presets: Vec<String>) {
    match all.iter_mut().find(|(known, _)| known == name) {
        Some((_, known)) => *known = presets,
        None => all.push((name.to_owned(), presets)),
    }
}

/// All settings together.
#[derive(Default)]
pub struct Others {
    ids: HashMap<Id, Vec<String>>,
    names: HashMap<String, Vec<String>>,
    without_ids: HashSet<Id>,
    without_names: HashSet<String>,
    /// For women and men, by `LEFT_OUT` and `GROUPS`.
    left_out: [[Vec<String>; 3]; 2],
    groups: [[Named; 4]; 2],
    /// Presets that nobody gets by chance.
    not_by_chance: Vec<String>,
    /// Whether the user has turned the shapes off, for women and men.
    off: [bool; 2],
    pub bodygen: BodyGen,
    pub skins: SkinRules,
}

impl Others {
    pub fn read(files: &Files, game: &Game) -> io::Result<Self> {
        let mut others = Self::default();
        for (name, file) in all_settings::<Json>(&files.data, OBODY_MAIN, OBODY)? {
            // Only the settings of the user can turn it off.
            if name.is_empty() {
                others.off = off(file.get("disablePresetDistribution"));
            }
            others.remove(file.get("remove"), game);
            others.add(&file, game);
        }
        others.bodygen = BodyGen::read(files, game)?;
        others.skins = SkinRules::read(&files.data, game)?;
        Ok(others)
    }

    fn add(&mut self, file: &Json, game: &Game) {
        for (id, presets) in file.get("npcFormID").npcs(game) {
            self.ids.insert(id, looks(presets));
        }
        for (name, presets) in file.get("npc").entries() {
            self.names.insert(name.clone(), looks(presets));
        }
        let without = file.get("blacklistedNpcsFormID").npcs(game);
        self.without_ids
            .extend(without.into_iter().map(|(id, _)| id));
        self.without_names
            .extend(file.get("blacklistedNpcs").texts());
        let chance = file.get("blacklistedPresetsFromRandomDistribution");
        self.not_by_chance.extend(chance.texts());
        for (sex, end) in ENDS {
            for (all, (_, key)) in self.left_out[sex as usize].iter_mut().zip(LEFT_OUT) {
                all.extend(file.get(&format!("{key}{end}")).texts());
            }
            for (all, (_, key)) in self.groups[sex as usize].iter_mut().zip(GROUPS) {
                for (name, presets) in file.get(&format!("{key}{end}")).entries() {
                    put(all, name, looks(presets));
                }
            }
        }
    }

    /// A file can take back what those before it say.
    fn remove(&mut self, what: &Json, game: &Game) {
        for (id, _) in what.get("npcFormID").npcs(game) {
            self.ids.remove(&id);
        }
        for (id, _) in what.get("blacklistedNpcsFormID").npcs(game) {
            self.without_ids.remove(&id);
        }
        let gone = |key: &str| what.get(key).texts();
        for name in gone("npc") {
            self.names.remove(&name);
        }
        for name in gone("blacklistedNpcs") {
            self.without_names.remove(&name);
        }
        let presets = gone("blacklistedPresetsFromRandomDistribution");
        self.not_by_chance.retain(|name| !presets.contains(name));
        for (sex, end) in ENDS {
            for (all, (_, key)) in self.left_out[sex as usize].iter_mut().zip(LEFT_OUT) {
                let names = gone(&format!("{key}{end}"));
                all.retain(|name| !names.contains(name));
            }
            for (all, (_, key)) in self.groups[sex as usize].iter_mut().zip(GROUPS) {
                let names = gone(&format!("{key}{end}"));
                all.retain(|(name, _)| !names.contains(name));
            }
        }
    }

    /// The presets for this NPC alone, none if it is left out. This comes before any rule.
    pub fn single(&self, game: &Game, npc: &Npc, sex: Sex) -> Option<&[String]> {
        if self.without_ids.contains(&npc.id) || self.without_names.contains(&npc.name) {
            return Some(&[]);
        }
        let named = || self.names.get(&npc.name);
        let presets = self.ids.get(&npc.id).or_else(named);
        // Without those that nobody ever gets it can say nothing.
        if let Some(presets) = presets.filter(|presets| !presets.is_empty()) {
            return Some(presets);
        }
        let left_out = self.left_out[sex as usize].iter().zip(LEFT_OUT);
        let mut left_out = left_out.filter(|(names, _)| !names.is_empty());
        let is_left_out = left_out
            .any(|(names, (by, _))| known(game, npc, by).iter().any(|name| lists(names, name)));
        is_left_out.then_some(&[])
    }

    /// The presets for a group that this NPC belongs to.
    pub fn group(&self, game: &Game, npc: &Npc, sex: Sex) -> Option<&[String]> {
        let groups = self.groups[sex as usize].iter().zip(GROUPS);
        let mut groups = groups.filter(|(all, _)| !all.is_empty());
        groups.find_map(|(all, (by, _))| {
            let known = known(game, npc, by);
            let presets = all.iter().find(|(name, _)| lists(&known, name));
            presets.map(|(_, presets)| presets.as_slice())
        })
    }

    /// Whether somebody can get this preset without being named.
    pub fn by_chance(&self, preset: &str) -> bool {
        !self.not_by_chance.iter().any(|name| name == preset)
    }

    /// The user wants no shapes by chance for them.
    pub fn is_off(&self, sex: Sex) -> bool {
        self.off[sex as usize]
    }

    /// Whether any of these files names the preset.
    pub fn uses(&self, preset: &str) -> bool {
        let groups = self.groups.iter().flatten().flatten();
        let groups = groups.map(|(_, presets)| presets);
        let single = self.names.values().chain(self.ids.values());
        let mut all = groups.chain(single).flatten();
        all.any(|name| name == preset)
    }

    /// Names that none of these NPCs has. Most plugins of the game keep the names elsewhere.
    pub fn not_found(&self, npcs: &[&Npc]) -> Vec<String> {
        let known: HashSet<_> = npcs.iter().map(|npc| &npc.name).collect();
        let names = self.names.keys().chain(&self.without_names);
        let mut names: Vec<_> = names.filter(|name| !known.contains(name)).collect();
        names.sort();
        names.into_iter().cloned().collect()
    }
}

/// Without those that nobody ever gets.
fn looks(names: &Json) -> Vec<String> {
    let mut names = names.texts();
    names.retain(|name| is_fine(name));
    names
}

/// For women and men.
fn off(value: &Json) -> [bool; 2] {
    let Json::Text(value) = value else {
        return [false; 2];
    };
    ["female", "male"].map(|sex| value == sex || value == "all")
}

/// A rule of a file for OSkin NG.
pub struct SkinRule {
    pub who: Who,
    /// Without a list of them it is for all who fit.
    ids: Option<HashSet<Id>>,
    /// Also those that only change the NPC.
    plugins: Vec<String>,
    pub skins: Vec<String>,
    /// They get no skin.
    pub keeps: bool,
    /// These not, if it is for all skins.
    except: Vec<String>,
    /// If it is only for vampires or only for others, and who is one.
    vampires: Option<(bool, [Who; 2])>,
}

/// Some vampires have only the faction.
fn vampires() -> [Who; 2] {
    let keyword = Who {
        keywords: vec!["Vampire".into()],
        ..Who::default()
    };
    let faction = Who {
        factions: vec!["DLC1VampireFaction".into()],
        ..Who::default()
    };
    [keyword, faction]
}

impl SkinRule {
    /// If this one wants no skin, only a rule that names it counts.
    pub fn fits(&self, game: &Game, npc: &Npc, wants_none: bool) -> bool {
        let named = self.ids.as_ref().map(|ids| ids.contains(&npc.id));
        let mut plugins = game.plugins_of(npc.id);
        let has_plugin = self.plugins.is_empty() || plugins.any(|p| lists(&self.plugins, &p.name));
        let is_vampire = |who: &[Who; 2]| any(who.iter().map(|who| who.may_fit(game, npc)));
        let vampires = self.vampires.as_ref();
        named.unwrap_or(!wants_none)
            && has_plugin
            && self.who.fits(game, npc)
            && vampires.is_none_or(|(wanted, who)| is_vampire(who) == Some(*wanted))
    }

    /// Puts the names in if it is for all.
    pub fn fill_in(&mut self, known: &[&Item]) {
        if self.skins.iter().any(|name| name == "*") {
            let names = known.iter().map(|item| &item.name);
            let left = names.filter(|name| !lists(&self.except, name));
            self.skins = left.cloned().collect();
        }
    }
}

/// The rules for OSkin NG, from the first that counts to the last.
#[derive(Default)]
pub struct SkinRules {
    /// From files that count before ours, and from the others.
    pub before: Vec<SkinRule>,
    pub after: Vec<SkinRule>,
    /// Those of the settings of the user.
    pub of_user: Vec<String>,
    /// These ask for something that we do not know, and do not count.
    pub open: Vec<String>,
    pub not_by_chance: Vec<String>,
    pub off: [bool; 2],
    /// Mods ask for this with a keyword.
    pub wants_none: Option<Who>,
}

impl SkinRules {
    /// Whom all of this is about.
    pub fn who(&mut self) -> impl Iterator<Item = &mut Who> {
        let rules = self.before.iter_mut().chain(&mut self.after);
        let who = rules.flat_map(|rule| {
            let vampires = rule.vampires.iter_mut().flat_map(|(_, who)| who);
            vampires.chain([&mut rule.who])
        });
        who.chain(&mut self.wants_none)
    }

    pub fn is_empty(&self) -> bool {
        self.before.is_empty() && self.after.is_empty() && self.open.is_empty()
    }

    fn read(data: &Data, game: &Game) -> io::Result<Self> {
        let wants_none = Who {
            keywords: vec!["RSVignore".into()],
            ..Who::default()
        };
        let mut all = Self {
            wants_none: Some(wants_none),
            ..Self::default()
        };
        let mut rules: Vec<(bool, String, Json)> = Vec::new();
        for (file, about) in all_settings::<Json>(data, OSKIN_MAIN, OSKIN)? {
            let gone = about.get("remove").get("skinRules").texts();
            rules.retain(|(_, name, _)| !gone.contains(name));
            let chance = "blacklistedSkinsFromRandomDistribution";
            all.not_by_chance.extend(about.get(chance).texts());
            if file.is_empty() {
                all.off = off(about.get("disableSkinDistribution"));
                all.of_user = about.get("skinRules").texts();
                if matches!(about.get("excludedNpcsGetSkins"), Json::Flag(true)) {
                    all.wants_none = None;
                }
            }
            // Those of a later file come first, and one with a known name takes its place.
            let mut new = Vec::new();
            for (name, rule) in about.get("skinRules").entries() {
                match rules.iter_mut().find(|(_, known, _)| known == name) {
                    Some((_, _, known)) => *known = rule.clone(),
                    None => new.push((file > OWN.to_lowercase(), name.clone(), rule.clone())),
                }
            }
            rules.splice(0..0, new);
        }
        for (before, name, rule) in rules {
            if matches!(rule.get("off"), Json::Flag(true)) {
                continue;
            }
            let unknown = ["parts", "weight", "chance", "obodyPreset", "baseSkin"];
            if unknown.iter().any(|key| rule.is_there(key)) {
                all.open.push(name);
                continue;
            }
            let ids = || {
                rule.get("npcFormID")
                    .npcs(game)
                    .into_iter()
                    .map(|(id, _)| id)
            };
            let sex = match rule.get("sex") {
                Json::Text(sex) if sex == "female" => Some(Sex::Female),
                Json::Text(_) => Some(Sex::Male),
                _ => None,
            };
            let keeps = matches!(rule.get("gameSkin"), Json::Flag(true));
            let skins = looks(rule.get("skins"));
            let rule = SkinRule {
                who: Who {
                    sex,
                    races: rule.get("race").texts(),
                    classes: rule.get("class").texts(),
                    factions: rule.get("faction").texts(),
                    keywords: rule.get("keyword").texts(),
                    voices: rule.get("voiceType").texts(),
                    ..Who::default()
                },
                plugins: rule.get("plugin").texts(),
                ids: rule.is_there("npcFormID").then(|| ids().collect()),
                skins: if keeps { Vec::new() } else { skins },
                keeps,
                except: rule.get("exceptSkins").texts(),
                vampires: match rule.get("vampire") {
                    Json::Flag(wanted) => Some((*wanted, vampires())),
                    _ => None,
                },
            };
            if before {
                all.before.push(rule);
            } else {
                all.after.push(rule);
            }
        }
        Ok(all)
    }
}

/// The entries of a list, or the names in an object.
pub fn texts(value: &Value) -> Vec<String> {
    match value {
        Value::Array(all) => {
            let texts = all.iter().filter_map(Value::as_str);
            texts.map(str::to_owned).collect()
        }
        Value::Object(all) => all.keys().cloned().collect(),
        _ => Vec::new(),
    }
}
