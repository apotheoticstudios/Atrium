//! What somebody does, how well off they are, where they are from and how they fight, each with
//! the reason. NPC looks uses this file too, so it only needs the reader and `person`.
use super::person::{Person, later_factions};
use atrium_plugins::{Armor, Game, Id, Npc, Outfit, words};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// One thing that is known about somebody.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tag {
    /// Like `cook`. See `WORK`, `STANDING`, `ORIGIN` and `FIGHTS`.
    pub id: &'static str,
    /// Like `wears "ChefOutfit"`, to go on after the name of the person.
    pub why: String,
}

/// Only for somebody who is surely an adult: a `Person` is made from one of `Game::adults`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tags {
    /// The main one first. Empty if nothing says it, as for many in a town.
    pub work: Vec<Tag>,
    pub standing: Tag,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<Tag>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fights: Option<Tag>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old: Option<Tag>,
}

/// What the user says about somebody. It wins over everything else.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Said {
    /// One of `WORK`, or anything else for somebody without work.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standing: Option<String>,
}

/// By the ID of the NPC, like `0x1A696~Skyrim.esm`. In the rules it is `people.tags`.
pub type Corrections = HashMap<String, Said>;

/// The same for each record of these people. `records` is what `several_records` gives.
pub fn said(
    game: &Game,
    corrections: &Corrections,
    records: &HashMap<Id, Vec<Id>>,
) -> HashMap<Id, Said> {
    let all = corrections.iter();
    let all = all.filter_map(|(id, said)| Some((game.find(id)?, said)));
    let each = all.flat_map(|(id, said)| {
        let same = records.get(&id).cloned().unwrap_or_else(|| vec![id]);
        same.into_iter().map(|id| (id, said.clone()))
    });
    each.collect()
}

/// All tags that there are, for a window: ID and name.
#[derive(Serialize)]
pub struct Names {
    pub work: Vec<[&'static str; 2]>,
    pub standing: Vec<[&'static str; 2]>,
    origin: Vec<[&'static str; 2]>,
    fights: Vec<[&'static str; 2]>,
    age: Vec<[&'static str; 2]>,
}

/// If there is a tag with this ID.
pub fn is_one(id: &str) -> bool {
    let names = names();
    let all = [
        names.work,
        names.standing,
        names.origin,
        names.fights,
        names.age,
    ];
    all.iter().flatten().any(|one| one[0] == id)
}

pub fn names() -> Names {
    Names {
        work: WORK.iter().map(|work| [work.id, work.name]).collect(),
        standing: STANDING.map(|(id, name)| [id, name]).to_vec(),
        origin: ORIGIN.iter().map(|one| [one.0, one.1]).collect(),
        fights: FIGHTS.iter().map(|one| [one.0, one.1]).collect(),
        age: vec![["old", "Old people"]],
    }
}

impl Tags {
    /// All tags, those of the work first.
    pub fn all(&self) -> impl Iterator<Item = &Tag> {
        let others = [&self.origin, &self.fights, &self.old];
        let others = others.into_iter().flatten();
        self.work.iter().chain([&self.standing]).chain(others)
    }

    pub fn has(&self, id: &str) -> bool {
        self.all().any(|tag| tag.id == id)
    }
}

/// How much a sign counts. Only the strongest that somebody has are used.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Sign {
    /// The class and the voice. The game gives them to many others as well.
    Hint,
    /// What they wear, a word in the EditorID, and factions with others in them.
    Likely,
    /// The faction of a job, or the name.
    Certain,
}
use Sign::{Certain, Hint, Likely};

/// A kind of work, and how to see it. All names are EditorIDs, and a star stands for anything.
pub struct Work {
    pub id: &'static str,
    /// For several people, as in "Only for cooks".
    pub name: &'static str,
    /// Nobody else is in these.
    jobs: &'static [&'static str],
    /// Others can be in these too.
    factions: &'static [&'static str],
    /// Whole words of a name. The longest one that fits is the only one that counts.
    words: &'static [&'static str],
    /// Nobody else wears these.
    uniforms: &'static [&'static str],
    outfits: &'static [&'static str],
    /// Classes, and factions that say as little.
    classes: &'static [&'static str],
}

const NONE: Work = Work {
    id: "",
    name: "",
    jobs: &[],
    factions: &[],
    words: &[],
    uniforms: &[],
    outfits: &[],
    classes: &[],
};

