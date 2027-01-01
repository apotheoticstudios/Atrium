//! The types of clothes: a category, if it is skimpy, and a style, such as `light/skimpy/elven`.
//! Which words of a name stand for which style. These are plain words, from no other list.
use crate::suits;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Main {
    /// Armor as good as glass or ebony, which makes a fight harder.
    Strong,
    Heavy,
    Light,
    Robes,
    Fine,
    Simple,
    Hats,
    Cloaks,
    Jewelry,
    Extras,
    /// Underwear and what is for the night. Nobody gets it by itself.
    Under,
}

/// With the name for the rules and the one for the user.
pub const MAINS: [(Main, &str, &str); 11] = [
    (Main::Heavy, "heavy", "Heavy armor"),
    (Main::Light, "light", "Light armor"),
    (Main::Strong, "strong", "Strong armor"),
    (Main::Robes, "robes", "Robes"),
    (Main::Fine, "fine", "Fine clothes"),
    (Main::Simple, "simple", "Simple clothes"),
    (Main::Hats, "hats", "Hats and hoods"),
    (Main::Cloaks, "cloaks", "Cloaks and scarves"),
    (Main::Jewelry, "jewelry", "Jewelry"),
    (Main::Extras, "extras", "Bags and accessories"),
    (Main::Under, "under", "Underwear and nightwear"),
];
/// What is for the body. All else goes with it.
pub const CLOTHES: [Main; 6] = [
    Main::Heavy,
    Main::Light,
    Main::Strong,
    Main::Robes,
    Main::Fine,
    Main::Simple,
];
/// What goes on top of the clothes, if its place is free.
pub const ON_TOP: [Main; 4] = [Main::Hats, Main::Cloaks, Main::Jewelry, Main::Extras];
const SKIMPY: &str = "skimpy";
/// What nobody in Skyrim would have.
pub const MODERN: &str = "modern";

/// A type, or many: without a style all plain ones of the category, and without a category all
/// that are skimpy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Kind {
    pub main: Option<Main>,
    pub skimpy: bool,
    pub style: Option<&'static str>,
}

impl Kind {
    pub const fn of(main: Main) -> Self {
        Self {
            main: Some(main),
            skimpy: false,
            style: None,
        }
    }

    /// If somebody who asks for this type gets the other one. Skimpy and modern clothes and masks
    /// have to be asked for.
    pub fn takes(self, one: Self) -> bool {
        let is_asked_for =
            ![Some("mask"), Some(MODERN)].contains(&one.style) || self.style.is_some();
        self.skimpy == one.skimpy
            && is_asked_for
            && (self.main.is_none() || self.main == one.main)
            && (self.style.is_none()
                || self.style == one.style
                || one.style.is_some_and(|own| part_of(own) == self.style))
    }

    pub fn is_for_body(self) -> bool {
        self.main.is_none_or(|main| CLOTHES.contains(&main))
    }

    /// Like `Light armor`, `Skimpy` and `Elven`, as a window shows them one after the other.
    pub fn names(self) -> Vec<&'static str> {
        let main = self.main.and_then(label).map(|(_, name)| name);
        let style = STYLES.iter().find(|style| Some(style.id) == self.style);
        let parts = [
            main,
            self.skimpy.then_some("Skimpy"),
            style.map(|style| style.name),
        ];
        parts.into_iter().flatten().collect()
    }

    /// "skimpy elven light armor"
    pub fn text(self) -> String {
        let main = self.main.and_then(|main| label(main).map(|(_, name)| name));
        let style = STYLES.iter().find(|style| Some(style.id) == self.style);
        let parts = [
            self.skimpy.then_some("Skimpy"),
            style.map(|style| style.name),
            Some(main.unwrap_or("Clothes")),
        ];
        let parts: Vec<_> = parts.into_iter().flatten().collect();
        parts.join(" ").to_lowercase()
    }
}

fn label(main: Main) -> Option<(&'static str, &'static str)> {
    let mut all = MAINS.iter();
    all.find(|(one, ..)| *one == main)
        .map(|(_, id, name)| (*id, *name))
}

impl fmt::Display for Kind {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        let main = self.main.and_then(|main| label(main).map(|(id, _)| id));
        let parts = [main, self.skimpy.then_some(SKIMPY), self.style];
        let parts: Vec<_> = parts.into_iter().flatten().collect();
        to.write_str(&parts.join("/"))
    }
}

impl std::str::FromStr for Kind {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let wrong = || format!("there is no type of clothes with the name {text}");
        let mut kind = Self::default();
        let mut parts = text.split('/').peekable();
        let first = parts.peek().copied().unwrap_or_default();
        if let Some((main, ..)) = MAINS.iter().find(|(_, id, _)| *id == first) {
            kind.main = Some(*main);
            parts.next();
        }
        kind.skimpy = parts.next_if_eq(&SKIMPY).is_some();
        if let Some(style) = parts.next() {
            let style = STYLES
                .iter()
                .find(|one| one.id == style)
                .ok_or_else(wrong)?;
            kind.style = Some(style.id);
        }
        let is_whole = kind.main.is_some() || kind.skimpy;
        (is_whole && parts.next().is_none())
            .then_some(kind)
            .ok_or_else(wrong)
    }
}

impl Serialize for Kind {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Kind {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

pub struct Style {
    pub id: &'static str,
    pub name: &'static str,
    /// Of which categories it can be.
    pub of: &'static [Main],
    /// One of these is enough. With a space, both words are needed.
    words: &'static [&'static str],
}

/// Styles that are also part of another one, so that whoever asks for that gets them too.
pub fn part_of(style: &str) -> Option<&'static str> {
    match style {
        "cook" => Some("tavern"),
        "miner" | "smith" => Some("worker"),
        "bard" | "jester" => Some("party"),
        "prisoner" => Some("beggar"),
        _ => None,
    }
}

const ARMOR: &[Main] = &[Main::Heavy, Main::Light, Main::Strong];
/// What the game mostly makes light. The first one counts for armor that its mod made cloth.
const LIGHT_ARMOR: &[Main] = &[Main::Light, Main::Heavy, Main::Strong];
const CLOTH: &[Main] = &[Main::Robes, Main::Fine, Main::Simple];

const fn style(
    id: &'static str,
    name: &'static str,
    of: &'static [Main],
    words: &'static [&'static str],
) -> Style {
    Style {
        id,
        name,
        of,
        words,
    }
}

