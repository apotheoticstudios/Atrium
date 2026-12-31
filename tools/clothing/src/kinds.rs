//! What kind of clothes something is: armour by its record, and all else by its keywords, its name
//! and its price. Where the lines are is taken from the clothes of the game itself.
use crate::combine::{BODY, HANDS_AND_FEET, JEWELLERY, ORDINARY, is_ours, to_combine};
use crate::covers::Covering;
use crate::fit::Meshes;
use crate::person::{Person, same};
use crate::rules::{armors, can_give};
use atrium_plugins::{Armor, Game, Id, Outfit};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Armour as good as glass or ebony, which makes a fight harder.
    Strong,
    Heavy,
    Light,
    Robes,
    Fine,
    Simple,
}

impl Kind {
    pub fn text(self) -> &'static str {
        match self {
            Self::Strong => "strong armour",
            Self::Heavy => "heavy armour",
            Self::Light => "light armour",
            Self::Robes => "robes",
            Self::Fine => "fine clothes",
            Self::Simple => "simple clothes",
        }
    }
}

pub const ALL: [Kind; 6] = [
    Kind::Strong,
    Kind::Heavy,
    Kind::Light,
    Kind::Robes,
    Kind::Fine,
    Kind::Simple,
];
/// What people can wear from the game. Strong armour counts as heavy or light there.
pub const WORN: [Kind; 5] = [
    Kind::Heavy,
    Kind::Light,
    Kind::Robes,
    Kind::Fine,
    Kind::Simple,
];

/// What the user says about a mod or a thing. `None` is for nobody.
pub type Decided = BTreeMap<String, Option<Kind>>;

/// Everybody wears their things already.
pub const OF_THE_GAME: [&str; 5] = [
    "Skyrim.esm",
    "Update.esm",
    "Dawnguard.esm",
    "HearthFires.esm",
    "Dragonborn.esm",
];

const STRONG: [&str; 6] = [
    "daedric",
    "dragonplate",
    "dragonscale",
    "ebony",
    "glass",
    "stalhrim",
];
/// Nobody wears these in the street. Also as a part of a word, as in `SilkBikinitop`.
const PRIVATE: [&str; 33] = [
    "underwear",
    "underpants",
    "undies",
    "lingerie",
    "bikini",
    "monokini",
    "microkini",
    "swim",
    "bathingsuit",
    "panty",
    "panties",
    "thong",
    "gstring",
    "negligee",
    "babydoll",
    "stripper",
    "nude",
    "naked",
    "topless",
    "nipple",
    "sexy",
    "slut",
    "skimpy",
    "erotic",
    "fetish",
    "bondage",
    "chastity",
    "towel",
    "nightgown",
    "nightie",
    "pajama",
    "pyjama",
    "sleepwear",
];
/// These are in other words too, such as `bracers`.
const PRIVATE_WORDS: [&str; 2] = ["bra", "bras"];
/// No clothes, although mods bring them as such.
const EXTRAS: [&str; 10] = [
    "wig",
    "wigs",
    "hair",
    "hairdo",
    "hairstyle",
    "wings",
    "tail",
    "horns",
    "eyes",
    "blindfold",
];
/// What goes over other clothes.
const CLOAKS: [&str; 10] = [
    "cape", "capes", "cloak", "cloaks", "mantle", "poncho", "scarf", "scarves", "shawl", "wrap",
];
const ROBES: [&str; 14] = [
    "robe",
    "robes",
    "mage",
    "monk",
    "priest",
    "priestess",
    "wizard",
    "warlock",
    "necromancer",
    "sorcerer",
    "sorceress",
    "witch",
    "acolyte",
    "cultist",
];
const FINE: [&str; 21] = [
    "fine",
    "noble",
    "nobleman",
    "noblewoman",
    "jarl",
    "king",
    "queen",
    "prince",
    "princess",
    "royal",
    "regal",
    "lord",
    "lady",
    "elegant",
    "luxury",
    "luxurious",
    "gown",
    "embroidered",
    "embellished",
    "wedding",
    "rich",
];
const SIMPLE: [&str; 25] = [
    "farm",
    "farmer",
    "peasant",
    "poor",
    "worker",
    "miner",
    "merchant",
    "commoner",
    "common",
    "barkeep",
    "barkeeper",
    "tavern",
    "blacksmith",
    "beggar",
    "ragged",
    "rags",
    "servant",
    "maid",
    "sailor",
    "fisherman",
    "cook",
    "chef",
    "villager",
    "simple",
    "roughspun",
];

