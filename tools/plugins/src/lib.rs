//! Reads the active plugins of Skyrim SE, and what the last of them says about each record.
//!
//! ```no_run
//! # use {atrium_plugins::Data, std::path::Path};
//! let game = atrium_plugins::Game::read(&Data::new("Data"), Path::new("plugins.txt"))?;
//! for npc in game.adults() {
//!     println!("{} {}", game.text_id(npc.id), npc.editor_id);
//! }
//! # std::io::Result::Ok(())
//! ```
//!
//! **There is no way to get an NPC other than `adults`.** Children, and all NPCs that may be
//! children, are only in `left_out`, with their ID and the reason. There is no setting for this.
pub mod archive;
mod children;
mod data;
pub mod file;
mod made;
mod meshes;
mod order;
mod record;
mod shops;
mod strings;

pub use children::{LeftOut, Users, Why, childish, words};
pub use data::Data;
pub use made::ROOM;
pub use meshes::below_meshes;
pub use record::{Armor, Npc, Other, Outfit, Place, Race};
pub use shops::Shop;

pub use file::Kind;
use record::{Addon, Record, Relation};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io;
use std::path::Path;
use std::sync::OnceLock;
use strings::Strings;

/// The ID that a record has in the game with this load order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub u32);

/// The groups with the most in them.
const LARGE: [[u8; 4]; 3] = [*b"CELL", *b"WRLD", *b"DIAL"];
/// Belongs to a plugin that is not there. The game has no records with this number.
const NOWHERE: Id = Id(u32::MAX);
/// The player is an NPC too, but not one for rules.
const PLAYER: Id = Id(7);

#[derive(Clone, Debug, Default)]
pub struct Plugin {
    pub name: String,
    pub light: bool,
    pub masters: Vec<String>,
    /// Masters that are not active. The game will not start like this.
    pub missing: Vec<String>,
    /// Records that were not read, because they are damaged.
    pub damaged: usize,
    /// The file itself is damaged, and nobody knows which records are in it. So nothing of it
    /// and of its masters is given out.
    pub broken: bool,
    /// What the IDs of its own records start with.
    start: u32,
}

impl Plugin {
    fn mask(&self) -> u32 {
        if self.light { 0xFFF } else { 0xFF_FFFF }
    }

    fn owns(&self, id: Id) -> bool {
        id.0 & !self.mask() == self.start
    }
}

/// A part of an NPC that it can take from its template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Race, sex, height, weight, voice and skin.
    Traits = 0x1,
    /// The class.
    Stats = 0x2,
    Factions = 0x4,
    /// The name, and whether it is unique.
    Base = 0x80,
    /// The outfit and other things.
    Inventory = 0x100,
    Keywords = 0x1000,
}

#[derive(Debug, Default)]
pub struct Game {
    /// In load order.
    pub plugins: Vec<Plugin>,
    /// What the last plugin says. `None` if that could not be read.
    records: HashMap<Id, Option<Record>>,
    /// All NPCs, also those that could not be read.
    npcs: Vec<Id>,
    /// Those of them who are surely adults, after the first question. Nothing changes an NPC after `load`.
    adults: OnceLock<Vec<Id>>,
    /// The places in the list of all plugins that have a record of an NPC.
    changed: HashMap<Id, Vec<usize>>,
    /// The place of each NPC that stands somewhere at the start of the game.
    homes_of: HashMap<Id, Id>,
    /// For each NPC the others that it has to do with, and what they are to each other.
    relations: HashMap<Id, Vec<(Id, Id)>>,
    /// Armour and weapons that nobody can have.
    hidden: HashSet<Id>,
    /// Meshes that plugins name and that are not there, after `look_for_meshes`.
    lost: HashSet<String>,
    /// Of all records, after `read_everything`.
    kinds: HashMap<Id, Kind>,
    /// EditorIDs in lower case.
    names: HashMap<String, Id>,
    /// The place of a plugin in the list, by what its IDs start with.
    homes: HashMap<u32, usize>,
}