/// The first one that fits counts, so who wears it stands before what it is made of.
pub const STYLES: &[Style] = &[
    style(
        MODERN,
        "Modern",
        &[Main::Simple, Main::Fine, Main::Light, Main::Heavy],
        &[
            "modern",
            "jeans",
            "denim",
            "tshirt",
            "t shirt",
            "tank top",
            "tanktop",
            "crop top",
            "croptop",
            "hoodie",
            "sweatshirt",
            "sweatpants",
            "tracksuit",
            "sport",
            "sports",
            "sportswear",
            "gym",
            "hotpants",
            "sneakers",
            "blazer",
            "tuxedo",
            "necktie",
            "business suit",
            "cargo pants",
            "yoga pants",
            "schoolgirl",
            "school uniform",
            "police",
            "cheerleader",
            "latex",
            "cyberpunk",
        ],
    ),
    // What makes armor strong.
    style(
        "daedric",
        "Daedric",
        &[Main::Strong],
        &["daedric", "dremora"],
    ),
    style(
        "dragon",
        "Dragon",
        &[Main::Strong],
        &["dragon", "dragonplate", "dragonscale", "dragonbone"],
    ),
    style("stalhrim", "Stalhrim", &[Main::Strong], &["stalhrim"]),
    style("ebony", "Ebony", &[Main::Strong], &["ebony"]),
    style("glass", "Glass", &[Main::Strong], &["glass", "malachite"]),
    style(
        "madness",
        "Amber, madness",
        &[Main::Strong],
        &["amber", "madness"],
    ),
    // Who wears it.
    style(
        "stormcloak",
        "Stormcloak",
        LIGHT_ARMOR,
        &["stormcloak", "stormcloaks"],
    ),
    style(
        "imperial",
        "Imperial",
        ARMOR,
        &[
            "imperial",
            "colovian",
            "nibenese",
            "legion",
            "legionnaire",
            "legionary",
            "centurion",
            "praetorian",
            "roman",
            "penitus",
            "oculatus",
        ],
    ),
    style(
        "dawnguard",
        "Dawnguard",
        ARMOR,
        &["dawnguard", "vampire hunter"],
    ),
    style(
        "blades",
        "Blades",
        ARMOR,
        &["blades", "akaviri", "samurai", "ronin"],
    ),
    style("wolf", "Wolf", ARMOR, &["wolf", "companions", "ysgramor"]),
    style(
        "falmer",
        "Falmer",
        ARMOR,
        &["falmer", "chaurus", "shellbug"],
    ),
    style("draugr", "Draugr", ARMOR, &["draugr"]),
    style(
        "vampire",
        "Vampire",
        &[Main::Heavy, Main::Light, Main::Robes, Main::Fine],
        &["vampire", "vampires", "vampiric", "volkihar", "dracula"],
    ),
    style(
        "assassin",
        "Assassin",
        LIGHT_ARMOR,
        &[
            "assassin",
            "assassins",
            "shrouded",
            "brotherhood",
            "morag",
            "ninja",
            "shinobi",
            "kunoichi",
            "shadow",
        ],
    ),
    style(
        "thief",
        "Thief",
        LIGHT_ARMOR,
        &[
            "thief",
            "thieves",
            "guild",
            "nightingale",
            "rogue",
            "outlaw",
            "smuggler",
            "corsair",
            "pirate",
        ],
    ),
    style(
        "forsworn",
        "Forsworn",
        LIGHT_ARMOR,
        &[
            "forsworn",
            "reachman",
            "briarheart",
            "tribal",
            "savage",
            "shaman",
            "barbarian",
            "amazon",
        ],
    ),
    style(
        "guard",
        "Guard",
        LIGHT_ARMOR,
        &[
            "guard",
            "watchman",
            "whiterun",
            "solitude",
            "windhelm",
            "markarth",
            "riften",
            "falkreath",
            "morthal",
            "hjaalmarch",
            "dawnstar",
            "winterhold",
        ],
    ),
    style(
        "knight",
        "Knight",
        ARMOR,
        &[
            "knight", "knights", "paladin", "crusader", "templar", "valkyrie", "royal", "queen",
            "king", "princess", "prince",
        ],
    ),
    style(
        "ranger",
        "Ranger",
        LIGHT_ARMOR,
        &[
            "ranger",
            "rangers",
            "hunter",
            "hunters",
            "huntress",
            "huntsman",
            "scout",
            "archer",
            "tracker",
            "trapper",
            "traveler",
            "traveller",
            "adventurer",
        ],
    ),
    style(
        "bandit",
        "Bandit",
        LIGHT_ARMOR,
        &[
            "bandit",
            "marauder",
            "raider",
            "mercenary",
            "sellsword",
            "gladiator",
            "arena",
            "reaver",
            "brigand",
        ],
    ),
    // What it is made of, or who made it.
    style(
        "dwarven",
        "Dwarven",
        ARMOR,
        &["dwarven", "dwemer", "dwarf", "aetherium", "aetherial"],
    ),
    style("orcish", "Orcish", ARMOR, &["orcish", "orc", "orsimer"]),
    style(
        "elven",
        "Elven",
        LIGHT_ARMOR,
        &[
            "elven", "elf", "elvish", "thalmor", "altmer", "aldmeri", "ayleid",
        ],
    ),
    style(
        "morrowind",
        "Morrowind",
        ARMOR,
        &[
            "ashlander",
            "chitin",
            "bonemold",
            "netch",
            "redoran",
            "indoril",
            "dunmer",
            "telvanni",
            "hlaalu",
        ],
    ),
    style(
        "nordic",
        "Nordic",
        ARMOR,
        &[
            "nordic", "nord", "carved", "viking", "norse", "skaal", "ulfsark",
        ],
    ),
    style(
        "scaled",
        "Scaled",
        LIGHT_ARMOR,
        &["scaled", "scale", "lamellar", "brigandine"],
    ),
    style(
        "chain",
        "Chainmail",
        ARMOR,
        &["chain", "chainmail", "mail", "ringmail", "hauberk"],
    ),
    style("iron", "Iron", ARMOR, &["iron", "banded"]),
    style(
        "leather",
        "Leather",
        LIGHT_ARMOR,
        &["leather", "hide", "rawhide", "studded"],
    ),
    style(
        "fur",
        "Fur",
        LIGHT_ARMOR,
        &[
            "fur", "furs", "pelt", "bear", "bearskin", "wolfskin", "saber",
        ],
    ),
    style("bone", "Bone", ARMOR, &["bone", "skull"]),
    style("steel", "Steel", ARMOR, &["steel", "silver", "plate"]),
    // Robes.
    style(
        "necromancer",
        "Necromancer",
        &[Main::Robes],
        &[
            "necromancer",
            "necromancers",
            "necromancy",
            "warlock",
            "cultist",
            "cult",
            "acolyte",
            "boneweaver",
            "witch",
            "hag",
        ],
    ),
    style(
        "priest",
        "Priest and monk",
        &[Main::Robes],
        &[
            "monk",
            "priest",
            "priestess",
            "nun",
            "temple",
            "vigilant",
            "vigil",
            "greybeard",
            "cleric",
            "clergy",
            "arkay",
            "mara",
            "dibella",
            "kynareth",
            "stendarr",
            "talos",
            "azura",
            "pilgrim",
            "divine",
        ],
    ),
    style(
        "thalmor",
        "Thalmor",
        &[Main::Robes],
        &["thalmor", "justiciar"],
    ),
    style(
        "royal",
        "Royal",
        &[Main::Fine, Main::Robes],
        &[
            "royal", "regal", "king", "queen", "prince", "princess", "jarl", "emperor", "empress",
            "crown",
        ],
    ),
    style(
        "mage",
        "Mage",
        &[Main::Robes],
        &[
            "mage",
            "mages",
            "wizard",
            "archmage",
            "college",
            "sorcerer",
            "sorceress",
            "enchanter",
            "enchantress",
            "psijic",
            "novice",
            "apprentice",
            "adept",
            "expert",
            "master",
            "alteration",
            "conjuration",
            "destruction",
            "illusion",
            "restoration",
            "arcane",
            "magic",
            "telvanni",
        ],
    ),
    // Fine clothes.
    style(
        "wedding",
        "Wedding",
        &[Main::Fine],
        &["wedding", "bride", "bridal", "groom"],
    ),
    style("jester", "Jester", &[Main::Fine], &["jester"]),
    style("bard", "Bard", &[Main::Fine], &["bard", "bards"]),
    style(
        "party",
        "Party and dance",
        &[Main::Fine],
        &["party", "dancer", "ball", "masquerade", "harem"],
    ),
    style(
        "noble",
        "Noble",
        &[Main::Fine],
        &[
            "noble",
            "nobles",
            "nobleman",
            "noblewoman",
            "lord",
            "lady",
            "steward",
            "thane",
        ],
    ),
    // Simple clothes.
    style("prisoner", "Prisoner", &[Main::Simple], &["prisoner"]),
    style(
        "cook",
        "Cook",
        &[Main::Simple],
        &["cook", "cooks", "chef", "chefs"],
    ),
    style("miner", "Miner", &[Main::Simple], &["miner", "miners"]),
    style(
        "smith",
        "Smith",
        &[Main::Simple],
        &["blacksmith", "blacksmiths", "smith", "apron"],
    ),
    style(
        "beggar",
        "Beggar",
        &[Main::Simple],
        &["beggar", "ragged", "rags", "torn", "tattered", "afflicted"],
    ),
    style(
        "farmer",
        "Farmer",
        &[Main::Simple],
        &[
            "farm",
            "farmer",
            "farmers",
            "peasant",
            "villager",
            "belted",
            "roughspun",
        ],
    ),
    style(
        "worker",
        "Worker",
        &[Main::Simple],
        &[
            "worker",
            "workers",
            "lumberjack",
            "woodcutter",
            "craftsman",
            "stable",
            "gardener",
        ],
    ),
    style(
        "tavern",
        "Tavern",
        &[Main::Simple],
        &[
            "barkeep",
            "barkeeper",
            "barmaid",
            "tavern",
            "innkeeper",
            "wench",
            "maid",
            "servant",
            "waitress",
        ],
    ),
    style(
        "merchant",
        "Merchant",
        &[Main::Simple, Main::Fine],
        &[
            "merchant",
            "merchants",
            "trader",
            "shopkeeper",
            "peddler",
            "tailor",
            "apothecary",
            "alchemist",
        ],
    ),
    style(
        "sailor",
        "Sailor",
        &[Main::Simple],
        &[
            "sailor",
            "fisherman",
            "fishing",
            "angler",
            "pirate",
            "corsair",
        ],
    ),
    style(
        "traveler",
        "Traveler",
        &[Main::Simple],
        &[
            "traveler",
            "traveller",
            "travelers",
            "wanderer",
            "wanderers",
            "nomad",
            "vagrant",
            "adventurer",
            "hunter",
            "redguard",
            "hammerfell",
            "alik",
            "gypsy",
            "ranger",
        ],
    ),
    style(
        "warm",
        "Warm",
        &[Main::Simple, Main::Fine],
        &[
            "fur", "furs", "winter", "wool", "woolen", "coat", "skaal", "parka", "padded",
        ],
    ),
    style(
        "dress",
        "Dress",
        &[Main::Fine, Main::Simple],
        &["dress", "gown", "skirt", "corset"],
    ),
    style(
        "dunmer",
        "Dunmer",
        CLOTH,
        &["dunmer", "dunmeri", "morrowind", "ashlander", "dark elf"],
    ),
    // Below clothes.
    style(
        "night",
        "For the night",
        &[Main::Under],
        &[
            "nightgown",
            "nightie",
            "negligee",
            "babydoll",
            "pajama",
            "pajamas",
            "pyjama",
            "sleepwear",
        ],
    ),
    style(
        "swim",
        "For swimming",
        &[Main::Under],
        &[
            "swimsuit",
            "swimwear",
            "swimming",
            "swim",
            "bikini",
            "monokini",
            "bathingsuit",
            "bathing",
        ],
    ),
    // What goes on top.
    style(
        "hood",
        "Hood",
        &[Main::Hats],
        &[
            "hood",
            "hoods",
            "hooded",
            "cowl",
            "headwrap",
            "headscarf",
            "kerchief",
        ],
    ),
    style(
        "mask",
        "Mask",
        &[Main::Hats],
        &[
            "mask",
            "veil",
            "facemask",
            "facewrap",
            "faceguard",
            "bandana",
            "eyepatch",
            "blindfold",
        ],
    ),
    style(
        "helmet",
        "Helmet",
        &[Main::Hats],
        &["helmet", "helm", "coif", "headgear", "head gear", "visor"],
    ),
    style(
        "hat",
        "Hat",
        &[Main::Hats],
        &[
            "hat",
            "cap",
            "beret",
            "bonnet",
            "turban",
            "beanie",
            "headband",
            "headdress",
        ],
    ),
    style(
        "scarf",
        "Scarf and shawl",
        &[Main::Cloaks],
        &["scarf", "scarves", "shawl", "wrap", "stole", "poncho"],
    ),
    style(
        "fur-cloak",
        "Fur cloak",
        &[Main::Cloaks],
        &["fur", "pelt", "bear", "wolf", "saber", "fox"],
    ),
    style(
        "cloak",
        "Cloak and cape",
        &[Main::Cloaks],
        &["cloak", "cloaks", "cape", "capes", "mantle"],
    ),
    style("ring", "Ring", &[Main::Jewelry], &["ring", "band"]),
    style(
        "circlet",
        "Circlet, crown",
        &[Main::Jewelry],
        &["circlet", "crown", "tiara", "diadem", "coronet", "laurel"],
    ),
    style(
        "earring",
        "Earrings",
        &[Main::Jewelry],
        &["earring", "earrings"],
    ),
    style(
        "bracelet",
        "Bracelet",
        &[Main::Jewelry],
        &[
            "bracelet",
            "bracelets",
            "armlet",
            "anklet",
            "bangle",
            "thighlet",
        ],
    ),
    style(
        "necklace",
        "Necklace",
        &[Main::Jewelry],
        &[
            "necklace",
            "necklaces",
            "amulet",
            "pendant",
            "choker",
            "collar",
            "locket",
            "torc",
        ],
    ),
    style(
        "bag",
        "Bag",
        &[Main::Extras],
        &[
            "bag", "bags", "backpack", "satchel", "pouch", "pouches", "pack", "knapsack", "basket",
        ],
    ),
    style(
        "belt",
        "Belt",
        &[Main::Extras],
        &[
            "belt",
            "belts",
            "sash",
            "girdle",
            "strap",
            "harness",
            "bandolier",
            "armbelt",
            "thighbelt",
        ],
    ),
    style(
        "glasses",
        "Glasses",
        &[Main::Extras],
        &["glasses", "spectacles", "goggles", "monocle"],
    ),
    style(
        "legs",
        "Stockings",
        &[Main::Extras],
        &["stocking", "stockings", "socks", "hosiery", "legwarmers"],
    ),
    style(
        "carried",
        "Lantern, quiver",
        &[Main::Extras],
        &[
            "lantern", "tome", "book", "scroll", "quiver", "torch", "flask", "potion",
        ],
    ),
];