const UNSURE: &str = "nothing says if it is fine or simple";
const BOTH: &str = "its name says fine and simple";
const NOT_OUTSIDE: &str = "it looks like something for the night, for swimming or below clothes";
const EXTRA: &str = "it is an extra, such as a hat, hair, a bag or wings";
const TREASURE: &str = "it is one of a kind, such as an artifact or something for a quest";
const MIXED: &str = "it has pieces of several kinds";
const NOBODY: &str = "you said that it is for nobody";

/// What a keyword says.
#[derive(Clone, Copy, PartialEq)]
enum Label {
    Cloth,
    Rich,
    Poor,
    Strong,
    Treasure,
}

/// By plugins and by reasons.
type Unsure = HashMap<String, BTreeMap<&'static str, Vec<Id>>>;

/// What a mod has of one kind.
#[derive(Clone, Debug, Default)]
pub struct Stock {
    pub outfits: Vec<Id>,
    pub pieces: Vec<Id>,
    /// Outfits, and pieces for the body.
    pub clothes: usize,
}

pub struct Kinds {
    labels: HashMap<Id, Label>,
    /// The price of fine clothes.
    fine: u32,
    /// How good strong light and heavy armour is.
    strong: [u32; 2],
    /// By mods in lower case, and things.
    mods: HashMap<String, Option<Kind>>,
    things: HashMap<Id, Option<Kind>>,
    stock: HashMap<(String, Kind), Stock>,
    /// The clothes of a mod that have no kind, and why.
    pub unsure: Unsure,
    /// Of outfits.
    worn: HashMap<Id, Kind>,
    /// Pieces for the body that several people have, by their names.
    shared: HashSet<Id>,
    pub meshes: Meshes,
    /// Only if the user wants no others.
    pub covering: Option<Covering>,
}

impl Kinds {
    /// If a rule may choose this for somebody by itself. Of an outfit that we made, each piece counts.
    pub fn covers(&self, game: &Game, thing: Id, female: bool) -> bool {
        self.covering.as_ref().is_none_or(|covering| {
            let ours = game.outfit(thing).filter(|_| is_ours(game, thing));
            let mut all = ours
                .map_or(&[][..], |ours| &ours.items)
                .iter()
                .chain([&thing]);
            !all.any(|id| covering.too_little.contains(&(*id, female)))
        })
    }

    pub fn read(game: &Game, decided: &Decided) -> Self {
        let mut kinds = Self {
            labels: labels(game),
            fine: u32::MAX,
            strong: [u32::MAX; 2],
            mods: HashMap::new(),
            things: HashMap::new(),
            stock: HashMap::new(),
            unsure: HashMap::new(),
            worn: HashMap::new(),
            shared: shared(game),
            meshes: Meshes::default(),
            covering: None,
        };
        for (name, kind) in decided {
            // One of a mod that is gone does not matter.
            match game.find(name) {
                Some(id) => drop(kinds.things.insert(id, *kind)),
                None => drop(kinds.mods.insert(name.to_lowercase(), *kind)),
            }
        }
        let of_game = |armor: &&Armor| {
            let home = game.home(armor.id);
            armor.slots & BODY != 0
                && home.is_some_and(|home| OF_THE_GAME.iter().any(|name| same(name, &home.name)))
        };
        let of_game: Vec<_> = game.armors().filter(of_game).collect();
        let rich = of_game.iter().filter(|a| kinds.says(a, Label::Rich));
        let fine = low(rich.map(|armor| armor.price).collect());
        let strong = [0, 1].map(|weight| {
            let own = of_game.iter().filter(|armor| armor.weight == weight);
            let own = own.filter(|armor| kinds.says(armor, Label::Strong));
            low(own.map(|armor| armor.rating).collect())
        });
        (kinds.fine, kinds.strong) = (fine, strong);
        for outfit in game.outfits() {
            if let Some(kind) = kinds.worn_as(game, outfit) {
                kinds.worn.insert(outfit.id, kind);
            }
        }
        kinds.fill(game);
        kinds
    }