impl Game {
    /// `plugins_txt` is the file with the active plugins.
    pub fn read(data: &Data, plugins_txt: &Path) -> io::Result<Self> {
        Self::load(data, plugins_txt, false)
    }

    /// Also knows which other records there are, for `find` and `kind`. This takes longer.
    /// Cells, worlds and what people say are still left out.
    pub fn read_everything(data: &Data, plugins_txt: &Path) -> io::Result<Self> {
        Self::load(data, plugins_txt, true)
    }

    fn load(data: &Data, plugins_txt: &Path, everything: bool) -> io::Result<Self> {
        let active = order::active(data, plugins_txt)?;
        let mut game = Self::default();
        let mut of_game = HashSet::new();
        let (mut full, mut light) = (0, 0);
        for plugin in &active {
            let is_light = plugin.header.as_ref().is_some_and(|h| h.light);
            let (start, number) = if is_light {
                (0xFE00_0000 | light << 12, &mut light)
            } else {
                (full << 24, &mut full)
            };
            *number += 1;
            if full > 0xFE || light > 0x1000 {
                return Err(io::Error::other(
                    "There are more plugins than the game can load.",
                ));
            }
            game.plugins.push(Plugin {
                name: plugin.name.clone(),
                light: is_light,
                broken: plugin.header.is_none(),
                start,
                ..Plugin::default()
            });
        }
        let starts = game.plugins.iter().map(|plugin| plugin.start);
        game.homes = starts.zip(0..).collect();
        for (index, plugin) in active.into_iter().enumerate() {
            let Some(header) = plugin.header else {
                continue;
            };
            let masters = header.masters.iter();
            let missing = masters.filter(|name| game.plugin(name).is_none());
            let missing = missing.cloned().collect();
            let own = &mut game.plugins[index];
            own.missing = missing;
            own.masters = header.masters;
            let resolve = game.resolve(index);
            let is_of_game = game.is_of_game(index);
            let mut damaged = 0;
            let strings = header.localized.then(|| Strings::read(&plugin.name, data));
            let mut file = File::open(&plugin.path)?;
            file::header(&mut file)?;
            let (groups, whole) = file::groups(&mut file, |kind| match everything {
                true => !LARGE.contains(&kind),
                false => record::KINDS.contains(&kind),
            })?;
            let mut broken = !whole;
            for group in &groups {
                let Some(records) = file::records(group) else {
                    broken = true;
                    continue;
                };
                for raw in records {
                    let id = resolve(raw.id);
                    if id == NOWHERE {
                        continue;
                    }
                    if everything {
                        game.kinds.insert(id, raw.kind);
                    }
                    let is_known = record::KINDS.contains(&raw.kind);
                    // A set of textures has no name of its own in `Record`.
                    if !is_known || everything && &raw.kind == b"TXST" {
                        game.name(&file::editor_id(&raw), id);
                    }
                    if !is_known {
                        continue;
                    }
                    let mut read = None;
                    if !raw.deleted {
                        let data = if raw.compressed {
                            file::unpack(raw.data).map(Cow::Owned)
                        } else {
                            Some(Cow::Borrowed(raw.data))
                        };
                        read = data.and_then(|data| {
                            record::record(raw.kind, id, &data, strings.as_ref(), &resolve)
                        });
                        damaged += usize::from(read.is_none());
                    }
                    if &raw.kind == b"NPC_" {
                        let plugins = game.changed.entry(id).or_default();
                        if plugins.last() != Some(&index) {
                            plugins.push(index);
                        }
                    }
                    if let Some(Record::Place(place)) = &read {
                        game.homes_of.extend(place.people.iter().copied());
                    }
                    if let Some(Record::Addon(addon)) = read.as_ref().filter(|_| is_of_game) {
                        of_game.extend(addon.meshes.iter().map(|mesh| below_meshes(mesh)));
                    }
                    if raw.hidden {
                        game.hidden.insert(id);
                    } else {
                        game.hidden.remove(&id);
                    }
                    game.records.insert(id, read);
                }
            }
            game.plugins[index].broken |= broken;
            game.plugins[index].damaged = damaged;
        }
        game.forget_doubtful();
        game.look_who_borrows(&of_game);
        let npcs = game.changed.keys().copied();
        game.npcs = npcs.filter(|id| *id != PLAYER).collect();
        game.npcs.sort();
        for record in game.records.values() {
            if let Some(Record::Relation(Relation {
                both: [one, other],
                kind: Some(kind),
            })) = record
            {
                for (one, other) in [(one, other), (other, one)] {
                    let all = game.relations.entry(*one).or_default();
                    all.push((*other, *kind));
                }
            }
        }
        // The order in a map is another one each time.
        for all in game.relations.values_mut() {
            all.sort();
        }
        let name = |(id, record): (&Id, &Option<Record>)| match record {
            Some(Record::Npc(npc)) => Some((*id, npc.editor_id.clone())),
            Some(Record::Race(race)) => Some((*id, race.editor_id.clone())),
            Some(Record::Outfit(outfit)) => Some((*id, outfit.editor_id.clone())),
            Some(Record::Armor(armor)) => Some((*id, armor.editor_id.clone())),
            Some(Record::Other(other)) => Some((*id, other.editor_id.clone())),
            Some(Record::Place(place)) => Some((*id, place.editor_id.clone())),
            Some(Record::NpcList(list) | Record::ItemList(list)) => {
                Some((*id, list.editor_id.clone()))
            }
            _ => None,
        };
        for (id, name) in game.records.iter().filter_map(name).collect::<Vec<_>>() {
            game.name(&name, id);
        }
        Ok(game)
    }

