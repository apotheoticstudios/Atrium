//! For whom a mod made a shape, a skin or a tattoo, if it is not for everyone. They get it by themselves,
//! and nobody else does by chance. Only names say it, so what is not surely for somebody is for all.
use crate::kinds::Said;
use crate::rules::{Who, is_person};
use atrium_plugins::Game;
use shared::person::several_records;
use std::collections::BTreeMap;

#[derive(Clone)]
pub struct MadeFor {
    /// As a page calls them: "Orcs", "Thalmor", or the name of one person.
    pub name: String,
    pub who: Who,
}

/// A name for a page, the words that mean them, and what the game calls them, with a comma between.
type Group = (&'static str, &'static str, &'static str);

const FACTIONS: [Group; 13] = [
    ("Thalmor", "thalmor", "ThalmorFaction"),
    (
        "Dark Brotherhood",
        "dark brotherhood, darkbrotherhood, db hand, dbhand, sithis",
        "DarkBrotherhoodFaction",
    ),
    (
        "Thieves Guild",
        "thieves guild, thievesguild, nightingale",
        "ThievesGuildFaction",
    ),
    ("Companions", "companions, jorrvaskr", "CompanionsFaction"),
    (
        "Forsworn",
        "forsworn, reachmen, reachman",
        "ForswornFaction",
    ),
    ("Dawnguard", "dawnguard", "DLC1DawnguardFaction"),
    (
        "Vigil of Stendarr",
        "stendarr, vigilant",
        "VigilantOfStendarrFaction",
    ),
    ("Stormcloaks", "stormcloak", "CWSonsFaction"),
    (
        "Imperial Legion",
        "imperial legion, legionnaire, legionary",
        "CWImperialFaction",
    ),
    (
        "Warlocks and necromancers",
        "warlock, necromancer",
        "WarlockFaction, NecromancerFaction",
    ),
    ("Bandits", "bandit, marauder", "BanditFaction"),
    ("Beggars", "beggar", "FavorJobsBeggarsFaction"),
    (
        "Guards",
        "guard",
        "GuardDialogueFaction, JobGuardCaptainFaction, DLC2RavenRockGuardFaction",
    ),
];

const VAMPIRES: Group = ("Vampires", "vampire, volkihar", "Vampire");
const ELVES: Group = (
    "Elves",
    "elf, elves, elven",
    "HighElfRace, WoodElfRace, DarkElfRace",
);
/// Each also has a race for its vampires.
const RACES: [Group; 10] = [
    ("High Elves", "high elf, highelf, altmer", "HighElfRace"),
    ("Wood Elves", "wood elf, woodelf, bosmer", "WoodElfRace"),
    ("Dark Elves", "dark elf, darkelf, dunmer", "DarkElfRace"),
    ("Orcs", "orc, orcish, orsimer", "OrcRace"),
    ("Khajiit", "khajiit", "KhajiitRace"),
    ("Argonians", "argonian", "ArgonianRace"),
    ("Redguards", "redguard", "RedguardRace"),
    ("Bretons", "breton", "BretonRace"),
    ("Nords", "nord", "NordRace"),
    ("Imperials", "imperial", "ImperialRace"),
];

/// They have a race of their own, and so are in none of the others.
const OLD: Group = ("Old people", "", "ElderRace");
/// People by their race, for rules of the user. By itself nothing goes by race.
pub fn race_groups() -> impl Iterator<Item = &'static str> {
    RACES.iter().chain([&OLD]).map(|(name, ..)| *name)
}
/// The races of such a group, by their EditorIDs. `None` if there is none with this name.
pub fn races_of(group: &str) -> Option<Vec<String>> {
    let same = |(name, ..): &&Group| name.eq_ignore_ascii_case(group);
    let (_, _, races) = RACES.iter().chain([&OLD]).find(same)?;
    Some(with_vampires(races))
}

/// Words that say nothing about a person: bodies, versions, and what it is.
const PLAIN: &str = "a, ae, and, ba, bhunp, bodies, body, bodyslide, by, cbbe, cleavage, clothed, clvg, \
    custom, edition, face, female, final, follower, for, hdt, himbo, in, k, le, male, my, naked, new, \
    nude, of, outfit, overlay, overlays, physics, preset, presets, racemenu, replacer, sam, se, shape, \
    skin, skins, smp, sos, sse, standalone, style, tattoo, tattoos, texture, textures, the, tng, ube, \
    unp, uunp, v, version";

/// Somebody with only a title is not known by it.
const TITLES: &str = "captain, commander, elder, general, jarl, king, lady, legate, lord, master, \
    mother, priest, priestess, queen, sister, brother, father";

fn lists(list: &str, name: &str) -> bool {
    list.split(", ").any(|one| one == name)
}

/// Who is in this game. Children are not, since it only goes by adults.
#[derive(Default)]
pub struct Special {
    /// By the words of their name in lower case: the name that the game shows, and all records.
    people: BTreeMap<String, (String, Vec<String>)>,
    /// The races of mods, by their name in lower case.
    races: BTreeMap<String, (String, Vec<String>)>,
}