    /// Sorts what the mods bring.
    fn fill(&mut self, game: &Game) {
        let mut armors: BTreeMap<&str, Vec<&Armor>> = BTreeMap::new();
        for armor in game.armors() {
            if let Some(home) = game.home(armor.id) {
                armors.entry(&home.name).or_default().push(armor);
            }
        }
        let mut stock: HashMap<_, Stock> = HashMap::new();
        let mut unsure = Unsure::new();
        for (home, armors) in armors {
            let armors = to_combine(game, armors);
            // What goes with the clothes for the body has no name for itself.
            let mut bodies = [const { BTreeSet::new() }; 3];
            let mut has_body = [false; 3];
            for armor in armors.iter().filter(|armor| armor.slots & BODY != 0) {
                has_body[self.class(armor)] = true;
                match self.to_give(game, armor) {
                    Ok(kind) => drop(bodies[self.class(armor)].insert(kind)),
                    Err(why) => add(&mut unsure, home, why, armor.id),
                }
            }
            for armor in armors {
                let is_body = armor.slots & BODY != 0;
                let class = self.class(armor);
                let kinds = match self.to_give(game, armor) {
                    Err(_) if is_body => Vec::new(),
                    Err(why) if why != UNSURE => {
                        add(&mut unsure, home, why, armor.id);
                        Vec::new()
                    }
                    Ok(kind) if is_body || class == 2 || self.is_chosen(game, armor.id) => {
                        vec![kind]
                    }
                    _ if has_body[class] => bodies[class].iter().copied().collect(),
                    Ok(kind) if armor.slots & !ORDINARY == 0 => vec![kind],
                    Err(_) if armor.slots & !JEWELLERY == 0 => vec![Kind::Fine],
                    Err(_) if armor.slots & !HANDS_AND_FEET == 0 => {
                        vec![Kind::Robes, Kind::Fine, Kind::Simple]
                    }
                    _ => {
                        add(&mut unsure, home, EXTRA, armor.id);
                        Vec::new()
                    }
                };
                for kind in kinds {
                    let stock = stock.entry((home.to_lowercase(), kind)).or_default();
                    stock.pieces.push(armor.id);
                    stock.clothes += usize::from(is_body);
                }
            }
        }
        let mut outfits: Vec<_> = game.outfits().filter(|o| !is_ours(game, o.id)).collect();
        outfits.sort_by_key(|outfit| outfit.id);
        for outfit in outfits.into_iter().filter(|outfit| can_give(game, outfit)) {
            let Some(home) = game.home(outfit.id) else {
                continue;
            };
            match self.of_outfit(game, outfit) {
                Ok(kind) => {
                    let stock = stock.entry((home.name.to_lowercase(), kind)).or_default();
                    stock.outfits.push(outfit.id);
                    stock.clothes += 1;
                }
                Err(why) => add(&mut unsure, &home.name, why, outfit.id),
            }
        }
        (self.stock, self.unsure) = (stock, unsure);
    }

    /// What a mod has of this kind.
    pub fn stock(&self, plugin: &str, kind: Kind) -> Option<&Stock> {
        self.stock.get(&(plugin.to_lowercase(), kind))
    }

    /// What people wear who have this outfit from the game or a mod. There is always an answer if
    /// there is something for the body: what is neither fine nor a robe is simple.
    pub fn worn(&self, outfit: Id) -> Option<Kind> {
        self.worn.get(&outfit).copied()
    }

    /// Somebody with a name whose clothes nobody else has, such as a general or a jester, or who
    /// has none that this can see.
    pub fn has_own_look(&self, game: &Game, person: &Person) -> bool {
        let outfit = person.outfit().and_then(|id| game.outfit(id));
        let bodies = outfit.map_or(Vec::new(), |outfit| bodies(game, outfit));
        person.is_unique() == Some(true)
            && bodies.iter().all(|armor| !self.shared.contains(&armor.id))
    }

    fn says(&self, armor: &Armor, label: Label) -> bool {
        let labels = armor.keywords.iter().filter_map(|id| self.labels.get(id));
        labels.into_iter().any(|one| *one == label)
    }

    /// 0 is light armour, 1 heavy, and 2 cloth. Many clothes of mods are light armour that does not
    /// protect, because nobody changed that.
    fn class(&self, armor: &Armor) -> usize {
        match armor.weight {
            0 | 1 if armor.rating > 0 && !self.says(armor, Label::Cloth) => armor.weight as usize,
            _ => 2,
        }
    }

    /// What the user says about the mod of this thing.
    fn of_mod(&self, game: &Game, id: Id) -> Option<Option<Kind>> {
        let home = game.home(id)?;
        self.mods.get(&home.name.to_lowercase()).copied()
    }