    /// If this is one of the files of the game itself.
    fn is_of_game(&self, index: usize) -> bool {
        let name = &self.plugins[index].name;
        order::OFFICIAL
            .iter()
            .any(|one| one.eq_ignore_ascii_case(name))
    }

    /// Whoever changes something of the game itself, such as a mod with a better look for it,
    /// borrows nothing. `of_game` has all meshes that the files of the game name.
    fn look_who_borrows(&mut self, of_game: &HashSet<String>) {
        let is_known = |mesh: &str| of_game.contains(&below_meshes(mesh));
        let borrows = |(id, record): (&Id, &Option<Record>)| match record {
            Some(Record::Addon(Addon { meshes, .. })) => {
                let [men, women] = meshes;
                let all = [men, women].iter().all(|mesh| !mesh.is_empty());
                (all && is_known(men) && !is_known(women)).then_some(*id)
            }
            _ => None,
        };
        let those: Vec<_> = self.records.iter().filter_map(borrows).collect();
        for id in those {
            let home = self.home(id).map(|home| home.start);
            let home = self.plugins.iter().position(|one| Some(one.start) == home);
            if home.is_some_and(|index| !self.is_of_game(index))
                && let Some(Some(Record::Addon(addon))) = self.records.get_mut(&id)
            {
                addon.borrows = true;
            }
        }
    }

    /// Makes the ID of the game from that in the file of this plugin.
    fn resolve(&self, index: usize) -> impl Fn(u32) -> Id + use<> {
        let own = &self.plugins[index];
        let masters = own.masters.iter().map(|name| self.plugin(name));
        let homes = masters.chain([Some(own)]);
        let homes: Vec<_> = homes.map(|p| p.map(|p| (p.start, p.mask()))).collect();
        // Higher numbers than there are masters mean the plugin itself.
        move |raw| {
            let home = homes[(raw as usize >> 24).min(homes.len() - 1)];
            home.map_or(NOWHERE, |(start, mask)| Id(start | raw & mask))
        }
    }

    /// If two have the same name, the later plugin counts.
    fn name(&mut self, name: &str, id: Id) {
        if !name.is_empty() {
            let known = self.names.entry(name.to_lowercase()).or_insert(id);
            *known = (*known).max(id);
        }
    }

    /// What kind of record this is, such as `SPEL`, if it is there. Only after `read_everything`.
    pub fn kind(&self, id: Id) -> Option<Kind> {
        self.kinds.get(&id).copied()
    }

