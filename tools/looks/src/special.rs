//! For whom a mod made a shape, a skin or a tattoo, if it is not for everyone. They get it by themselves,
//! and nobody else does by chance. Only names say it, so what is not surely for somebody is for all.
use crate::kinds::Said;
use crate::rules::{Who, is_person};
use atrium_plugins::Game;
use shared::person::several_records;
use std::collections::BTreeMap;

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
        "IsGuardFaction, JobGuardCaptainFaction, DLC2RavenRockGuardFaction",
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
            if npc.unique && !npc.name.is_empty() {
                let ids = records.get(&npc.id).cloned();
                let ids = ids.unwrap_or_else(|| vec![npc.id]).into_iter();
                let new = || (npc.name.clone(), Vec::new());
                let words = words(&npc.name).join(" ");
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
        let key = name.to_lowercase();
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
        let made = |name: &str, who| {
            Some(MadeFor {
                name: name.into(),
                who,
            })
        };
        let person = names.iter().find_map(|name| {
            let mut words = words(name);
            words.retain(|word| !lists(PLAIN, word) && !word.contains("oppai"));
            self.people.get(&words.join(" "))
        });
        if let Some((name, npcs)) = person {
            let npcs = npcs.clone();
            #[rustfmt::skip]
            return made(name, Who { npcs, ..Who::default() });
        }
        let said: Vec<_> = names.iter().map(|name| Said::by(name)).collect();
        let is = |(_, words, _): &&Group| said.iter().any(|said| said.any(words));
        let ids = |ids: &str| ids.split(", ").map(String::from).collect::<Vec<_>>();
        if let Some((name, _, factions)) = FACTIONS.iter().find(is) {
            let factions = ids(factions);
            #[rustfmt::skip]
            return made(name, Who { factions, ..Who::default() });
        }
        if let Some((name, _, keyword)) = Some(&VAMPIRES).filter(is) {
            let keywords = ids(keyword);
            #[rustfmt::skip]
            return made(name, Who { keywords, ..Who::default() });
        }
        let mut of_mods = self.races.iter().filter(|_| !is_paint);
        let of_mod = of_mods.find(|(name, _)| said.iter().any(|said| said.has(name)));
        if let Some((_, (name, races))) = of_mod {
            let races = races.clone();
            #[rustfmt::skip]
            return made(name, Who { races, ..Who::default() });
        }
        // The Empire is on many tattoos.
        let races = RACES.iter().chain([&ELVES]);
        let mut races = races.filter(|(name, ..)| !is_paint || *name != "Imperials");
        let (name, _, races) = races.find(is)?;
        let races = ids(races).into_iter();
        let races = races
            .flat_map(|race| [format!("{race}Vampire"), race])
            .collect();
        #[rustfmt::skip]
        return made(name, Who { races, ..Who::default() });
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