impl Style {
    fn fits(&self, main: Main, words: &[String]) -> bool {
        self.of.contains(&main) && has(words, self.words)
    }
}

/// If a name has one of these. With a space, all words of it.
pub fn has(words: &[String], list: &[&str]) -> bool {
    let is_there = |word: &str| words.iter().any(|one| one == word);
    list.iter().any(|one| one.split(' ').all(is_there))
}

/// The style of something of this category, by the first of these names that says one: what the
/// player reads counts more than what only its maker sees.
pub fn style_of(main: Main, names: &[Vec<String>]) -> Option<&'static str> {
    let find = |words: &Vec<String>| STYLES.iter().find(|style| style.fits(main, words));
    names.iter().find_map(find).map(|style| style.id)
}

/// The same for something in a mod that has modern clothes for the most part.
pub fn style_in(main: Main, names: &[Vec<String>], is_modern: bool) -> Option<&'static str> {
    let modern = STYLES.iter().find(|style| style.id == MODERN);
    let modern = modern.filter(|style| is_modern && style.of.contains(&main));
    modern
        .map(|style| style.id)
        .or_else(|| style_of(main, names))
}

/// The work that a name is about, whatever category the thing is of: "Mage Boots" can be armor.
pub fn work_of(words: &[String]) -> Option<&'static str> {
    let mut all = STYLES.iter().filter(|style| suits::is_work(style.id));
    all.find(|style| has(words, style.words))
        .map(|style| style.id)
}