    /// A broken plugin may have changed any record of its own and of its masters.
    fn forget_doubtful(&mut self) {
        for broken in self.plugins.iter().filter(|p| p.broken) {
            let touched = |id: &Id| {
                let home = self.home(*id).map(|p| p.name.to_lowercase());
                let mut masters = broken.masters.iter().map(|name| name.to_lowercase());
                // Without a master it is one of the game, or not even its header could be read.
                broken.masters.is_empty()
                    || broken.owns(*id)
                    || masters.any(|name| home.as_ref() == Some(&name))
            };
            let touched: Vec<_> = self.records.keys().copied().filter(touched).collect();
            for id in touched {
                self.records.insert(id, None);
            }
        }
    }

    pub fn plugin(&self, name: &str) -> Option<&Plugin> {
        let same = |p: &&Plugin| p.name.eq_ignore_ascii_case(name);
        self.plugins.iter().find(same)
    }

    /// The plugin that made a record. Others may have changed it.
    pub fn home(&self, id: Id) -> Option<&Plugin> {
        let start = [id.0 & 0xFF00_0000, id.0 & 0xFFFF_F000];
        let index = self.homes.get(&start[usize::from(id.0 >> 24 == 0xFE)])?;
        self.plugins.get(*index)
    }

    /// All plugins with a record of this NPC, in load order. Nothing for other kinds of records.
    pub fn plugins_of(&self, npc: Id) -> impl Iterator<Item = &Plugin> {
        let places = self.changed.get(&npc).into_iter().flatten();
        places.map(|index| &self.plugins[*index])
    }

    /// The way other mods and SPID name a record: `0x12345~Mod.esp`.
    pub fn text_id(&self, id: Id) -> String {
        match self.home(id) {
            Some(home) => format!("0x{:X}~{}", id.0 & home.mask(), home.name),
            None => format!("0x{:X}", id.0),
        }
    }

    fn record(&self, id: Id) -> Option<&Record> {
        self.records.get(&id)?.as_ref()
    }

    pub fn race(&self, id: Id) -> Option<&Race> {
        match self.record(id)? {
            Record::Race(race) => Some(race),
            _ => None,
        }
    }

    pub fn outfit(&self, id: Id) -> Option<&Outfit> {
        match self.record(id)? {
            Record::Outfit(outfit) => Some(outfit),
            _ => None,
        }
    }

    pub fn armor(&self, id: Id) -> Option<&Armor> {
        match self.record(id)? {
            Record::Armor(armor) => Some(armor),
            _ => None,
        }
    }

    pub fn other(&self, id: Id) -> Option<&Other> {
        match self.record(id)? {
            Record::Other(other) => Some(other),
            _ => None,
        }
    }

    /// Where this NPC is at the start of the game, from the smallest place to the largest. Nothing
    /// for most who are not unique.
    pub fn places(&self, npc: Id) -> Vec<&Place> {
        let (mut found, mut next) = (Vec::<&Place>::new(), self.homes_of.get(&npc));
        while let Some(Record::Place(place)) = next.and_then(|id| self.record(*id)) {
            if found.iter().any(|known| known.id == place.id) {
                break;
            }
            found.push(place);
            next = place.parent.as_ref();
        }
        found
    }

    /// The adults that this NPC has to do with, and what they are to each other, such as `Spouse` or
    /// `JarlHousecarl`. It does not say which of both is the jarl.
    pub fn relations(&self, npc: Id) -> impl Iterator<Item = (&Npc, &str)> {
        let all = self.relations.get(&npc).into_iter().flatten();
        all.filter_map(|(other, kind)| {
            let other = self.adult(*other)?;
            Some((other, &*self.other(*kind)?.editor_id))
        })
    }

    pub fn outfits(&self) -> impl Iterator<Item = &Outfit> {
        self.records.values().filter_map(|record| match record {
            Some(Record::Outfit(outfit)) => Some(outfit),
            _ => None,
        })
    }

    /// Armour, clothes and jewellery.
    pub fn armors(&self) -> impl Iterator<Item = &Armor> {
        self.records.values().filter_map(|record| match record {
            Some(Record::Armor(armor)) => Some(armor),
            _ => None,
        })
    }