    /// What the user says about this thing alone. A mod for nobody has nothing for anybody.
    fn of_thing(&self, game: &Game, id: Id) -> Option<Result<Kind, &'static str>> {
        if self.of_mod(game, id) == Some(None) {
            return Some(Err(NOBODY));
        }
        self.things.get(&id).map(|kind| kind.ok_or(NOBODY))
    }

    pub fn is_for_nobody(&self, game: &Game, id: Id) -> bool {
        self.of_thing(game, id) == Some(Err(NOBODY))
    }

    /// If the user said of this one thing what it is.
    pub fn is_picked(&self, id: Id) -> bool {
        self.things.contains_key(&id)
    }

    fn is_chosen(&self, game: &Game, id: Id) -> bool {
        self.is_picked(id) || self.of_mod(game, id).is_some()
    }

    /// The kind under which people can get it. What they wear already may be one of a kind.
    fn to_give(&self, game: &Game, armor: &Armor) -> Result<Kind, &'static str> {
        match self.says(armor, Label::Treasure) && !self.is_chosen(game, armor.id) {
            true => Err(TREASURE),
            false => self.of_body(game, armor),
        }
    }

    /// Somebody can pick it to go over other clothes.
    pub fn is_cloak(&self, game: &Game, armor: &Armor) -> bool {
        let words = words(&format!("{} {}", armor.editor_id, armor.name));
        let is_one = words.iter().any(|word| CLOAKS.contains(&&**word));
        let kind = self.to_give(game, armor);
        is_one && armor.slots & BODY == 0 && kind.map_or_else(|why| why == UNSURE, |_| true)
    }

    fn of_body(&self, game: &Game, armor: &Armor) -> Result<Kind, &'static str> {
        if let Some(chosen) = self.of_thing(game, armor.id) {
            return chosen;
        }
        let words = words(&format!("{} {}", armor.editor_id, armor.name));
        let has = |list: &[&str]| words.iter().any(|word| list.contains(&&**word));
        if is_private(&armor.editor_id) || is_private(&armor.name) {
            return Err(NOT_OUTSIDE);
        }
        if has(&EXTRAS) {
            return Err(EXTRA);
        }
        // Whoever calls a whole mod fine does not mean its underwear.
        if let Some(Some(kind)) = self.of_mod(game, armor.id) {
            return Ok(kind);
        }
        let class = self.class(armor);
        if class < 2 {
            let good = armor.slots & BODY != 0 && armor.rating >= self.strong[class];
            return Ok(match class {
                _ if good || self.says(armor, Label::Strong) => Kind::Strong,
                0 => Kind::Light,
                _ => Kind::Heavy,
            });
        }
        let fine = has(&FINE) || self.says(armor, Label::Rich);
        let simple = has(&SIMPLE) || self.says(armor, Label::Poor);
        match (has(&ROBES), fine, simple) {
            (true, ..) => Ok(Kind::Robes),
            (_, true, true) => Err(BOTH),
            (_, true, _) => Ok(Kind::Fine),
            (_, _, true) => Ok(Kind::Simple),
            _ if armor.slots & BODY != 0 && armor.price >= self.fine => Ok(Kind::Fine),
            _ => Err(UNSURE),
        }
    }

    /// Of all that is for the body in it.
    fn of_outfit(&self, game: &Game, outfit: &Outfit) -> Result<Kind, &'static str> {
        if let Some(chosen) = self.of_thing(game, outfit.id) {
            return chosen;
        }
        let kinds = bodies(game, outfit);
        let kinds = kinds.iter().map(|armor| self.to_give(game, armor));
        if let Some(Some(kind)) = self.of_mod(game, outfit.id) {
            let never = [NOBODY, NOT_OUTSIDE, EXTRA];
            let mut never = kinds
                .filter_map(Result::err)
                .filter(|why| never.contains(why));
            return never.next().map_or(Ok(kind), Err);
        }
        let kinds = kinds.collect::<Result<BTreeSet<_>, _>>()?;
        let mut kinds = kinds.into_iter();
        match (kinds.next(), kinds.next()) {
            (Some(kind), None) => Ok(kind),
            _ => Err(MIXED),
        }
    }

    /// What most of the pieces are that the game may pick for the body.
    fn worn_as(&self, game: &Game, outfit: &Outfit) -> Option<Kind> {
        let mut counts: BTreeMap<Kind, usize> = BTreeMap::new();
        for armor in bodies(game, outfit) {
            let kind = match (self.class(armor), self.of_body(game, armor)) {
                (0, _) => Kind::Light,
                (1, _) => Kind::Heavy,
                (_, Ok(kind @ (Kind::Robes | Kind::Fine))) => kind,
                _ => Kind::Simple,
            };
            *counts.entry(kind).or_default() += 1;
        }
        let most = counts.into_iter().max_by_key(|(_, count)| *count);
        most.map(|(kind, _)| kind)
    }
}