/// Of several that are as sure, the first is the main one. So the more special ones come first.
pub const WORK: [Work; 38] = [
    Work {
        id: "jarl",
        name: "Jarls",
        jobs: &["JobJarlFaction", "JobOrcChiefFaction"],
        words: &["jarl", "emperor", "empress", "high king", "high queen"],
        uniforms: &["JarlClothes*", "UlfricOutfit"],
        ..NONE
    },
    Work {
        id: "steward",
        name: "Stewards",
        jobs: &["JobStewardFaction"],
        words: &["steward", "chamberlain"],
        ..NONE
    },
    Work {
        id: "housecarl",
        name: "Housecarls",
        jobs: &[
            "JobHousecarlFaction",
            "PlayerHousecarlFaction",
            "BYOHHousecarlFaction",
        ],
        words: &["housecarl"],
        ..NONE
    },
    Work {
        id: "jester",
        name: "Jesters",
        words: &["jester"],
        uniforms: &["*Jester*"],
        ..NONE
    },
    Work {
        id: "cook",
        name: "Cooks",
        jobs: &["Services*Cook"],
        words: &["cook", "chef", "baker"],
        uniforms: &["Chef*"],
        ..NONE
    },
    Work {
        id: "smith",
        name: "Smiths",
        jobs: &[
            "JobBlacksmithFaction",
            "JobTrainerSmithingFaction",
            "DLC2SkaalBlacksmith",
        ],
        words: &["blacksmith", "smith", "armorer", "weaponsmith"],
        uniforms: &["Blacksmith*"],
        classes: &["VendorBlacksmith", "TrainerSmithing*"],
        ..NONE
    },
    Work {
        id: "healer",
        name: "Healers and apothecaries",
        jobs: &["JobApothecaryFaction"],
        words: &[
            "healer",
            "apothecary",
            "alchemist",
            "herbalist",
            "physician",
            "surgeon",
        ],
        classes: &["VendorApothecary", "TrainerAlchemy*"],
        ..NONE
    },
    Work {
        id: "bard",
        name: "Bards",
        jobs: &[
            "JobBardFaction",
            "BardSingerFaction",
            "BYOHHouseBardFaction",
            "SolitudeBardsCollegeFaction",
        ],
        // The class is no sign: a hostler and a noble have it too.
        words: &["bard", "minstrel", "singer", "dancer"],
        ..NONE
    },
    Work {
        id: "innkeeper",
        name: "Innkeepers",
        jobs: &["JobInnkeeperFaction"],
        factions: &["JobRentRoomFaction"],
        words: &["innkeeper", "barkeep", "barkeeper", "bartender"],
        outfits: &["Barkeep*"],
        ..NONE
    },
    Work {
        id: "servant",
        name: "Servants and waitresses",
        jobs: &[
            "JobInnServer",
            "MarkarthCastleServantsFaction",
            "SolitudeBluePalaceServants",
            "WhiterunDragonsreachServants",
            "WindhelmCandlehearthWorkers",
            "MarkarthSilverBloodInnWorkerFaction",
        ],
        words: &[
            "servant", "maid", "barmaid", "waitress", "wench", "butler", "server",
        ],
        outfits: &["*Wench*"],
        ..NONE
    },
    Work {
        id: "priest",
        name: "Priests and monks",
        jobs: &[
            "JobPriestFaction",
            "*TempleOfDibellaFaction",
            "*TempleOfMaraFaction",
            "*TempleOfTheDivinesFaction",
            "*HallOfDeadFaction",
            "*HallOfTheDeadFaction",
            "WindhelmPriestsFaction",
            "WindhelmTempleFaction",
            "DLC2RRTempleFaction",
            "GreybeardFaction",
            "DLC1MothPriestFaction",
            "VigilantOfStendarrFaction",
        ],
        factions: &[
            "WhiterunTempleOfKynarethFaction",
            "FalkreathHouseofArkayFaction",
        ],
        words: &[
            "priest",
            "priestess",
            "monk",
            "nun",
            "acolyte",
            "vigilant",
            "greybeard",
        ],
        // The robes of a monk are no sign: travellers and heroes wear them too.
        outfits: &["PsijicMonk*"],
        classes: &["Priest"],
        ..NONE
    },
    Work {
        id: "mage",
        name: "Mages",
        jobs: &[
            "JobCourtWizardFaction",
            "JobSpellFaction",
            "CollegeOfWinterholdFaction",
            "DLC2StaffMakerFaction",
        ],
        factions: &[
            "JobTrainerAlterationFaction",
            "JobTrainerConjurationFaction",
            "JobTrainerDestructionFaction",
            "JobTrainerEnchantingFaction",
            "JobTrainerIllusionFaction",
            "JobTrainerRestorationFaction",
            "JobOrcWiseWomanFaction",
        ],
        words: &[
            "mage",
            "wizard",
            "sorcerer",
            "sorceress",
            "enchanter",
            "enchantress",
            "conjurer",
            "pyromancer",
            "cryomancer",
            "electromancer",
            "battlemage",
        ],
        outfits: &["College*", "CourtWizard*", "MageCommon*", "MageArchmage*"],
        classes: &[
            "CombatMage*",
            "CombatSorcerer",
            "TrainerAlteration*",
            "TrainerConjuration*",
            "TrainerDestruction*",
            "TrainerEnchanting*",
            "TrainerIllusion*",
            "TrainerRestoration*",
            "*Shaman",
        ],
        ..NONE
    },
    Work {
        id: "scholar",
        name: "Scholars",
        words: &[
            "scholar",
            "researcher",
            "historian",
            "librarian",
            "scribe",
            "archaeologist",
        ],
        ..NONE
    },
    Work {
        id: "hostler",
        name: "Stable hands and drivers",
        jobs: &[
            "JobHostlerFaction",
            "CarriageSystemFaction",
            "BYOHCarriageDriverFaction",
        ],
        words: &[
            "hostler",
            "stablemaster",
            "stable hand",
            "cart driver",
            "carriage driver",
        ],
        ..NONE
    },
    Work {
        id: "sailor",
        name: "Sailors",
        jobs: &[
            "SailorFaction",
            "Ships*Faction",
            "DLC1FerrySystemFaction",
            "DLC2NorthernMaidenFaction",
            "DLC2WaterStoneSailors",
        ],
        // The soldiers on that ship too.
        factions: &["DB11KatariahCrewFaction"],
        words: &[
            "sailor",
            "seaman",
            "deckhand",
            "first mate",
            "boatswain",
            "ship captain",
            "crewmember",
            "dockworker",
            "ferryman",
            "pirate",
            "corsair",
        ],
        outfits: &["Sailor*"],
        ..NONE
    },
    Work {
        id: "fisher",
        name: "Fishers",
        jobs: &["FishermanFaction"],
        factions: &["RiftenFisheryFaction"],
        words: &["fisherman", "fisher", "angler"],
        ..NONE
    },
    Work {
        id: "miner",
        name: "Miners",
        jobs: &[
            "JobMinerFaction",
            "*MinersFaction",
            "MarkarthSmelterWorkersFaction",
        ],
        factions: &["*MinerFaction", "FavorJobsMineOreFaction"],
        words: &["miner"],
        outfits: &["MinerClothes*"],
        classes: &["Miner"],
        ..NONE
    },
    Work {
        id: "lumberjack",
        name: "Lumberjacks",
        jobs: &["JobLumberjackFaction"],
        factions: &["FavorJobsChopWoodFaction"],
        words: &["lumberjack", "woodcutter"],
        classes: &["Lumberjack"],
        ..NONE
    },
    Work {
        id: "farmer",
        name: "Farmers",
        jobs: &["JobFarmerFaction", "WEFarmerFaction"],
        factions: &["FavorJobsGatherWheatFaction"],
        words: &["farmer", "farmhand", "shepherd"],
        classes: &["Farmer", "*FarmFaction"],
        ..NONE
    },
    Work {
        id: "merchant",
        name: "Merchants",
        jobs: &[
            "JobTailorFaction",
            "JobJewelerFaction",
            "JobFletcherFaction",
            "JobStreetVendorFaction",
            "CaravanMerchant",
        ],
        // All who sell something are in the first: smiths, innkeepers and mages too.
        factions: &["JobMerchantFaction", "JobMiscFaction", "JobFenceFaction"],
        words: &[
            "merchant",
            "trader",
            "shopkeeper",
            "vendor",
            "peddler",
            "tailor",
            "jeweler",
            "fletcher",
        ],
        outfits: &["MerchantClothes*"],
        classes: &["VendorPawnbroker", "VendorTailor", "VendorFletcher"],
        ..NONE
    },
    Work {
        id: "courier",
        name: "Couriers",
        words: &["courier", "messenger"],
        ..NONE
    },
    Work {
        id: "thalmor",
        name: "Thalmor",
        jobs: &[
            "ThalmorFaction",
            "JobJusticiar",
            "MGThalmorFaction",
            "MS09NorthwatchFaction",
        ],
        words: &["thalmor"],
        outfits: &["Thalmor*"],
        classes: &["EncClassThalmor*"],
        ..NONE
    },
    Work {
        id: "guard",
        name: "Guards",
        jobs: &[
            "GuardDialogueFaction",
            "JobGuardCaptainFaction",
            "DLC2RavenRockGuardFaction",
        ],
        // The Companions and all orcs in strongholds are in the first too.
        factions: &["IsGuardFaction", "GuardFaction*"],
        words: &["guard", "jailor", "gatekeeper"],
        outfits: &["Guard*"],
        ..NONE
    },
    Work {
        id: "soldier",
        name: "Soldiers",
        jobs: &[
            "CWImperialFaction",
            "CWSonsFaction",
            "PenitusOculatusFaction",
            "DBPenitusOculatusFaction",
        ],
        words: &["soldier", "legate", "legionnaire", "quartermaster"],
        outfits: &["CWSoldier*", "SonsOfSkyrim*", "PenitusOculatus*"],
        classes: &["CWSoldierClass", "Soldier*"],
        ..NONE
    },
    Work {
        id: "companion",
        name: "Companions",
        jobs: &["CompanionsFaction"],
        ..NONE
    },
    Work {
        id: "mercenary",
        name: "Mercenaries and adventurers",
        jobs: &["PotentialHireling", "CurrentHireling"],
        factions: &["MS08AlikrFaction"],
        words: &[
            "mercenary",
            "sellsword",
            "bodyguard",
            "adventurer",
            "spellsword",
            "treasure hunter",
            "bounty hunter",
        ],
        outfits: &[
            "WEBattlemage*",
            "WEBerserker*",
            "WEBrawler*",
            "WEMageStaffShield*",
            "WERangedConjurer*",
            "WESpellsword*",
            "WEWarriorTank*",
        ],
        ..NONE
    },
    Work {
        id: "vampire-hunter",
        name: "Vampire hunters and Silver Hand",
        jobs: &[
            "DLC1DawnguardFaction",
            "DLC1HunterFaction",
            "SilverHandFaction",
        ],
        words: &["vampire hunter", "witch hunter", "dawnguard", "silver hand"],
        outfits: &["DLC1OutfitDawnguard*", "DawnguardArmor*"],
        ..NONE
    },
    Work {
        id: "assassin",
        name: "Assassins",
        jobs: &["DarkBrotherhoodFaction", "DLC2MoragTongFaction"],
        words: &["assassin", "listener"],
        outfits: &["DBArmor*"],
        ..NONE
    },
    Work {
        id: "thief",
        name: "Thieves",
        jobs: &["ThievesGuildFaction", "WIThiefFaction"],
        words: &["thief", "pickpocket", "burglar", "cutpurse"],
        outfits: &["ThievesGuild*", "WEThief*"],
        ..NONE
    },
    Work {
        id: "vampire",
        name: "Vampires",
        jobs: &["VampireFaction", "DLC1VampireFaction"],
        words: &["vampire", "vampire lord"],
        classes: &["EncClassVampire"],
        ..NONE
    },
    Work {
        id: "warlock",
        name: "Warlocks, necromancers and cultists",
        jobs: &[
            "WarlockFaction",
            "NecromancerFaction",
            "DLC2CultistFaction",
            "DA14CultistFaction",
            "DA16VaerminaHostileFaction",
        ],
        words: &[
            "warlock",
            "necromancer",
            "necromage",
            "cultist",
            "devotee",
            "witch",
        ],
        outfits: &["Necromancer*", "Warlock*", "MythicDawn*"],
        ..NONE
    },
    Work {
        id: "forsworn",
        name: "Forsworn",
        jobs: &["ForswornFaction"],
        words: &["forsworn", "briarheart"],
        // The class is no sign: a shaman of the Skaal and a witch have it too.
        outfits: &["Forsworn*"],
        ..NONE
    },
    Work {
        id: "bandit",
        name: "Bandits",
        jobs: &["BanditFaction"],
        words: &[
            "bandit",
            "outlaw",
            "marauder",
            "highwayman",
            "thug",
            "smuggler",
            "robber",
            "raider",
            "brigand",
            "looter",
        ],
        outfits: &["BanditArmor*", "BanditMage*"],
        ..NONE
    },
    Work {
        id: "hunter",
        name: "Hunters",
        jobs: &[
            "HunterFaction",
            "WEServicesHunterFaction",
            "DLC2HunterFaction",
        ],
        words: &["hunter", "huntsman", "huntress", "trapper"],
        outfits: &["HunterClothes*", "HunterOutfit*"],
        ..NONE
    },
    Work {
        id: "noble",
        name: "Nobles",
        words: &[
            "noble",
            "nobleman",
            "noblewoman",
            "dignitary",
            "thane",
            "lord",
            "lady",
            "count",
            "countess",
            "duke",
            "duchess",
            "baron",
            "baroness",
            "prince",
            "princess",
        ],
        outfits: &["FineClothes*", "MavenBlackBriar*"],
        ..NONE
    },
    Work {
        id: "prisoner",
        name: "Prisoners",
        jobs: &["dunPrisonerFaction", "MS09NorthwatchPrisonerFaction"],
        words: &[
            "prisoner",
            "captive",
            "slave",
            "vampire cattle",
            "vampire s cattle",
        ],
        outfits: &["*Prisoner*"],
        classes: &["Prisoner"],
        ..NONE
    },
    Work {
        id: "beggar",
        name: "Beggars",
        jobs: &["FavorJobsBeggarsFaction", "DLC2RRBeggarFaction"],
        words: &["beggar", "vagrant"],
        outfits: &["Beggar*"],
        classes: &["Beggar"],
        ..NONE
    },
    Work {
        id: "traveller",
        name: "Travellers and pilgrims",
        words: &["traveler", "traveller", "pilgrim", "wanderer", "passenger"],
        ..NONE
    },
];