    pub fn factions(&self) -> impl Iterator<Item = &Other> {
        self.others(*b"FACT")
    }

    pub fn keywords(&self) -> impl Iterator<Item = &Other> {
        self.others(*b"KYWD")
    }

    fn others(&self, kind: Kind) -> impl Iterator<Item = &Other> {
        let all = self.records.keys().filter_map(|id| self.other(*id));
        all.filter(move |other| other.kind == kind)
    }

    pub fn weapon(&self, id: Id) -> Option<&Other> {
        self.other(id).filter(|other| &other.kind == b"WEAP")
    }

    pub fn weapons(&self) -> impl Iterator<Item = &Other> {
        self.records.keys().filter_map(|id| self.weapon(*id))
    }

    /// If somebody can have this armour or weapon. Not a skin, or what else only the game uses.
    pub fn can_have(&self, id: Id) -> bool {
        !self.hidden.contains(&id)
    }

    /// The things that the game picks from, if this is a list of items. Else only itself.
    pub fn things(&self, id: Id) -> Vec<Id> {
        let (mut found, mut seen, mut open) = (Vec::new(), HashSet::new(), vec![id]);
        while let Some(id) = open.pop() {
            match self.record(id) {
                _ if !seen.insert(id) => (),
                // From the last to the first, so that they come out in the order of the list.
                Some(Record::ItemList(list)) => open.extend(list.entries.iter().rev()),
                _ => found.push(id),
            }
        }
        found
    }

    /// What somebody surely has who has this: all of a list that gives all, or a list that the game
    /// picks from, or only the thing itself.
    pub fn parts(&self, id: Id) -> Vec<Id> {
        let (mut found, mut seen, mut open) = (Vec::new(), HashSet::new(), vec![id]);
        while let Some(id) = open.pop() {
            match self.record(id) {
                _ if !seen.insert(id) => (),
                Some(Record::ItemList(list)) if list.gives_all => {
                    open.extend(list.entries.iter().rev());
                }
                _ => found.push(id),
            }
        }
        found
    }

    /// Finds `0x12345~Mod.esp`, `0x12345` or an EditorID. By its number also what was not read.
    pub fn find(&self, text: &str) -> Option<Id> {
        let number = |text: &str| {
            let digits = text.strip_prefix("0x").or(text.strip_prefix("0X"))?;
            u32::from_str_radix(digits, 16).ok()
        };
        if let Some((id, plugin)) = text.split_once('~') {
            let plugin = self.plugin(plugin.trim())?;
            return Some(Id(plugin.start | number(id.trim())? & plugin.mask()));
        }
        let name = || self.names.get(&text.to_lowercase()).copied();
        number(text).map(Id).or_else(name)
    }

    /// If the game has a mesh of this piece for the race. SPID refuses an outfit without it.
    pub fn can_wear(&self, race: &Race, armor: &Armor) -> bool {
        self.addons(race, armor).next().is_some()
    }

    fn addons(&self, race: &Race, armor: &Armor) -> impl Iterator<Item = &Addon> {
        let addons = armor.addons.iter();
        let addons = addons.filter_map(|addon| match self.record(*addon) {
            Some(Record::Addon(addon)) => Some(addon),
            _ => None,
        });
        addons.filter(|Addon { races, .. }| {
            races.contains(&race.id) || race.armor_race.is_some_and(|id| races.contains(&id))
        })
    }

    /// The paths of the meshes that somebody of this race wears, as they are written in the
    /// plugin. For women the one for men, if there is no other. Nothing for a child race.
    pub fn meshes(&self, race: &Race, armor: &Armor, female: bool) -> Vec<&str> {
        if self.is_child_race(race) {
            return Vec::new();
        }
        let meshes = self.addons(race, armor).map(|addon| addon.of(female).0);
        meshes.filter(|mesh| !mesh.is_empty()).collect()
    }