pub fn is_modern(words: &[String]) -> bool {
    style_of(Main::Simple, &[words.to_vec()]) == Some(MODERN)
}

const ROBES: &[&str] = &["robe", "robes", "habit", "vestment", "vestments", "cassock"];
const FINE: &[&str] = &[
    "fine",
    "elegant",
    "luxury",
    "luxurious",
    "gown",
    "embroidered",
    "embellished",
    "rich",
    "silk",
    "velvet",
    "ornate",
];
const SIMPLE: &[&str] = &["poor", "commoner", "common", "simple", "plain"];
/// Clothes without a word for how good they are.
const GARMENTS: &[&str] = &[
    "clothes",
    "clothing",
    "dress",
    "shirt",
    "blouse",
    "tunic",
    "vest",
    "jacket",
    "coat",
    "trousers",
    "pants",
    "skirt",
    "corset",
    "kimono",
    "overalls",
    "doublet",
    "jerkin",
    "tabard",
    "surcoat",
    "gambeson",
    "kaftan",
    "caftan",
    "toga",
    "bodice",
    "kilt",
    "breeches",
    "leggings",
    "frock",
    "shorts",
    "sweater",
    "pullover",
    "cardigan",
    "jumpsuit",
    "cheongsam",
    "qipao",
    "hanfu",
];
/// The same, but armor that its mod made cloth can have these too.
const OUTFITS: &[&str] = &["outfit", "garb", "attire", "suit"];

/// What the name of something says that is no armor.
pub fn cloth_of(words: &[String]) -> Option<Main> {
    // A "Fine Mage Robe" is a robe, and a "Merchant's Fine Coat" is fine.
    let lists = [
        (Main::Robes, ROBES),
        (Main::Fine, FINE),
        (Main::Simple, SIMPLE),
    ];
    let by_list = lists.iter().find(|(_, list)| has(words, list));
    let is_cloth = has(words, GARMENTS);
    let by_style = || {
        let mut all = STYLES.iter().filter(|style| CLOTHES.contains(&style.of[0]));
        let is_one = |style: &&Style| {
            // A warm dress can be anything, and the first of these is for armor too.
            let all = ["vampire", "warm", "dress", "dunmer", "morrowind"];
            // A shirt from Whiterun is no armor of its guards.
            let is_armor = is_cloth && ARMOR.contains(&style.of[0]);
            !all.contains(&style.id) && !is_armor && has(words, style.words)
        };
        all.find(is_one).map(|style| style.of[0])
    };
    by_list.map(|(main, _)| *main).or_else(by_style)
}

pub fn is_robe(words: &[String]) -> bool {
    has(words, ROBES)
}

/// If the name only says that it is something to wear.
pub fn is_garment(words: &[String]) -> bool {
    has(words, GARMENTS) || has(words, OUTFITS)
}

/// Clothes that leave much bare. Also as a part of a word, as in `SilkBikinitop`.
const REVEALING: [&str; 7] = [
    "bikini",
    "monokini",
    "skimpy",
    "sexy",
    "revealing",
    "harem",
    "hotpants",
];
/// The same, and hardly anything of them is there.
const HARDLY_THERE: [&str; 15] = [
    "microkini",
    "slut",
    "lewd",
    "naughty",
    "erotic",
    "stripper",
    "thong",
    "gstring",
    "cstring",
    "topless",
    "seductive",
    "transparent",
    "seethrough",
    "croptop",
    "pasties",
];
/// What nobody wears in the street, whatever else it is.
const BELOW: [&str; 24] = [
    "underwear",
    "underpants",
    "undies",
    "lingerie",
    "swim",
    "bathingsuit",
    "panty",
    "panties",
    "negligee",
    "babydoll",
    "nipple",
    "fetish",
    "bondage",
    "chastity",
    "towel",
    "nightgown",
    "nightie",
    "pajama",
    "pyjama",
    "sleepwear",
    "loincloth",
    "brassiere",
    "bodystocking",
    "garter",
];
/// These are in other words too, such as `bracers`.
const BELOW_WORDS: [&str; 4] = ["bra", "bras", "boxers", "briefs"];