/// Names with a word of some work in them that say nothing about it.
const NO_WORK: [&str; 3] = ["vampire s thrall", "dragon priest", "guard dog"];

pub const STANDING: [(&str, &str); 4] = [
    ("ruler", "Rulers"),
    ("rich", "Rich people"),
    ("common", "Common people"),
    ("poor", "Poor people"),
];
const RULERS: [&str; 1] = ["jarl"];
const RICH: [&str; 2] = ["steward", "noble"];
const POOR: [&str; 2] = ["beggar", "prisoner"];
/// A soldier or a guard with one of these in the name, or in one of these factions, leads others.
const RANKS: [&str; 5] = ["general", "legate", "commander", "captain", "officer"];
const LEADERS: [&str; 3] = [
    "CWFieldCOFaction",
    "CWJobFortCommanderFaction",
    "JobGuardCaptainFaction",
];
/// Clothes that say how well off somebody is, by the outfit or by what is on the body.
const CLOTHES: [(&str, &[&str], &[&str]); 2] = [
    (
        "rich",
        &[
            "*FineClothes*",
            "MavenBlackBriar*",
            "MageArchmage*",
            "*Officer*",
            "*Commander*",
            "DLC1VolkiharVampire*",
        ],
        // The family of Harkon, and the lords of the Telvanni.
        &["*Royal*", "*Telvani*"],
    ),
    ("poor", &["Beggar*", "*Prisoner*"], &[]),
];