/// All that the game may pick for the body in an outfit.
pub fn bodies<'a>(game: &'a Game, outfit: &Outfit) -> Vec<&'a Armor> {
    let armors = armors(game, outfit);
    armors.filter(|armor| armor.slots & BODY != 0).collect()
}

/// The price or the quality from which on most of these are, so that one odd record does not
/// matter. Nothing reaches it if there are none.
fn low(mut values: Vec<u32>) -> u32 {
    values.retain(|value| *value > 0);
    values.sort_unstable();
    values.get(values.len() / 4).copied().unwrap_or(u32::MAX)
}

fn labels(game: &Game) -> HashMap<Id, Label> {
    let label = |name: &str| match name {
        "clothingrich" => Some(Label::Rich),
        "clothingpoor" => Some(Label::Poor),
        "armorclothing" | "clothingbody" | "clothinghands" | "clothingfeet" | "clothinghead"
        | "vendoritemclothing" => Some(Label::Cloth),
        // Nobody can sell what is for a quest.
        "daedricartifact" | "vendornosale" => Some(Label::Treasure),
        _ if name.contains("material") && STRONG.iter().any(|one| name.contains(one)) => {
            Some(Label::Strong)
        }
        _ => None,
    };
    let keywords = game.keywords();
    let labels = keywords.map(|word| Some((word.id, label(&word.editor_id.to_lowercase())?)));
    labels.flatten().collect()
}

fn add(unsure: &mut Unsure, plugin: &str, why: &'static str, thing: Id) {
    let unsure = unsure.entry(plugin.to_string()).or_default();
    unsure.entry(why).or_default().push(thing);
}

/// If this is the name of something for the night, for swimming or below clothes.
pub fn is_private(name: &str) -> bool {
    let words = words(name);
    let is_word = words.iter().any(|word| PRIVATE_WORDS.contains(&&**word));
    let name: String = name
        .chars()
        .filter(|letter| letter.is_alphanumeric())
        .collect();
    let name = name.to_lowercase();
    is_word || PRIVATE.iter().any(|part| name.contains(part))
}

/// `ClothesFineDress01` is "clothes", "fine" and "dress". In lower case.
pub fn words(text: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut before = ' ';
    for letter in text.chars() {
        if !letter.is_alphabetic() || letter.is_uppercase() && before.is_lowercase() {
            words.push(String::new());
        }
        if let (true, Some(word)) = (letter.is_alphabetic(), words.last_mut()) {
            word.extend(letter.to_lowercase());
        }
        before = letter;
    }
    words.retain(|word| !word.is_empty());
    words
}

/// The pieces for the body that people with different names wear.
fn shared(game: &Game) -> HashSet<Id> {
    let mut names: HashMap<Id, &str> = HashMap::new();
    let mut shared = HashSet::new();
    for npc in game.adults() {
        let name = match npc.name.is_empty() {
            true => &*npc.editor_id,
            false => &*npc.name,
        };
        let outfit = npc.outfit.and_then(|id| game.outfit(id));
        for armor in outfit.iter().flat_map(|outfit| bodies(game, outfit)) {
            if *names.entry(armor.id).or_insert(name) != name {
                shared.insert(armor.id);
            }
        }
    }
    shared
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_words_of_a_name() {
        let all = words("ClothesFineDress01 King's Robe");
        assert_eq!(all, ["clothes", "fine", "dress", "king", "s", "robe"]);
        assert_eq!(words("VikingStockingsX2"), ["viking", "stockings", "x"]);
        assert!(words("").is_empty());
    }

    #[test]
    fn knows_what_is_private() {
        for name in [
            "SilkBikinitop",
            "Swimming Suit",
            "RedBra01",
            "G-String",
            "bathing suit",
        ] {
            assert!(is_private(name), "{name}");
        }
        for name in [
            "Studded Bracers",
            "Fine Dress",
            "Embroidered Shirt",
            "Umbral Robes",
            "",
        ] {
            assert!(!is_private(name), "{name}");
        }
    }

    #[test]
    fn one_odd_value_does_not_move_the_line() {
        assert_eq!(low(vec![100, 0, 1, 90, 80, 85, 95, 120]), 80);
        assert_eq!(low(vec![0]), u32::MAX);
    }
}