/// If one of these is in a word, or is some whole words together, such as "G-String". A "Snake
/// Dress" is not naked.
fn has_part(name: &str, parts: &[&str]) -> bool {
    let words = words(name);
    let is_from = |at: usize, part: &str| {
        let mut rest = part;
        words[at..].iter().any(|word| {
            // There can be more than one.
            let is_end = rest == word || word.strip_suffix('s') == Some(rest);
            rest = rest.strip_prefix(&**word).unwrap_or("\0");
            is_end
        })
    };
    let is_there = |part: &&str| {
        let mut all = words.iter().zip(0..);
        all.any(|(word, at)| word.contains(part) || is_from(at, part))
    };
    parts.iter().any(is_there)
}

pub fn is_skimpy(name: &str) -> bool {
    has_part(name, &REVEALING) || is_hardly_there(name)
}

fn is_hardly_there(name: &str) -> bool {
    let bare = ["no top", "no bottom", "nude", "naked", "fishnet"];
    has_part(name, &HARDLY_THERE) || has(&words(name), &bare)
}

pub fn is_underwear(name: &str) -> bool {
    has(&words(name), &BELOW_WORDS) || has_part(name, &BELOW)
}

/// Toys and what is made for intimate parts is no clothing at all, and a body is none either.
const INTIMATE: [&str; 17] = [
    "nipple", "pasties", "piercing", "chastity", "bondage", "fetish", "dildo", "strapon",
    "vibrator", "buttplug", "penis", "schlong", "genital", "vagina", "pussy", "nude", "naked",
];
/// These are in other words too, such as `canal`.
const INTIMATE_WORDS: &[&str] = &["anus", "anal", "clit", "labia"];

/// If this never has a picture. All clothes have one, without anybody in them.
pub fn is_intimate(name: &str) -> bool {
    has_part(name, &INTIMATE) || has(&words(name), INTIMATE_WORDS)
}

/// If this does not count as something that covers the body: it is for the night, for swimming or
/// below clothes, or hardly there. See `is_for_swimming` for cloth.
pub fn is_private(name: &str) -> bool {
    is_underwear(name) || is_hardly_there(name) || has_part(name, &["nude", "naked"])
}

pub fn is_for_swimming(name: &str) -> bool {
    has_part(name, &["bikini", "monokini"])
}

/// Parts of a body. A helmet with horns and a dress with a tail are clothes all the same.
const OF_A_BODY: &[&str] = &[
    "hair",
    "hairs",
    "hairdo",
    "hairstyle",
    "eyes",
    "ears",
    "teeth",
    "fangs",
    "tail",
    "tails",
    "wings",
    "horn",
    "horns",
    "nails",
    "beard",
    "cyborg",
    "limbless",
];
const SURELY_WORN: &[&str] = &[
    "helmet",
    "helm",
    "hood",
    "hat",
    "cap",
    "crown",
    "circlet",
    "headband",
    "mask",
    "pauldron",
    "pauldrons",
    "cuirass",
    "breastplate",
    "gauntlet",
    "gauntlets",
    "gloves",
    "bracers",
    "boots",
    "shoes",
    "greaves",
    "dress",
    "robe",
    "robes",
    "cloak",
    "coat",
    "jacket",
];
/// Bodies and what other mods need for their work. They are armor in the game, but nobody would
/// call them clothes.
const NO_CLOTHES: &[&str] = &[
    "naked",
    "nude",
    "wig",
    "wigs",
    "tongue",
    "tongues",
    "pubes",
    "pubic",
    "penis",
    "schlong",
    "genital",
    "genitals",
    "vagina",
    "pussy",
    "urethra",
    "anus",
    "breasts",
    "nipple",
    "nipples",
    // What is only there for a scene.
    "cum",
    "ocum",
    "semen",
    "sperm",
    "leak",
    "leaks",
    "inflater",
    "strapon",
    "strap on",
    "dildo",
    "softbody",
    "soft body",
    "sweat",
    "effect",
    "effects",
    "overlay",
    "tattoo",
    // What makers of mods need.
    "test",
    "debug",
    "dummy",
    "fake",
    "invisible",
    "collision",
    "smp on",
    "placeholder",
    "template",
    "token",
    "updater",
    "controller",
    "hidden",
    "unused",
    "delete",
    "xx",
];
/// What nobody can see or what is only there to try something, whatever the player reads: the
/// invisible things of a mod can have the names of real ones.
const NOT_REAL: &[&str] = &[
    "invisible",
    "dummy",
    "empty",
    "test",
    "token",
    "debug",
    "placeholder",
    "naked",
    "nude",
];
/// Folders of meshes that are bodies, or things for scenes.
const NO_MESHES: [&str; 9] = [
    "character assets\\",
    "ostim\\",
    "sexlab\\",
    "schlong",
    "nudesuit",
    "tongue",
    "malebody",
    "malehands",
    "malefeet",
];

/// If a name is surely not English, so that no word here fits it: "Пальто" or "Rüstung". The
/// EditorID of such a thing is still the one of its maker.
///
/// shortcut: "Stadtwache" looks like English. Ask for the language of the game if that matters.
pub fn is_foreign(name: &str) -> bool {
    name.chars().any(|c| c.is_alphabetic() && !c.is_ascii())
}

/// If the name of this is one that only a program reads, such as `$TNG_TCT` or `sr_FHUTest01`, or
/// one of a skill that its mod made as armor.
fn is_technical(name: &str) -> bool {
    name.starts_with('$')
        || name.contains('_')
        || ["DUPLICATE", "Ash of War"]
            .iter()
            .any(|part| name.contains(part))
}

pub fn is_not_real(editor_id: &str) -> bool {
    has(&words(editor_id), NOT_REAL)
}

/// If this is no clothes at all. `meshes` are all that anybody wears with it.
pub fn is_no_clothes(name: &str, editor_id: &str, meshes: &[&str]) -> bool {
    let in_folder = |mesh: &&str| {
        let mesh = mesh.to_lowercase().replace('/', "\\");
        NO_MESHES.iter().any(|part| mesh.contains(part))
    };
    let is_none = |words: &[String]| {
        has(words, NO_CLOTHES) || has(words, OF_A_BODY) && !has(words, SURELY_WORN)
    };
    let by_id = || has(&words(editor_id), &["skin"]) || is_none(&words(editor_id));
    // Real clothes have a name, but not if the file with the names is missing.
    let is_none = (name.is_empty() || is_foreign(name)) && by_id()
        || is_technical(name)
        || is_none(&words(name));
    is_none || is_not_real(editor_id) || !meshes.is_empty() && meshes.iter().all(in_folder)
}