/// Those with a faction first, since their race says less. The races go by the start of their
/// EditorID, so a race of a mod that is made from one of these belongs to it too.
pub const ORIGIN: [(&str, &str, &[&str], &str); 14] = [
    ("skaal", "Skaal", &["DLC2SkaalVillageCitizenFaction"], ""),
    ("alikr", "Alik'r", &["MS08AlikrFaction"], ""),
    ("reach", "People of the Reach", &["ForswornFaction"], ""),
    ("nord", "Nords", &[], "NordRace"),
    ("imperial", "Imperials", &[], "ImperialRace"),
    ("breton", "Bretons", &[], "BretonRace"),
    ("redguard", "Redguards", &[], "RedguardRace"),
    ("dark-elf", "Dark Elves", &[], "DarkElfRace"),
    ("high-elf", "High Elves", &[], "HighElfRace"),
    ("wood-elf", "Wood Elves", &[], "WoodElfRace"),
    ("snow-elf", "Snow Elves", &[], "SnowElfRace"),
    ("orc", "Orcs", &[], "OrcRace"),
    ("khajiit", "Khajiit", &[], "KhajiitRace"),
    ("argonian", "Argonians", &[], "ArgonianRace"),
];

/// How somebody fights, and the words of the classes that say so.
pub const FIGHTS: [(&str, &str, &[&str]); 6] = [
    (
        "magic",
        "Fight with magic",
        &[
            "mage",
            "wizard",
            "sorcerer",
            "mystic",
            "shaman",
            "alteration",
            "conjuration",
            "destruction",
            "illusion",
            "restoration",
            "enchanting",
        ],
    ),
    (
        "bow",
        "Fight with a bow",
        &["missile", "ranger", "archer", "marksman"],
    ),
    (
        "stealth",
        "Sneak",
        &[
            "thief",
            "rogue",
            "assassin",
            "nightblade",
            "nightingale",
            "sneak",
            "pickpocket",
            "lockpick",
        ],
    ),
    ("heavy", "Fight in heavy armor", &[]),
    ("light", "Fight in light armor", &[]),
    ("peaceful", "Do not fight", &[]),
];