impl Special {
    pub fn read(game: &Game) -> Self {
        let mut all = Self::default();
        let adults = || game.adults().filter(|npc| is_person(game, npc));
        let records = several_records(game, adults());
        for npc in adults() {
            if let Some(race) = npc.race.and_then(|id| game.race(id)) {
                all.add_race(&race.name, &race.editor_id);
            }
            // Without a word in their name, all that has none would be made for them.
            let words = words(&npc.name).join(" ");
            if npc.unique && !words.is_empty() {
                let ids = records.get(&npc.id).cloned();
                let ids = ids.unwrap_or_else(|| vec![npc.id]).into_iter();
                let new = || (npc.name.clone(), Vec::new());
                let (_, known) = all.people.entry(words).or_insert_with(new);
                for id in ids.map(|id| game.text_id(id)) {
                    if !known.contains(&id) {
                        known.push(id);
                    }
                }
            }
        }
        // Mods mostly say only the first name. If two people have it, nobody knows whom it is about.
        let mut firsts: BTreeMap<String, Vec<&(String, Vec<String>)>> = BTreeMap::new();
        for (words, person) in &all.people {
            if let Some((first, _)) = words.split_once(' ') {
                firsts.entry(first.into()).or_default().push(person);
            }
        }
        let is_name = |first: &str| first.len() > 3 && !lists(TITLES, first);
        let known = firsts.into_iter().filter(|(first, same)| {
            same.len() == 1 && is_name(first) && !all.people.contains_key(first)
        });
        let known: Vec<_> = known
            .map(|(first, same)| (first, same[0].clone()))
            .collect();
        all.people.extend(known);
        all
    }

    fn add_race(&mut self, name: &str, editor_id: &str) {
        let key = name.trim().to_lowercase();
        let is_of_game = |(_, words, id): &Group| lists(words, &key) || editor_id.starts_with(id);
        if key.len() < 4 || key == "elder" || RACES.iter().any(is_of_game) {
            return;
        }
        let new = || (name.to_owned(), Vec::new());
        let (_, ids) = self.races.entry(key).or_insert_with(new);
        if !ids.iter().any(|id| id == editor_id) {
            ids.push(editor_id.into());
        }
    }

    /// `names` are the name itself and that of its file. `is_paint` is for tattoos: there the name of a race
    /// from a mod says what they show, like a succubus.
    pub fn made_for(&self, names: &[&str], is_paint: bool) -> Option<MadeFor> {
        let person = names.iter().find_map(|name| {
            let mut words = words(name);
            words.retain(|word| !lists(PLAIN, word) && !word.contains("oppai"));
            self.people.get(&words.join(" "))
        });
        if let Some(person) = person {
            return Some(of_person(person));
        }
        let said: Vec<_> = names.iter().map(|name| Said::by(name)).collect();
        let is = |(_, words, _): &&Group| said.iter().any(|said| said.any(words));
        if let Some(faction) = FACTIONS.iter().find(is) {
            return Some(of_faction(faction));
        }
        if is(&&VAMPIRES) {
            return Some(of_vampires());
        }
        let mut of_mods = self.races.iter().filter(|_| !is_paint);
        let of_mod = of_mods.find(|(name, _)| said.iter().any(|said| said.has(name)));
        if let Some((_, (name, races))) = of_mod {
            return Some(of_races(name, races.clone()));
        }
        // The Empire is on many tattoos.
        let mut races = RACES.iter().chain([&ELVES]);
        let race = races.find(|race| (!is_paint || race.0 != "Imperials") && is(race));
        race.map(of_race)
    }

    /// All groups that a look can be made for.
    pub fn groups(&self) -> impl Iterator<Item = MadeFor> {
        let of_mods = self.races.values();
        let of_mods = of_mods.map(|(name, races)| of_races(name, races.clone()));
        let races = RACES.iter().chain([&ELVES]).map(of_race).chain(of_mods);
        races
            .chain([of_vampires()])
            .chain(FACTIONS.iter().map(of_faction))
    }

    /// Those with this name on a page.
    pub fn called(&self, name: &str) -> Option<MadeFor> {
        let person = self.people.values().find(|(known, _)| known == name);
        let person = person.map(of_person);
        person.or_else(|| self.groups().find(|group| group.name == name))
    }
}

fn split(ids: &str) -> impl Iterator<Item = String> {
    ids.split(", ").map(String::from)
}

fn of_person((name, npcs): &(String, Vec<String>)) -> MadeFor {
    let npcs = npcs.clone();
    MadeFor {
        name: name.clone(),
        who: Who {
            npcs,
            ..Who::default()
        },
    }
}

fn of_faction((name, _, factions): &Group) -> MadeFor {
    let factions = split(factions).collect();
    MadeFor {
        name: (*name).into(),
        who: Who {
            factions,
            ..Who::default()
        },
    }
}

fn of_vampires() -> MadeFor {
    let (name, _, keywords) = VAMPIRES;
    let keywords = split(keywords).collect();
    MadeFor {
        name: name.into(),
        who: Who {
            keywords,
            ..Who::default()
        },
    }
}

fn of_race((name, _, races): &Group) -> MadeFor {
    of_races(name, with_vampires(races))
}

fn with_vampires(races: &str) -> Vec<String> {
    let races = split(races).flat_map(|race| [format!("{race}Vampire"), race]);
    races.collect()
}

fn of_races(name: &str, races: Vec<String>) -> MadeFor {
    MadeFor {
        name: name.into(),
        who: Who {
            races,
            ..Who::default()
        },
    }
}

/// In their order, without numbers.
fn words(text: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut before = ' ';
    for c in text.chars() {
        // "DiamondB" are two words, and "OWBody" is one: nobody looks for a part of it.
        let is_part = c.is_alphabetic() || c == '\'';
        if !is_part || c.is_uppercase() && before.is_lowercase() {
            all.push(String::new());
        }
        if is_part {
            let last = all.last_mut().expect("there is one");
            last.extend(c.to_lowercase());
        }
        before = c;
    }
    all.retain(|word| !word.is_empty());
    all
}