/// `ClothesFineDress01` is "clothes", "fine" and "dress", and `KSWigs` is "ks" and "wigs". In lower
/// case.
pub fn words(text: &str) -> Vec<String> {
    // The guard for a thigh is no guard of a town.
    let mut all: Vec<String> = Vec::new();
    for word in atrium_plugins::words(text) {
        match all.last_mut() {
            Some(last) if word == "guard" && PARTS.contains(&&**last) => last.push_str(&word),
            _ => all.push(word),
        }
    }
    all
}

const PARTS: [&str; 16] = [
    "abs", "arm", "back", "chest", "elbow", "face", "hand", "hip", "knee", "leg", "neck", "shin",
    "shoulder", "spine", "thigh", "wrist",
];

/// Whom clothes are made for by their name, with their factions or races in the game. A star
/// stands for any ending.
pub struct Owner {
    /// As in "Made for the Dawnguard".
    pub name: &'static str,
    words: &'static [&'static str],
    /// One of these. With a plus it has to be both.
    pub factions: &'static [&'static str],
    pub races: &'static [&'static str],
    /// All of them wear the same.
    pub uniform: bool,
    /// Clothes with such a name can be for anybody, and only armor is theirs.
    only_armor: bool,
}

const fn hold(
    name: &'static str,
    words: &'static [&'static str],
    factions: &'static [&'static str],
) -> Owner {
    Owner {
        only_armor: true,
        ..army(name, words, factions)
    }
}

const fn army(
    name: &'static str,
    words: &'static [&'static str],
    factions: &'static [&'static str],
) -> Owner {
    Owner {
        uniform: true,
        ..faction(name, words, factions)
    }
}

const fn faction(
    name: &'static str,
    words: &'static [&'static str],
    factions: &'static [&'static str],
) -> Owner {
    Owner {
        name,
        words,
        factions,
        races: &[],
        uniform: false,
        only_armor: false,
    }
}

const fn race(
    name: &'static str,
    words: &'static [&'static str],
    races: &'static [&'static str],
) -> Owner {
    Owner {
        name,
        words,
        factions: &[],
        races,
        uniform: false,
        only_armor: false,
    }
}

/// All of them, also those of a hold.
const GUARDS: &str = "guards";
impl Owner {
    /// What people like these are called in `tags.rs`, if that is all of them.
    pub fn tag(&self) -> Option<&'static str> {
        match self.name {
            "the Thalmor" => Some("thalmor"),
            "the Forsworn" => Some("forsworn"),
            "vampires" => Some("vampire"),
            "necromancers and cultists" => Some("warlock"),
            "priests" => Some("priest"),
            "beggars" => Some("beggar"),
            "bards" => Some("bard"),
            "Jarls" => Some("jarl"),
            _ => None,
        }
    }

    /// Any guard can wear what is only called the armor of a guard.
    pub fn is_army(&self) -> bool {
        self.uniform && self.name != GUARDS
    }
}

/// The first one that fits counts.
pub const OWNERS: &[Owner] = &[
    hold(
        "guards of Whiterun",
        &["whiterun"],
        &[
            "GuardFactionWhiterun",
            "GuardDialogueFaction+CrimeFactionWhiterun",
        ],
    ),
    hold(
        "guards of Solitude",
        &["solitude", "haafingar"],
        &[
            "GuardFactionSolitude",
            "GuardDialogueFaction+CrimeFactionHaafingar",
        ],
    ),
    hold(
        "guards of Windhelm",
        &["windhelm", "eastmarch"],
        &[
            "GuardFactionWindhelm",
            "GuardDialogueFaction+CrimeFactionEastmarch",
        ],
    ),
    hold(
        "guards of Markarth",
        &["markarth"],
        &[
            "GuardFactionMarkarth",
            "GuardDialogueFaction+CrimeFactionReach",
        ],
    ),
    hold(
        "guards of Riften",
        &["riften"],
        &[
            "GuardFactionRiften",
            "GuardDialogueFaction+CrimeFactionRift",
        ],
    ),
    hold(
        "guards of Falkreath",
        &["falkreath"],
        &[
            "GuardFactionFalkreath",
            "GuardDialogueFaction+CrimeFactionFalkreath",
        ],
    ),
    hold(
        "guards of Morthal",
        &["morthal", "hjaalmarch"],
        &["GuardDialogueFaction+CrimeFactionHjaalmarch"],
    ),
    hold(
        "guards of Dawnstar",
        &["dawnstar"],
        &[
            "GuardFactionDawnstar",
            "GuardDialogueFaction+CrimeFactionPale",
        ],
    ),
    hold(
        "guards of Winterhold",
        &["winterhold"],
        &["GuardDialogueFaction+CrimeFactionWinterhold"],
    ),
    army(
        "guards of Raven Rock",
        &["redoran guard", "raven rock"],
        &["DLC2RavenRockGuardFaction"],
    ),
    army(
        "Stormcloaks",
        &["stormcloak", "stormcloaks"],
        &["CWSonsFaction"],
    ),
    army(
        "the Penitus Oculatus",
        &["penitus", "oculatus"],
        &["PenitusOculatusFaction"],
    ),
    army(
        "Imperial soldiers",
        &[
            "imperial",
            "legion",
            "legionnaire",
            "legionary",
            "legate",
            "praetorian",
            "centurion",
        ],
        &["CWImperialFaction"],
    ),
    faction(
        "the Thalmor",
        &["thalmor", "justiciar"],
        &["ThalmorFaction"],
    ),
    faction(
        "the Dawnguard",
        &["dawnguard", "vampire hunter"],
        &["DLC1DawnguardFaction", "DLC1HunterFaction"],
    ),
    hold(
        "the Companions",
        &["companions", "wolf"],
        &["CompanionsFaction"],
    ),
    faction(
        "the Thieves Guild",
        &["thieves guild", "guild"],
        &["ThievesGuildFaction"],
    ),
    faction(
        "the Dark Brotherhood",
        &["shrouded", "dark brotherhood", "assassin", "assassins"],
        &["DarkBrotherhoodFaction"],
    ),
    faction(
        "the Forsworn",
        &["forsworn", "briarheart"],
        &["ForswornFaction"],
    ),
    faction("the Blades", &["blades"], &["BladesFaction"]),
    faction(
        "Vigilants of Stendarr",
        &["vigilant", "vigil", "stendarr"],
        &["VigilantOfStendarrFaction"],
    ),
    faction(
        "Greybeards",
        &["greybeard", "greybeards"],
        &["GreybeardFaction"],
    ),
    faction(
        "the College of Winterhold",
        &["college"],
        &["CollegeofWinterholdFaction"],
    ),
    faction("the Psijic Order", &["psijic"], &[]),
    faction("the Morag Tong", &["morag"], &["DLC2MoragTongFaction"]),
    faction("the Skaal", &["skaal"], &["DLC2SkaalVillageCitizenFaction"]),
    faction("the Silver Hand", &["silver hand"], &["SilverHandFaction"]),
    faction(
        "vampires",
        &["vampire", "vampires", "vampiric", "volkihar"],
        &["VampireFaction", "DLC1VampireFaction"],
    ),
    faction(
        "necromancers and cultists",
        &[
            "necromancer",
            "necromancers",
            "necromantic",
            "warlock",
            "cultist",
            "cult",
            "mythic dawn",
        ],
        &["WarlockFaction", "NecromancerFaction", "DLC2CultistFaction"],
    ),
    faction(
        "priests",
        &["monk", "priest", "priestess", "nun", "cleric"],
        &[
            "JobPriestFaction",
            "SolitudeTempleoftheDivinesFaction",
            "MarkarthTempleofDibellaFaction",
            "RiftenTempleofMaraFaction",
            "WhiterunTempleofKynarethFaction",
            "WindhelmTempleFaction",
            "DLC2RRTempleFaction",
        ],
    ),
    faction(
        "beggars",
        &["beggar", "ragged", "rags"],
        &["FavorJobsBeggarsFaction"],
    ),
    faction(
        "bards",
        &["bard", "bards"],
        &["JobBardFaction", "SolitudeBardsCollegeFaction"],
    ),
    faction("Jarls", &["jarl", "jarls"], &["JobJarlFaction"]),
    army(
        GUARDS,
        &["guard", "guards armor", "guardsman"],
        &["GuardDialogueFaction", "JobGuardCaptainFaction"],
    ),
    race("Khajiit", &["khajiit"], &["KhajiitRace*"]),
    race("Argonians", &["argonian"], &["ArgonianRace*"]),
    race(
        "Redguards",
        &["redguard", "hammerfell", "alik"],
        &["RedguardRace*"],
    ),
    race(
        "dark elves",
        &["dunmer", "dunmeri", "telvanni", "redoran", "hlaalu"],
        &["DarkElfRace*"],
    ),
    race("high elves", &["altmer"], &["HighElfRace*"]),
    race("wood elves", &["bosmer"], &["WoodElfRace*"]),
    race("Bretons", &["breton"], &["BretonRace*"]),
    race("Dremora", &["dremora"], &["DremoraRace*"]),
];
/// Clothes that somebody would only wear on one day, or that are one of a kind.
const FOR_NOBODY: &[&str] = &["wedding", "bride", "bridal", "nightingale", "archmage"];
/// Not people.
const CREATURES: &[&str] = &[
    "hagraven",
    "hagravens",
    "glenmoril",
    "spriggan",
    "troll",
    "werewolf",
    "werebear",
    "gargoyle",
    "skeever",
    "horse",
    "horses",
    "saddle",
    "horseshoe",
    "dog",
    "dogs",
    "husky",
    "mudcrab",
    "giant",
    "giants",
    "atronach",
    "lurker",
    "riekling",
    "rieklings",
];