/// The game gives many of these the class of a fighter.
const PEACEFUL: [&str; 20] = [
    "jarl",
    "steward",
    "jester",
    "cook",
    "smith",
    "healer",
    "bard",
    "innkeeper",
    "servant",
    "scholar",
    "hostler",
    "sailor",
    "fisher",
    "miner",
    "lumberjack",
    "farmer",
    "merchant",
    "courier",
    "noble",
    "traveller",
];

/// Old people with a voice of their own.
const OLD_VOICES: [&str; 4] = [
    "MaleUniqueArngeir",
    "MaleUniqueEsbern",
    "MaleUniqueKodlakWhitemane",
    "MaleUniqueSeptimus",
];

/// If an EditorID is this one. A star stands for anything.
fn is(name: &str, one: &str) -> bool {
    let (name, one) = (name.to_lowercase(), one.to_lowercase());
    let mut parts = one.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<_> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        let Some((_, after)) = rest.split_once(part) else {
            return false;
        };
        rest = after;
    }
    rest.ends_with(last)
}

fn is_any(name: &str, all: &[&str]) -> bool {
    all.iter().any(|one| is(name, one))
}

/// The kinds of work that the words of a name say. In "Treasure Hunter" that is not the hunter.
fn work_in(name: &str) -> Vec<usize> {
    let mut all = words(name);
    let phrases = WORK.iter().enumerate();
    let phrases = phrases.flat_map(|(at, work)| work.words.iter().map(move |one| (*one, at)));
    let phrases = phrases.chain(NO_WORK.map(|one| (one, usize::MAX)));
    let mut phrases: Vec<(Vec<_>, _)> = phrases
        .map(|(one, at)| (one.split(' ').collect(), at))
        .collect();
    phrases.sort_by_key(|(one, _)| std::cmp::Reverse(one.len()));
    let mut found = Vec::new();
    for (one, at) in phrases {
        while let Some(start) = all.windows(one.len()).position(|some| some == one) {
            all.splice(start..start + one.len(), [String::new()]);
            found.push(at);
        }
    }
    found.retain(|at| *at != usize::MAX);
    found
}