    /// The paths of all meshes of a piece, whoever they are for. None that only child races have.
    pub fn all_meshes(&self, armor: &Armor) -> Vec<&str> {
        let addons = armor
            .addons
            .iter()
            .filter_map(|addon| match self.record(*addon) {
                Some(Record::Addon(addon)) => Some(addon),
                _ => None,
            });
        let is_child = |id: &Id| self.race(*id).is_some_and(|race| self.is_child_race(race));
        let addons = addons.filter(|a| a.races.is_empty() || !a.races.iter().all(is_child));
        let meshes = addons.flat_map(|addon| [addon.of(false).0, addon.of(true).0]);
        meshes.filter(|mesh| !mesh.is_empty()).collect()
    }

    /// For each of `meshes`, the parts that the plugin gives other colours, by name in lower case,
    /// and the texture with them.
    pub fn recoloured(
        &self,
        race: &Race,
        armor: &Armor,
        female: bool,
    ) -> Vec<Vec<(String, String)>> {
        if self.is_child_race(race) {
            return Vec::new();
        }
        let addons = self.addons(race, armor).map(|addon| addon.of(female));
        let addons = addons.filter(|(mesh, _)| !mesh.is_empty());
        let texture = |(part, set): &(String, Id)| match self.record(*set)? {
            Record::Texture(file) if !file.is_empty() => Some((part.clone(), file.clone())),
            _ => None,
        };
        addons
            .map(|(_, parts)| parts.iter().filter_map(texture).collect())
            .collect()
    }

    /// If men would have a hole there, because only women have a mesh of this piece. The other way
    /// round the game takes the one for men.
    pub fn leaves_a_hole(&self, race: &Race, armor: &Armor) -> bool {
        self.meshes(race, armor, false).is_empty() && !self.meshes(race, armor, true).is_empty()
    }

    /// The same, or men would only see something of the game itself there, and nothing of the mod
    /// that this piece is from.
    pub fn only_for_women(&self, race: &Race, armor: &Armor) -> bool {
        let mut men = self
            .addons(race, armor)
            .filter(|one| !one.meshes[0].is_empty());
        men.all(|addon| addon.borrows) && !self.meshes(race, armor, true).is_empty()
    }

    /// The NPCs that a part of an adult really comes from. Several if the game picks one of a
    /// list, and only itself if it has no template for this part. All of them are adults.
    pub fn sources<'a>(&'a self, npc: &'a Npc, part: Part) -> Vec<&'a Npc> {
        self.sources_with(npc, part, None)
    }

    /// As `sources`, after the game has picked this NPC, one of `picks`.
    pub fn sources_with<'a>(
        &'a self,
        npc: &'a Npc,
        part: Part,
        mut pick: Option<&'a Npc>,
    ) -> Vec<&'a Npc> {
        let mut found = Vec::new();
        let mut seen = HashSet::from([npc.id]);
        let mut open = vec![npc];
        while let Some(npc) = open.pop() {
            let Some(template) = npc.template.filter(|_| npc.takes(part)) else {
                found.push(npc);
                continue;
            };
            let next = match self.record(template) {
                Some(Record::NpcList(_)) if pick.is_some() => pick.take().into_iter().collect(),
                _ => self.members(template),
            };
            open.extend(next.into_iter().filter(|npc| seen.insert(npc.id)));
        }
        found
    }

    /// The NPCs that the game picks one of, if there is a list behind the template of an adult.
    pub fn picks(&self, npc: &Npc) -> Vec<&Npc> {
        let mut seen = HashSet::new();
        let mut next = npc.template;
        while let Some(id) = next.filter(|id| seen.insert(*id)) {
            match self.record(id) {
                Some(Record::Npc(npc)) => next = npc.template,
                _ => return self.members(id),
            }
        }
        Vec::new()
    }

    /// The NPC with this ID, or all NPCs in the list with this ID and in its lists.
    fn members(&self, id: Id) -> Vec<&Npc> {
        let (mut found, mut seen, mut open) = (Vec::new(), HashSet::new(), vec![id]);
        while let Some(id) = open.pop() {
            match self.record(id) {
                _ if !seen.insert(id) => (),
                Some(Record::Npc(npc)) => found.push(npc),
                Some(Record::NpcList(list)) => open.extend(&list.entries),
                _ => (),
            }
        }
        found
    }
}