/// Who should wear something, by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum For {
    /// By its place in `OWNERS`.
    Some(usize),
    /// This one person.
    One(atrium_plugins::Id),
    /// Nobody gets it by itself.
    Nobody,
    /// It is not made for people.
    Creatures,
}

pub fn is_for_creatures(words: &[String]) -> bool {
    has(words, CREATURES)
}

/// By the name of something. Clothes with the name of a town can be for anybody there, and its
/// armor is for its guards.
pub fn owner_of(words: &[String], is_armor: bool) -> Option<For> {
    if has(words, FOR_NOBODY) {
        return Some(For::Nobody);
    }
    let is_guard = is_armor || has(words, &["guard", "guards"]);
    let is_one = |one: &Owner| (!one.only_armor || is_guard) && has(words, one.words);
    OWNERS.iter().position(is_one).map(For::Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(text: &str) -> Kind {
        text.parse().unwrap()
    }

    #[test]
    fn finds_the_words_of_a_name() {
        let all = words("ClothesFineDress01 King's Robe");
        assert_eq!(all, ["clothes", "fine", "dress", "king", "s", "robe"]);
        assert_eq!(words("VikingStockingsX2"), ["viking", "stockings", "x"]);
        // Many makers begin with their letters.
        assert_eq!(words("KSWigsAnna"), ["ks", "wigs", "anna"]);
        assert_eq!(words("NPCRobeHDT"), ["npc", "robe", "hdt"]);
        assert_eq!(words("IRON SWORD"), ["iron", "sword"]);
        assert!(words("").is_empty());
    }

    #[test]
    fn a_type_has_one_name() {
        for (main, id, _) in MAINS {
            assert_eq!(Kind::of(main).to_string(), id);
            assert_eq!(kind(id), Kind::of(main));
        }
        for text in [
            "light/elven",
            "light/skimpy",
            "light/skimpy/elven",
            "skimpy",
            "skimpy/fur",
        ] {
            assert_eq!(kind(text).to_string(), text);
        }
        for text in [
            "",
            "elven",
            "light/",
            "light/elven/skimpy",
            "light/nothing",
            "Light",
        ] {
            assert!(text.parse::<Kind>().is_err(), "{text}");
        }
        let mut ids: Vec<_> = STYLES.iter().map(|style| style.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), STYLES.len(), "two styles with one name");
        // More has no room in the list below a picture.
        assert!(STYLES.iter().all(|style| style.name.len() <= 16));
        for of in STYLES.iter().filter_map(|style| part_of(style.id)) {
            assert!(ids.contains(&of), "{of}");
        }
    }

    #[test]
    fn skimpy_clothes_have_to_be_asked_for() {
        assert!(kind("light").takes(kind("light/elven")));
        assert!(!kind("light").takes(kind("light/skimpy/elven")));
        assert!(kind("light/skimpy").takes(kind("light/skimpy/elven")));
        assert!(kind("skimpy").takes(kind("light/skimpy/elven")));
        assert!(!kind("light/elven").takes(kind("light/fur")));
        assert!(!kind("skimpy").takes(kind("light/elven")));
        // An older rule for the tavern was also about cooks.
        assert!(kind("simple/tavern").takes(kind("simple/cook")));
        assert!(!kind("simple/cook").takes(kind("simple/tavern")));
    }

    #[test]
    fn finds_the_style_of_a_name() {
        let style = |main, name: &str| style_of(main, &[words(name)]);
        for (main, name, found) in [
            (Main::Light, "Elven Gilded Cuirass", Some("elven")),
            (Main::Heavy, "Nordic Carved Plate", Some("nordic")),
            (Main::Heavy, "Whiterun Guard's Armor", Some("guard")),
            (Main::Light, "Vampire Hunter's Coat", Some("dawnguard")),
            (Main::Strong, "Dragon Bone Plate", Some("dragon")),
            (Main::Robes, "Novice Robes of Alteration", Some("mage")),
            (Main::Fine, "Queen's Gown", Some("royal")),
            (Main::Simple, "Miner's Clothes", Some("miner")),
            (Main::Simple, "Chef's Apron", Some("cook")),
            (Main::Hats, "Straw Hat", Some("hat")),
            (Main::Simple, "Sports Shirt", Some("modern")),
            (Main::Light, "Vault Suit", None),
        ] {
            assert_eq!(style(main, name), found, "{name}");
        }
        // The name that the player reads counts first.
        let names = [words("Wisp Dress"), words("ArmorStormcloakCuirass")];
        assert_eq!(style_of(Main::Fine, &names), Some("dress"));
    }

    #[test]
    fn a_shirt_is_no_armor() {
        for (name, main) in [
            ("Nord Shirt", None),
            ("Whiterun Dress", None),
            ("Fur Coat", None),
            ("Colovian Doublet", None),
            // It says who wears it.
            ("Pirate Shirt", Some(Main::Simple)),
            ("Queen's Dress", Some(Main::Fine)),
            ("Mage Dress", Some(Main::Robes)),
            // The people of Raven Rock wear that.
            ("Dunmer Outfit", None),
            // Armor that its mod made cloth.
            ("Knight Outfit", Some(Main::Heavy)),
            ("Assassin Suit", Some(Main::Light)),
        ] {
            assert_eq!(cloth_of(&words(name)), main, "{name}");
        }
        assert!(is_garment(&words("Colovian Doublet")));
        assert!(is_garment(&words("Halter and Shorts")));
        let style = |main, name: &str| style_of(main, &[words(name)]);
        assert_eq!(style(Main::Heavy, "Colovian Cuirass"), Some("imperial"));
        assert_eq!(style(Main::Light, "Ashlander Armor"), Some("morrowind"));
        assert_eq!(style(Main::Simple, "Ashlander Tunic"), Some("dunmer"));
        assert_eq!(style(Main::Simple, "Hammerfell Kaftan"), Some("traveler"));
    }

    #[test]
    fn knows_what_is_private() {
        for name in [
            "Swimming Suit",
            "Ebony Bikini Thong",
            "See-Through Dress",
            "Topless Armor",
            "RedBra01",
            "G-String",
            "bathing suit",
            "Red Crop Tops",
            "Garter Belt",
            "Linen Briefs",
        ] {
            assert!(is_private(name), "{name}");
        }
        for name in [
            "Studded Bracers",
            "Fine Dress",
            "Embroidered Shirt",
            "Umbral Robes",
            "Snake Dress",
            "Bard's Lute",
            "Stalhrim Bikini Gorget",
            "Skimpy Iron Armor",
            "",
        ] {
            assert!(!is_private(name), "{name}");
        }
        assert!(is_for_swimming("SilkBikinitop") && is_skimpy("SilkBikinitop"));
    }

    #[test]
    fn only_what_is_no_clothing_has_no_picture() {
        for name in [
            "Silver Nipple Rings",
            "Lace Pasties",
            "Ring Piercings",
            "Chastity Belt",
            "Strap-On",
            "Naked Suit",
            "3BA_Vagina",
        ] {
            assert!(is_intimate(name), "{name}");
        }
        for name in [
            "Silk Panty",
            "Lace Lingerie",
            "Ebony Thong",
            "Nightgown",
            "See-Through Dress",
            "Swimming Suit",
            "Red Bra",
            "Snake Dress",
            "Canal Worker Shirt",
        ] {
            assert!(!is_intimate(name), "{name}");
        }
    }

    #[test]
    fn tells_clothes_from_what_only_mods_need() {
        let is_none = |name| is_no_clothes(name, "", &[]);
        for name in [
            "Softbody Special Body In Sex",
            "Inflater - leakThick",
            "Tongue 1",
            "ElfEars Smol MK1",
            "$TNG_TCT",
            "sr_FHUTest01",
            "Collision Body",
            "Curled Horns",
            "Limbless Cyborg",
            "Ash of War: Storm Blade",
        ] {
            assert!(is_none(name), "{name}");
        }
        for name in [
            "Iron Armor",
            "Wolfskin Cloak",
            "Earrings",
            "Winged Helmet",
            "Horned Helmet",
            "Scaled Pauldron with Horns",
            "Cyborg Gauntlets",
            "Armor of the Ash War",
        ] {
            assert!(!is_none(name), "{name}");
        }
        assert!(is_no_clothes("", "TNG_Skin_B00", &[]));
        assert!(!is_no_clothes("", "ClothesFishingHat", &[]));
        let body = "Actors\\Character\\Character Assets\\FemaleBody_1.nif";
        assert!(is_no_clothes("Red Dress", "", &[body]));
        assert!(!is_no_clothes("Red Dress", "", &["clothes\\red.nif", body]));
    }

    #[test]
    fn knows_whom_clothes_are_made_for() {
        let name = |text: &str, armor| match owner_of(&words(text), armor) {
            Some(For::Some(at)) => OWNERS[at].name,
            Some(For::Nobody) => "nobody",
            _ => "",
        };
        assert_eq!(
            name("Winterhold Guard's Armor", true),
            "guards of Winterhold"
        );
        assert_eq!(name("Solitude Dress", false), "");
        assert_eq!(name("Stormcloak Cuirass", true), "Stormcloaks");
        assert_eq!(name("Imperial Studded Armor", true), "Imperial soldiers");
        assert_eq!(name("Wedding Dress", false), "nobody");
        assert_eq!(name("Dawnguard Heavy Armor", true), "the Dawnguard");
        assert_eq!(name("Iron Armor", true), "");
        // The guards of a hold can also wear what is for all guards.
        let is_army = |text: &str| match owner_of(&words(text), true) {
            Some(For::Some(at)) => OWNERS[at].is_army(),
            _ => false,
        };
        assert!(is_army("Stormcloak Cuirass") && is_army("Winterhold Guard's Armor"));
        assert!(!is_army("Guard's Armor"));
        assert!(is_for_creatures(&words("Hagraven Feathers")));
        assert!(is_no_clothes("Парик", "KSWigs01", &[]));
        assert!(!is_no_clothes("Пальто", "FurCoat", &[]));
        // The EditorID can be the one of a copy, so it only counts if the name says nothing.
        assert!(!is_no_clothes("Tailor’s Coat", "KSWigs01", &[]));
    }
}