type Signs = HashMap<usize, (Sign, String)>;

/// What all of them have in common. Several if the game picks one by chance.
fn common<'a>(npcs: &[&'a Npc], signs: impl Fn(&'a Npc) -> Vec<(usize, Sign, String)>) -> Signs {
    let mut all = npcs.iter().map(|npc| {
        let mut best = Signs::new();
        for (work, sure, why) in signs(npc) {
            let known = best.entry(work).or_insert_with(|| (sure, why.clone()));
            if known.0 < sure {
                *known = (sure, why);
            }
        }
        best
    });
    let first = all.next().unwrap_or_default();
    all.fold(first, |mut signs, other| {
        signs.retain(|work, sign| {
            let other = other.get(work);
            sign.0 = other.map_or(sign.0, |other| sign.0.min(other.0));
            other.is_some()
        });
        signs
    })
}

/// What is known about this person. `said` is what the user has said about them.
pub fn of(game: &Game, person: &Person, said: Option<&Said>) -> Tags {
    let other = |id: Id| game.other(id).map_or("", |other| &*other.editor_id);
    let by = |name: &str, all: fn(&Work) -> &'static [&'static str], sure: Sign, why: String| {
        let fits = WORK.iter().enumerate();
        let fits = fits.filter(|(_, work)| !name.is_empty() && is_any(name, all(work)));
        let signs = fits.map(|(at, _)| (at, sure, why.clone()));
        signs.collect::<Vec<_>>()
    };
    let in_name = |name: &str, sure: Sign, why: &str| {
        let found = work_in(name).into_iter();
        let found = found.map(|at| (at, sure, format!("{why} \"{name}\"")));
        found.collect::<Vec<_>>()
    };
    let all = [
        common(&person.factions, |npc| {
            let later = later_factions(game, npc);
            let all = npc.factions.iter().chain(&later);
            let all = all.flat_map(|id| {
                let name = other(*id);
                let why = format!("is in the faction \"{name}\"");
                let sure = by(name, |work| work.jobs, Certain, why.clone());
                let likely = by(name, |work| work.factions, Likely, why.clone());
                let hint = by(name, |work| work.classes, Hint, why);
                sure.into_iter().chain(likely).chain(hint)
            });
            all.collect()
        }),
        common(&person.base, |npc| in_name(&npc.name, Certain, "is called")),
        common(&[person.npc], |npc| {
            in_name(&npc.editor_id, Likely, "has the EditorID")
        }),
        common(&person.inventory, |npc| {
            let Some(outfit) = npc.outfit.and_then(|id| game.outfit(id)) else {
                return Vec::new();
            };
            let why = format!("wears \"{}\"", outfit.editor_id);
            let sure = by(
                &outfit.editor_id,
                |work| work.uniforms,
                Certain,
                why.clone(),
            );
            let likely = by(&outfit.editor_id, |work| work.outfits, Likely, why);
            sure.into_iter().chain(likely).collect()
        }),
        common(&person.stats, |npc| {
            let name = npc.class.map_or("", other);
            let why = format!("has the class \"{name}\"");
            let mut all = by(name, |work| work.classes, Hint, why);
            // Some farmers and miners fight with magic.
            let is_plain =
                outfit(game, person).is_some_and(|one| is(&one.editor_id, "FarmClothes*"));
            all.retain(|(at, ..)| !is_plain || WORK[*at].id != "mage");
            all
        }),
    ];
    let signs = common_of(all);
    let best = signs.values().map(|(sure, _)| *sure).max();
    let mut work: Vec<_> = signs.into_iter().collect();
    work.retain(|(_, (sure, _))| Some(*sure) == best);
    work.sort_by_key(|(at, _)| *at);
    let work = work.into_iter().map(|(at, (_, why))| Tag {
        id: WORK[at].id,
        why,
    });
    let mut work: Vec<_> = work.collect();
    let chosen = said.and_then(|said| said.work.as_deref());
    if let Some(chosen) = chosen {
        let known = WORK.iter().filter(|work| work.id == chosen);
        work = known.map(|work| by_you(work.id)).collect();
    }

    let standing = standing(game, person, &work, said);
    Tags {
        origin: origin(game, person),
        fights: fights(game, person, &work),
        old: old(game, person),
        standing,
        work,
    }
}

const BY_YOU: &str = "is what you chose";
fn by_you(id: &'static str) -> Tag {
    let why = BY_YOU.to_owned();
    Tag { id, why }
}

/// The reason for something that follows from this work.
fn because_of(work: &Tag) -> String {
    match &*work.why {
        BY_YOU => "has the work that you chose".to_owned(),
        why => why.to_owned(),
    }
}

/// The strongest sign for each.
fn common_of(all: impl IntoIterator<Item = Signs>) -> Signs {
    let mut signs = Signs::new();
    for (work, sign) in all.into_iter().flatten() {
        let known = signs.entry(work).or_insert_with(|| sign.clone());
        if known.0 < sign.0 {
            *known = sign;
        }
    }
    signs
}

/// The outfit that all of them have.
fn outfit<'a>(game: &'a Game, person: &Person) -> Option<&'a Outfit> {
    let own = person.outfit()?;
    (person.wears(own) == Some(true)).then(|| game.outfit(own))?
}

/// What these clothes have for the body.
fn on_body<'a>(game: &'a Game, outfit: &'a Outfit) -> impl Iterator<Item = &'a Armor> {
    let things = outfit.items.iter().flat_map(|id| game.things(*id));
    let armors = things.filter_map(|id| game.armor(id));
    armors.filter(|armor| armor.slots & 4 != 0)
}

fn standing(game: &Game, person: &Person, work: &[Tag], said: Option<&Said>) -> Tag {
    let chosen = said.and_then(|said| said.standing.as_deref());
    let chosen = STANDING.iter().find(|(id, _)| Some(*id) == chosen);
    if let Some((id, _)) = chosen {
        return by_you(id);
    }
    let by_work = [("ruler", &RULERS[..]), ("rich", &RICH), ("poor", &POOR)];
    let by_work = by_work.into_iter().find_map(|(id, all)| {
        let tag = work.iter().find(|tag| all.contains(&tag.id))?;
        let why = because_of(tag);
        Some(Tag { id, why })
    });
    let by_rank = || {
        let fights = |tag: &Tag| ["soldier", "guard"].contains(&tag.id);
        let first = work.iter().any(fights).then(|| person.factions.first())??;
        let all = first.factions.iter().chain(&first.later_factions);
        let mut all = all.filter_map(|id| Some(&*game.other(*id)?.editor_id));
        let why = match all.find(|name| is_any(name, &LEADERS)) {
            Some(name) => format!("is in the faction \"{name}\""),
            None => {
                let name = person.name();
                let has_rank = words(name).iter().any(|word| RANKS.contains(&&**word));
                has_rank.then(|| format!("is called \"{name}\""))?
            }
        };
        Some(Tag { id: "rich", why })
    };
    let by_clothes = || {
        let outfit = outfit(game, person)?;
        let on_body: Vec<_> = on_body(game, outfit).collect();
        let (id, name) = CLOTHES.iter().find_map(|(id, outfits, pieces)| {
            let has =
                |armor: &&&Armor| is_any(&armor.editor_id, pieces) || is_any(&armor.name, pieces);
            let piece = on_body
                .first()
                .filter(|_| on_body.iter().all(|one| has(&one)));
            let fits = is_any(&outfit.editor_id, outfits) || piece.is_some();
            fits.then_some((*id, &outfit.editor_id))
        })?;
        let why = format!("wears \"{name}\"");
        Some(Tag { id, why })
    };
    let found = by_work.or_else(by_rank).or_else(by_clothes);
    found.unwrap_or_else(|| Tag {
        id: "common",
        why: "has no sign of anything else".to_owned(),
    })
}

fn origin(game: &Game, person: &Person) -> Option<Tag> {
    let races = person.traits.iter().map(|npc| game.race(npc.race?));
    let races: Vec<_> = races.collect::<Option<_>>()?;
    ORIGIN.iter().find_map(|(id, _, factions, start)| {
        let is_member = |npc: &&Npc| {
            let mut all = npc.factions.iter().chain(&npc.later_factions);
            all.any(|id| {
                let other = game.other(*id);
                other.is_some_and(|other| is_any(&other.editor_id, factions))
            })
        };
        // Some mods copy a race and put their own letters in front.
        let is_of = |race: &&atrium_plugins::Race| race.editor_id.contains(start);
        let why = if !factions.is_empty() {
            let is_one = !person.factions.is_empty() && person.factions.iter().all(is_member);
            is_one.then(|| format!("is in the faction \"{}\"", factions[0]))
        } else {
            let is_one = !races.is_empty() && races.iter().all(is_of);
            is_one.then(|| format!("has the race \"{}\"", races[0].editor_id))
        };
        Some(Tag { id, why: why? })
    })
}

fn fights(game: &Game, person: &Person, work: &[Tag]) -> Option<Tag> {
    let pieces = outfit(game, person).map(|outfit| {
        let armors = on_body(game, outfit);
        armors.map(|armor| armor.weight).collect::<Vec<_>>()
    });
    let pieces = pieces.unwrap_or_default();
    let wears = |weight| !pieces.is_empty() && pieces.iter().all(|one| *one == weight);
    let armor = || {
        let id = match () {
            () if wears(1) => "heavy",
            () if wears(0) => "light",
            () => return None,
        };
        let why = format!("wears \"{}\"", outfit(game, person)?.editor_id);
        Some(Tag { id, why })
    };
    let peaceful = work.first().filter(|tag| PEACEFUL.contains(&tag.id));
    if let Some(tag) = peaceful {
        let none = || Tag {
            id: "peaceful",
            why: because_of(tag),
        };
        return Some(armor().unwrap_or_else(none));
    }
    let class = person.stats.iter().map(|npc| game.other(npc.class?));
    let class: Vec<_> = class.collect::<Option<_>>()?;
    let by_class = FIGHTS.iter().find_map(|(id, _, all)| {
        let fits = |class: &&atrium_plugins::Other| {
            let words = words(&class.editor_id);
            words.iter().any(|word| all.contains(&&**word))
        };
        let first = class.first().filter(|_| class.iter().all(fits))?;
        let why = format!("has the class \"{}\"", first.editor_id);
        Some(Tag { id, why })
    });
    let by_work = || {
        let mage = work.first().filter(|tag| tag.id == "mage")?;
        let why = because_of(mage);
        Some(Tag { id: "magic", why })
    };
    by_class.or_else(armor).or_else(by_work)
}

fn old(game: &Game, person: &Person) -> Option<Tag> {
    let is_old = |npc: &&Npc| {
        let race = npc.race.and_then(|id| game.race(id));
        let voice = npc.voice.and_then(|id| game.other(id));
        race.is_some_and(|race| race.editor_id.contains("ElderRace"))
            || voice.is_some_and(|voice| {
                let name = &*voice.editor_id;
                OLD_VOICES.contains(&name) || words(name).iter().any(|word| word == "old")
            })
    };
    let is_old = !person.traits.is_empty() && person.traits.iter().all(is_old);
    is_old.then(|| Tag {
        id: "old",
        why: "has the face or the voice of somebody old".to_owned(),
    })
}
