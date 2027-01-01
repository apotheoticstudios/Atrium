//! What somebody is and does, how well off they are, where they are from and how they fight, each
//! with the reason. NPC looks uses this file too, so it only needs the reader,
//! `groups` and `person`.
use super::groups::TOWNS;
use super::person::{Person, later_factions};
use atrium_plugins::{Armor, Game, Id, Npc, Outfit, words};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::LazyLock;

/// One thing that is known about somebody.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tag {
    /// Like `cook`. See `WORK`, `BEINGS`, `ROLES`, `STANDING`, `HOMES`, `ORIGIN` and `FIGHTS`.
    pub id: &'static str,
    /// Like `wears "ChefOutfit"`, to go on after the name of the person.
    pub why: String,
}

/// Only for somebody who is surely an adult: a `Person` is made from one of `Game::adults`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tags {
    /// The main one first. Empty if nothing says it, as for many in a town.
    pub work: Vec<Tag>,
    /// Only for those who are not like other people, such as ghosts. Nobody of them gets anything by
    /// chance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub being: Option<Tag>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub role: Vec<Tag>,
    /// The town or the hold, and if it is cold there.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub place: Vec<Tag>,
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
    being: Vec<[&'static str; 2]>,
    role: Vec<[&'static str; 2]>,
    place: Vec<[&'static str; 2]>,
    pub standing: Vec<[&'static str; 2]>,
    origin: Vec<[&'static str; 2]>,
    fights: Vec<[&'static str; 2]>,
    age: Vec<[&'static str; 2]>,
}

/// The kind that a tag with this ID is of, as in `Names`. `None` if there is no such tag. A group of
/// tags counts as work.
pub fn kind_of(id: &str) -> Option<&'static str> {
    let is_in = |all: &[(&str, &str)]| all.iter().any(|one| one.0 == id);
    Some(match () {
        () if WORK.iter().any(|work| work.id == id) => "work",
        () if SETS.iter().any(|set| set.0 == id) => "work",
        () if BEINGS.iter().any(|being| being.id == id) => "being",
        () if is_in(&ROLES) => "role",
        () if is_in(&STANDING) => "standing",
        () if id == COLD[0] || HOMES.iter().any(|home| home.0 == id) => "place",
        () if ORIGIN.iter().any(|one| one.0 == id) => "origin",
        () if FIGHTS.iter().any(|one| one.0 == id) => "fights",
        () if id == "old" => "age",
        () => return None,
    })
}

/// If there is a tag with this ID.
pub fn is_one(id: &str) -> bool {
    kind_of(id).is_some()
}

/// If this is the tag, or a group with it.
pub fn means(name: &str, tag: &str) -> bool {
    let mut sets = SETS.iter().filter(|set| set.0 == name);
    name == tag || sets.any(|set| set.2.contains(&tag))
}

pub fn names() -> Names {
    Names {
        work: WORK.iter().map(|work| [work.id, work.name]).collect(),
        being: BEINGS.iter().map(|one| [one.id, one.name]).collect(),
        role: ROLES.map(|(id, name)| [id, name]).to_vec(),
        place: HOMES
            .iter()
            .map(|one| [one.0, one.1])
            .chain([COLD])
            .collect(),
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
        let first = self.being.iter().chain(&self.work).chain(&self.role);
        // Most people are common, so that says nothing.
        let standing = Some(&self.standing).filter(|tag| tag.id != COMMON);
        let all = first.chain(standing).chain(&self.place);
        all.chain(others)
    }

    /// If they have this tag, or one of a group such as `fighters`.
    pub fn has(&self, id: &str) -> bool {
        id == self.standing.id || self.all().any(|tag| means(id, tag.id))
    }

    /// If a choice with these tags is for them. Of several of one kind, one is enough, and there
    /// must be one of each kind: "guard, soldier, nord" is for guards and soldiers who are Nords.
    pub fn fit(&self, asked: &[String]) -> bool {
        asked.iter().all(|one| {
            let same = asked.iter().filter(|other| kind_of(other) == kind_of(one));
            { same }.any(|tag| self.has(tag))
        })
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
pub const WORK: [Work; 41] = [
    Work {
        id: "jarl",
        name: "Jarls",
        jobs: &["JobJarlFaction", "JobOrcChiefFaction"],
        words: &["jarl", "emperor", "empress", "high king", "high queen"],
        uniforms: &[
            "JarlClothesOutfit*",
            "JarlClothesElisif",
            "JarlClothesTorygg",
            "UlfricOutfit",
        ],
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
            "paladin",
        ],
        // The robes of a monk are no sign: travellers and heroes wear them too.
        outfits: &["PsijicMonk*", "Vigilant*"],
        classes: &["Priest", "Vigilant*", "DLC1RuunvaldFaction"],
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
            "DLC2SkaalShamanFaction",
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
        outfits: &[
            "College*",
            "CourtWizard*",
            "DLC2Miraak*",
            "MageCommon*",
            "MageArchmage*",
        ],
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
            "genealogist",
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
        classes: &["*StablesFaction"],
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
        words: &["farmer", "farmhand", "shepherd", "cow hand"],
        classes: &["Farmer", "*FarmFaction"],
        ..NONE
    },
    Work {
        id: "worker",
        name: "Workers",
        words: &["laborer", "labourer", "gravedigger", "worker"],
        // The owners are in it too.
        classes: &["*MeaderyFaction"],
        ..NONE
    },
    Work {
        id: "teacher",
        name: "Teachers and caretakers",
        factions: &["RiftenHonorhallOrphanageFaction"],
        words: &["teacher", "headmistress", "tutor", "caretaker"],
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
        id: "executioner",
        name: "Executioners",
        words: &["headsman", "executioner"],
        outfits: &["*Headsman*"],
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
        words: &[
            "soldier",
            "general",
            "legate",
            "legionnaire",
            "quartermaster",
        ],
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
        outfits: &["DBArmor*", "RedguardClothesOutfitDB*"],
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
        outfits: &["Necromancer*", "Warlock*", "MythicDawn*", "Vaermina*"],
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
        factions: &["MS07Bandit*", "RiftenRatway*Enemy"],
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
        outfits: &["FineClothes*", "MavenBlackBriar*", "JarlClothes*"],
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
        classes: &["Prisoner", "TownCidhnaMinePrisoner*"],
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

/// Groups of tags, for programs that mean all who live alike. `Tags::has` knows them, and no window
/// lets anybody choose them. Each work is in one at least.
pub const SETS: [(&str, &str, &[&str]); 9] = [
    (
        "fighters",
        "Fighters",
        &[
            "housecarl",
            "guard",
            "soldier",
            "companion",
            "mercenary",
            "vampire-hunter",
            "forsworn",
            "bandit",
            "hunter",
            "executioner",
        ],
    ),
    (
        "hard-workers",
        "People with hard work",
        &[
            "smith",
            "miner",
            "lumberjack",
            "farmer",
            "fisher",
            "sailor",
            "hostler",
            "worker",
        ],
    ),
    (
        "outdoors",
        "People who are outdoors a lot",
        &[
            "farmer",
            "fisher",
            "sailor",
            "hostler",
            "lumberjack",
            "hunter",
            "traveller",
            "courier",
            "forsworn",
            "bandit",
        ],
    ),
    // They work in a house, for guests or for a family.
    (
        "indoors",
        "People who work in houses",
        &[
            "cook",
            "innkeeper",
            "servant",
            "merchant",
            "healer",
            "bard",
            "jester",
            "teacher",
        ],
    ),
    (
        "well-off",
        "People who are well off",
        &["jarl", "steward", "noble", "ruler", "rich"],
    ),
    (
        "learned",
        "Learned people",
        &["mage", "scholar", "priest", "healer", "thalmor", "warlock"],
    ),
    (
        "sneaky",
        "People who sneak",
        &["thief", "assassin", "stealth"],
    ),
    (
        "outlaws",
        "Outlaws",
        &[
            "bandit", "thief", "assassin", "forsworn", "warlock", "vampire",
        ],
    ),
    (
        "needy",
        "People who have little",
        &["beggar", "prisoner", "poor"],
    ),
];

/// Somebody who is not like other people, and how to see it.
pub struct Being {
    pub id: &'static str,
    pub name: &'static str,
    /// The whole name of somebody.
    names: &'static [&'static str],
    words: &'static [&'static str],
    factions: &'static [&'static str],
    races: &'static [&'static str],
    classes: &'static [&'static str],
    /// In lower case. Those of their race count too.
    keyword: &'static str,
}

const NOT_LIKE_OTHERS: Being = Being {
    id: "",
    name: "",
    names: &[],
    words: &[],
    factions: &[],
    races: &[],
    classes: &[],
    keyword: "",
};

/// The first that fits counts. Vampires are not here, because they live and dress like people.
pub const BEINGS: [Being; 7] = [
    Being {
        id: "god",
        name: "Gods and their voices",
        names: &[
            "azura",
            "boethiah",
            "clavicus vile",
            "hermaeus mora",
            "hircine",
            "malacath",
            "mehrunes dagon",
            "mephala",
            "meridia",
            "molag bal",
            "namira",
            "nocturnal",
            "peryite",
            "sanguine",
            "sheogorath",
            "vaermina",
            "night mother",
            "tsun",
        ],
        ..NOT_LIKE_OTHERS
    },
    Being {
        id: "ghost",
        name: "Ghosts and souls",
        words: &["ghost", "spirit", "lost soul", "nightingale sentinel"],
        factions: &[
            "*Ghost*Faction",
            "MQ304LostSoulFaction",
            "MQ304SovngardeHeroFaction",
            "MQAncientHeroFaction",
            "SoulCairn*Faction",
        ],
        keyword: "actortypeghost",
        ..NOT_LIKE_OTHERS
    },
    Being {
        id: "afflicted",
        name: "Afflicted",
        words: &["afflicted"],
        factions: &["DA13AfflictedFaction"],
        races: &["*AfflictedRace*"],
        ..NOT_LIKE_OTHERS
    },
    Being {
        id: "dremora",
        name: "Dremora",
        words: &["dremora"],
        races: &["*DremoraRace*"],
        ..NOT_LIKE_OTHERS
    },
    Being {
        id: "hagraven",
        name: "Hagravens",
        words: &["hagraven"],
        races: &["*HagravenRace*"],
        classes: &["EncClassHagraven"],
        ..NOT_LIKE_OTHERS
    },
    Being {
        id: "werewolf",
        name: "Werewolves and werebears",
        words: &["werewolf", "werebear"],
        // Not the Companions: nobody sees it of them.
        factions: &["*WerewolvesFaction", "*WerebearFaction"],
        races: &["*WerewolfBeastRace*", "*WerebearBeastRace*"],
        classes: &["EncClassWerewolf", "EncClassWerebear"],
        ..NOT_LIKE_OTHERS
    },
    Being {
        id: "undead",
        name: "Undead",
        words: &["draugr", "zombie", "skeleton"],
        races: &["*Draugr*", "*Skeleton*"],
        ..NOT_LIKE_OTHERS
    },
];

pub const ROLES: [(&str, &str); 3] = [
    ("follower", "Followers"),
    ("leader", "Leaders"),
    ("family", "Families of rulers"),
];
/// Words in the name or the EditorID of those who lead others.
const LEADING: [&str; 10] = [
    "boss",
    "captain",
    "chief",
    "chieftain",
    "commander",
    "harbinger",
    "leader",
    "legate",
    "officer",
    "warlord",
];
/// Heads of a guild or a place of whom no faction says it, by their EditorIDs.
const HEADS: [&str; 11] = [
    "Arngeir",
    "Astrid",
    "Delphine",
    "DLC1Harkon",
    "DLC1Isran",
    "DLC2Bujold",
    "DLC2RRLlerilMorvayn",
    "DLC2SVFanariStrongVoice",
    "Elenwen",
    "MercerFrey",
    "SavosAren",
];
/// What two people can be to each other in a family.
const FAMILY: [&str; 6] = [
    "Spouse",
    "Siblings",
    "Cousins",
    "*ParentChild",
    "*AuntUncle",
    "*Grand*",
];

/// What the packages of somebody say, which are their day in the game. All words have to be in the
/// name of one of them.
const ROUTINE: [(&str, &[&str]); 19] = [
    ("lumberjack", &["mill"]),
    ("lumberjack", &["sawmill"]),
    ("lumberjack", &["lumber"]),
    ("miner", &["smelter"]),
    ("miner", &["mine", "work"]),
    ("miner", &["mine", "sandbox"]),
    ("fisher", &["fishing"]),
    ("fisher", &["fishery"]),
    ("sailor", &["work", "docks"]),
    ("sailor", &["works", "dock"]),
    ("farmer", &["farm", "work"]),
    ("smith", &["forge"]),
    ("smith", &["blacksmith", "work"]),
    ("cook", &["cook"]),
    ("servant", &["kitchen"]),
    ("servant", &["sweep"]),
    ("servant", &["clean"]),
    ("servant", &["firewood"]),
    ("servant", &["work", "treasury"]),
];
/// The same for what most do who live or are in such a place.
const AT_PLACE: [(&str, &str); 4] = [
    ("miner", "LocTypeMine"),
    ("farmer", "LocTypeFarm"),
    ("lumberjack", "LocTypeLumberMill"),
    ("servant", "LocTypeCastle"),
];
/// Families that are rich in the whole game. Who works for them has another name behind it.
const GREAT_FAMILIES: [&str; 6] = [
    "battle born",
    "black briar",
    "cruel sea",
    "shatter shield",
    "silver blood",
    "snow shod",
];

/// Where somebody is at home, by the name of the town in `groups::TOWNS`, and its hold as a place.
const HOMES: [(&str, &str, &str); 10] = [
    ("whiterun", "Whiterun", "WhiterunHoldLocation"),
    ("solitude", "Solitude", "HaafingarHoldLocation"),
    ("windhelm", "Windhelm", "EastmarchHoldLocation"),
    ("markarth", "Markarth", "ReachHoldLocation"),
    ("riften", "Riften", "RiftHoldLocation"),
    ("falkreath", "Falkreath", "FalkreathHoldLocation"),
    ("morthal", "Morthal", "HjaalmarchHoldLocation"),
    ("dawnstar", "Dawnstar", "PaleHoldLocation"),
    ("winterhold", "Winterhold", "WinterholdHoldLocation"),
    ("raven-rock", "Raven Rock", "DLC2RavenRockLocation"),
];
const COLD: [&str; 2] = ["cold", "In the snow"];
/// The factions of the towns and holds in the snow, and the places.
const IN_SNOW: [&str; 15] = [
    "CollegeofWinterholdFaction",
    "CrimeFactionEastmarch",
    "CrimeFactionPale",
    "CrimeFactionWinterhold",
    "DLC2SkaalVillageCitizenFaction",
    "GuardFactionDawnstar",
    "GuardFactionWindhelm",
    "TownDawnstarFaction",
    "TownWindhelmFaction",
    "TownWinterholdFaction",
    "DLC2SkaalVillageLocation",
    "DLC2ThirskMeadHallLocation",
    "PaleHoldLocation",
    "WindhelmLocation",
    "WinterholdHoldLocation",
];

/// Names with a word of some work in them that say nothing about it.
const NO_WORK: [&str; 6] = [
    "vampire s thrall",
    "dragon priest",
    "guard dog",
    "general store",
    "general goods",
    "general merchandise",
];

/// Of this nobody hears, but rules can name it.
const COMMON: &str = "common";
pub const STANDING: [(&str, &str); 4] = [
    ("ruler", "Rulers"),
    ("rich", "Rich people"),
    (COMMON, "Common people"),
    ("poor", "Poor people"),
];
const RULERS: [&str; 1] = ["jarl"];
const RICH: [&str; 2] = ["steward", "noble"];
const POOR: [&str; 2] = ["beggar", "prisoner"];
/// A soldier or a guard with one of these in the name, or in one of these factions, leads others.
const RANKS: [&str; 5] = ["general", "legate", "commander", "captain", "officer"];
const LEADERS: [&str; 4] = [
    "CompanionsHarbingerFaction",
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
const PEACEFUL: [&str; 6] = [
    "hard-workers",
    "indoors",
    "well-off",
    "scholar",
    "courier",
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
    let starts = |name: &[u8], part: &[u8]| {
        let start = name.get(..part.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(part))
    };
    let (mut rest, mut parts) = (name.as_bytes(), one.split('*').map(str::as_bytes));
    let first = parts.next().unwrap_or_default();
    if !starts(rest, first) {
        return false;
    }
    rest = &rest[first.len()..];
    let Some(last) = parts.next_back() else {
        return rest.is_empty();
    };
    for part in parts {
        let Some(at) = (0..=rest.len()).find(|at| starts(&rest[*at..], part)) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    let end = rest.len().checked_sub(last.len());
    end.is_some_and(|at| starts(&rest[at..], last))
}

fn is_any(name: &str, all: &[&str]) -> bool {
    all.iter().any(|one| is(name, one))
}

/// The words of all work, the longest ones first, with its place in `WORK`.
static PHRASES: LazyLock<Vec<(Vec<&str>, usize)>> = LazyLock::new(|| {
    let phrases = WORK.iter().enumerate();
    let phrases = phrases.flat_map(|(at, work)| work.words.iter().map(move |one| (*one, at)));
    let phrases = phrases.chain(NO_WORK.map(|one| (one, usize::MAX)));
    let mut phrases: Vec<(Vec<_>, _)> = phrases
        .map(|(one, at)| (one.split(' ').collect(), at))
        .collect();
    phrases.sort_by_key(|(one, _)| std::cmp::Reverse(one.len()));
    phrases
});

/// The kinds of work that the words of a name say. In "Treasure Hunter" that is not the hunter.
fn work_in(name: &str) -> Vec<usize> {
    let mut all = words(name);
    let mut found = Vec::new();
    for (one, at) in &*PHRASES {
        while let Some(start) = all.windows(one.len()).position(|some| some == one) {
            all.splice(start..start + one.len(), [String::new()]);
            found.push(*at);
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
    let mut signs = common_of(all);
    // The jarl has the same relation to them.
    if !signs.contains_key(&0) {
        signs.extend(at_court(game, person));
    }
    let best = signs.values().map(|(sure, _)| *sure).max();
    let mut work: Vec<_> = signs.into_iter().collect();
    work.retain(|(_, (sure, _))| Some(*sure) == best);
    work.sort_by_key(|(at, _)| *at);
    let work = work.into_iter().map(|(at, (_, why))| Tag {
        id: WORK[at].id,
        why,
    });
    let mut work: Vec<_> = work.collect();
    if best == Some(Hint) {
        for tag in &mut work {
            tag.why = probably(&tag.why);
        }
    }
    let being = being(game, person);
    if work.is_empty() && being.is_none() {
        work.extend(guess(game, person));
    }
    let chosen = said.and_then(|said| said.work.as_deref());
    if let Some(chosen) = chosen {
        let known = WORK.iter().filter(|work| work.id == chosen);
        work = known.map(|work| by_you(work.id)).collect();
    }

    let role = role(game, person, &work);
    let standing = standing(game, person, (&work, &role), said);
    Tags {
        being,
        role,
        place: place(game, person),
        origin: origin(game, person),
        fights: fights(game, person, &work),
        old: old(game, person),
        standing,
        work,
    }
}

/// The start of the reason if there is only a hint.
fn probably(why: &str) -> String {
    format!("probably: {why}")
}

/// What somebody may do of whom nothing says it: by the family, the day, the place and the clothes.
fn guess(game: &Game, person: &Person) -> Option<Tag> {
    let npc = person.npc;
    let name = |id: &Id| game.other(*id).map(|one| &*one.editor_id);
    let wears_armor = || {
        // Of fur, as all of the Skaal have it.
        let is_skaal = |outfit: &&Outfit| is(&outfit.editor_id, "DLC2Skaal*");
        let outfit = outfit(game, person).filter(|one| !is_skaal(one))?;
        let mut pieces = on_body(game, outfit).peekable();
        pieces.peek()?;
        pieces
            .all(|piece| piece.weight < 2)
            .then_some(&outfit.editor_id)
    };
    let by_court = || {
        // The war can make a housecarl or a jarl of them.
        let mut later = npc.later_factions.iter().filter_map(name);
        let (id, why) = later.find_map(|name| match name {
            "JobHousecarlFaction" => Some(("housecarl", name)),
            "JobJarlFaction" => Some(("noble", name)),
            _ => None,
        })?;
        Some((id, format!("can be in the faction \"{why}\" later")))
    };
    let by_relation = || {
        game.relations(npc.id).find_map(|(other, kind)| {
            let rules = is_ruler(game, other);
            // The war can make a jarl of them, so they have somebody who fights for them too.
            let mut later = other.later_factions.iter().filter_map(name);
            let is_great = rules || later.any(|name| name == "JobJarlFaction");
            let (id, what) = match kind {
                "BossEmployee" if is_great && wears_armor().is_some() => {
                    ("housecarl", "the fighter")
                }
                _ if rules && is_any(kind, &FAMILY) => ("noble", "of the family"),
                _ => return None,
            };
            Some((id, format!("is {what} of \"{}\"", other.name)))
        })
    };
    let by_family = || Some(("noble", great_family(person)?));
    let by_routine = || {
        let all = npc.packages.iter().filter_map(name);
        let all: Vec<_> = all.map(|name| (words(name), name)).collect();
        ROUTINE.iter().find_map(|(id, needs)| {
            let fits = |words: &[String]| needs.iter().all(|one| words.iter().any(|w| w == one));
            let (_, name) = all.iter().find(|(words, _)| fits(words))?;
            Some((*id, format!("has the routine \"{name}\"")))
        })
    };
    let by_skill = || {
        let all = person.factions.first()?.factions.iter().filter_map(name);
        let fights = [
            "JobTrainer*Handed*",
            "JobTrainer*Armor*",
            "CaravanGuard",
            "ArenaFaction",
        ];
        let name = { all }.find(|name| is_any(name, &fights))?;
        Some(("mercenary", format!("is in the faction \"{name}\"")))
    };
    let by_place = || {
        let all = game.places(npc.id);
        AT_PLACE.iter().find_map(|(id, keyword)| {
            let place = all.first()?;
            let mut keywords = place.keywords.iter().filter_map(name);
            let why = || format!("is at \"{}\"", place.editor_id);
            keywords.any(|one| one == *keyword).then(|| (*id, why()))
        })
    };
    let by_armor = || {
        let class = name(&person.stats.first()?.class?)?;
        let fights = is_any(
            class,
            &["Combat*", "EncClass*", "Guard*", "Trainer*", "DLC*"],
        );
        let why = format!("wears \"{}\"", wears_armor()?);
        let id = if class == "CombatThief" {
            "thief"
        } else {
            "mercenary"
        };
        fights.then_some((id, why))
    };
    let by_follower = || {
        let why = "can follow you and fight for you".to_owned();
        (person.can_follow() == Some(true)).then_some(("mercenary", why))
    };
    let by_boss = || {
        let mut all = game.relations(npc.id);
        let (other, _) = all.find(|(_, kind)| *kind == "BossEmployee")?;
        Some(("worker", format!("works with \"{}\"", other.name)))
    };
    let by_work = || {
        let mut all = npc.packages.iter().filter_map(name);
        let works = |name: &&str| words(name).iter().any(|word| word == "work");
        let name = all.find(works)?;
        Some(("worker", format!("has the routine \"{name}\"")))
    };
    let by_shop = || {
        let mut all = person.factions.first()?.factions.iter().filter_map(name);
        let name = all.find(|name| is(name, "Services*"))?;
        Some(("merchant", format!("is in the faction \"{name}\"")))
    };
    let is_vampire = person.is_called("vampire") == Some(true);
    let by_keyword = || is_vampire.then(|| ("vampire", "has the keyword of vampires".to_owned()));
    let (id, why) = by_keyword()
        .or_else(by_relation)
        .or_else(by_family)
        .or_else(by_routine)
        .or_else(by_court)
        .or_else(by_shop)
        .or_else(by_skill)
        .or_else(by_place)
        .or_else(by_work)
        .or_else(by_armor)
        .or_else(by_follower)
        .or_else(by_boss)?;
    let why = probably(&why);
    Some(Tag { id, why })
}

fn great_family(person: &Person) -> Option<String> {
    let name = words(person.name()).join(" ");
    let is_one = GREAT_FAMILIES.iter().any(|family| name.ends_with(family));
    is_one.then(|| format!("is called \"{}\"", person.name()))
}

/// If they live in the snow.
pub fn is_cold(game: &Game, person: &Person) -> bool {
    place(game, person).iter().any(|tag| tag.id == COLD[0])
}

fn place(game: &Game, person: &Person) -> Vec<Tag> {
    let factions = common(&person.factions, |npc| {
        let all = npc.factions.iter().filter_map(|id| game.other(*id));
        let all = all.flat_map(|faction| {
            let why = format!("is in the faction \"{}\"", faction.editor_id);
            let homes = HOMES.iter().enumerate().filter(|(_, home)| {
                let mut towns = TOWNS.iter().filter(|(town, _)| *town == home.1);
                towns.any(|(_, all)| is_any(&faction.editor_id, all))
            });
            let snow = is_any(&faction.editor_id, &IN_SNOW).then_some(HOMES.len());
            let all = homes.map(|(at, _)| at).chain(snow);
            all.map(move |at| (at, Certain, why.clone()))
                .collect::<Vec<_>>()
        });
        all.collect()
    });
    let mut places = Signs::new();
    for place in game.places(person.npc.id) {
        let name = &*place.editor_id;
        let why = format!("is at \"{name}\"");
        let home = HOMES.iter().position(|home| home.2 == name);
        let snow = IN_SNOW.contains(&name).then_some(HOMES.len());
        for at in home.into_iter().chain(snow) {
            places.insert(at, (Likely, why.clone()));
        }
    }
    // The faction of a town says more than a place where somebody is for a while.
    let has_home = factions.keys().any(|at| *at < HOMES.len());
    if has_home {
        places.clear();
    }
    let mut all: Vec<_> = common_of([factions, places]).into_iter().collect();
    all.sort_by_key(|(at, _)| *at);
    let id = |at: usize| HOMES.get(at).map_or(COLD[0], |home| home.0);
    let all = all.into_iter();
    all.map(|(at, (_, why))| Tag { id: id(at), why }).collect()
}

/// The steward or the housecarl of a ruler, by what both are to each other.
fn at_court(game: &Game, person: &Person) -> Option<(usize, (Sign, String))> {
    let mut all = game.relations(person.npc.id);
    let (id, ruler) = all.find_map(|(other, kind)| {
        let id = match kind {
            "JarlHousecarl" => "housecarl",
            "JarlSteward" => "steward",
            _ => return None,
        };
        is_ruler(game, other).then_some((id, other))
    })?;
    let at = WORK.iter().position(|work| work.id == id)?;
    Some((at, (Certain, format!("is the {id} of \"{}\"", ruler.name))))
}

const BY_YOU: &str = "is what you chose";
fn by_you(id: &'static str) -> Tag {
    let why = BY_YOU.to_owned();
    Tag { id, why }
}

/// If this record is nobody at all, but something that the game or its makers needed: for a test, for
/// a voice, or for a thing that has to look at somebody.
pub fn is_nobody(game: &Game, person: &Person) -> bool {
    let npc = person.npc;
    let is_test = |name: &str| {
        let mut words = words(name).into_iter();
        words.any(|word| ["test", "dummy"].contains(&&*word))
    };
    let has_nothing = || {
        let all = [&npc.factions, &npc.later_factions, &npc.packages];
        let all = all.into_iter().chain([&npc.carries]);
        { all }.all(Vec::is_empty)
            && npc.class.is_some()
            && npc.outfit.or(npc.template).or(npc.voice).is_none()
            && game.places(npc.id).is_empty()
            && work_in(&npc.name).is_empty()
            && being(game, person).is_none()
    };
    is_test(&npc.editor_id)
        || is_test(&npc.name)
        || person
            .races(game)
            .iter()
            .any(|race| race.editor_id == "InvisibleRace")
        || has_nothing()
}

fn being(game: &Game, person: &Person) -> Option<Tag> {
    let signs = |npcs: &[&Npc], test: &dyn Fn(&Npc, &Being) -> Option<String>| {
        common(npcs, |npc| {
            let all = BEINGS.iter().enumerate();
            let all = all.filter_map(|(at, being)| Some((at, Certain, test(npc, being)?)));
            all.collect()
        })
    };
    let named = |id: Option<Id>| id.and_then(|id| game.other(id)).map(|one| &*one.editor_id);
    let all = [
        signs(&person.base, &|npc, being| {
            let name = words(&npc.name).join(" ");
            let name = name.strip_prefix("voice of ").unwrap_or(&name);
            let has = |one: &&str| format!(" {name} ").contains(&format!(" {one} "));
            let fits = being.names.contains(&name) || being.words.iter().any(has);
            fits.then(|| format!("is called \"{}\"", npc.name))
        }),
        signs(&person.factions, &|npc, being| {
            let mut all = npc.factions.iter().filter_map(|id| named(Some(*id)));
            let name = all.find(|name| is_any(name, being.factions))?;
            Some(format!("is in the faction \"{name}\""))
        }),
        signs(&person.traits, &|npc, being| {
            let race = &game.race(npc.race?)?.editor_id;
            is_any(race, being.races).then(|| format!("has the race \"{race}\""))
        }),
        signs(&person.stats, &|npc, being| {
            let class = named(npc.class).filter(|name| is_any(name, being.classes))?;
            Some(format!("has the class \"{class}\""))
        }),
        signs(&[person.npc], &|_, being| {
            let has = |keyword: &str| person.is_called(keyword) == Some(true);
            let fits = !being.keyword.is_empty() && has(being.keyword);
            fits.then(|| format!("has the keyword of {}", being.name.to_lowercase()))
        }),
    ];
    let (at, (_, why)) = common_of(all).into_iter().min_by_key(|(at, _)| *at)?;
    let id = BEINGS[at].id;
    Some(Tag { id, why })
}

/// If this one is a jarl or the like.
fn is_ruler(game: &Game, npc: &Npc) -> bool {
    let outfit = npc.outfit.and_then(|id| game.outfit(id));
    let wears = outfit.is_some_and(|one| is_any(&one.editor_id, WORK[0].uniforms));
    wears || has_job(game, npc, WORK[0].jobs)
}

/// If this one has this job now.
fn has_job(game: &Game, npc: &Npc, jobs: &[&str]) -> bool {
    let later = later_factions(game, npc);
    let mut all = npc.factions.iter().chain(&later);
    all.any(|id| {
        let name = game.other(*id).map(|faction| &*faction.editor_id);
        name.is_some_and(|name| is_any(name, jobs))
    })
}

fn role(game: &Game, person: &Person, work: &[Tag]) -> Vec<Tag> {
    let follower = || {
        let can = person.can_follow() == Some(true);
        can.then(|| "is in the faction of those who can follow you".to_owned())
    };
    let leader = || {
        let jarl = work.iter().find(|tag| RULERS.contains(&tag.id));
        let npc = person.npc;
        let is_head = || HEADS.contains(&&*npc.editor_id);
        let by_name = |name: &str| {
            let words = words(name);
            let is_master = words.len() > 1 && words[0] == "master";
            is_master || words.iter().any(|word| LEADING.contains(&&**word))
        };
        let name = person.name();
        jarl.map(because_of)
            .or_else(|| is_head().then(|| "is the head of their people".to_owned()))
            .or_else(|| leads_by_faction(game, person))
            .or_else(|| has_rank(person, work))
            .or_else(|| by_name(name).then(|| format!("is called \"{name}\"")))
            .or_else(|| {
                let id = &npc.editor_id;
                by_name(id).then(|| format!("has the EditorID \"{id}\""))
            })
    };
    let family = || {
        let is_ruler = work.iter().any(|tag| RULERS.contains(&tag.id));
        let ruler = family_with(game, person, &|npc| self::is_ruler(game, npc));
        let ruler = ruler.filter(|_| !is_ruler)?;
        Some(format!("is of the family of \"{}\"", ruler.name))
    };
    let all = [
        ("follower", follower()),
        ("leader", leader()),
        ("family", family()),
    ];
    let all = all.into_iter();
    all.filter_map(|(id, why)| Some(Tag { id, why: why? }))
        .collect()
}

/// A ruler of whom this is true in the family of this person.
fn family_with<'a>(
    game: &'a Game,
    person: &Person,
    test: &dyn Fn(&Npc) -> bool,
) -> Option<&'a Npc> {
    let mut all = game.relations(person.npc.id);
    let fits = |npc| is_ruler(game, npc) && test(npc);
    let found = all.find(|(npc, kind)| is_any(kind, &FAMILY) && fits(npc));
    Some(found?.0)
}

/// If they are a soldier or a guard.
fn is_armed(work: &[Tag]) -> bool {
    let mut work = work.iter();
    work.any(|tag| ["soldier", "guard"].contains(&tag.id))
}

fn has_rank(person: &Person, work: &[Tag]) -> Option<String> {
    let name = person.name();
    let has_rank = words(name).iter().any(|word| RANKS.contains(&&**word));
    (has_rank && is_armed(work)).then(|| format!("is called \"{name}\""))
}

fn leads_by_faction(game: &Game, person: &Person) -> Option<String> {
    let first = person.factions.first()?;
    let all = first.factions.iter().chain(&first.later_factions);
    let mut all = all.filter_map(|id| Some(&*game.other(*id)?.editor_id));
    let name = all.find(|name| is_any(name, &LEADERS))?;
    Some(format!("is in the faction \"{name}\""))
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

fn standing(
    game: &Game,
    person: &Person,
    (work, role): (&[Tag], &[Tag]),
    said: Option<&Said>,
) -> Tag {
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
        let by_faction = || leads_by_faction(game, person).filter(|_| is_armed(work));
        let why = by_faction().or_else(|| has_rank(person, work))?;
        Some(Tag { id: "rich", why })
    };
    let by_family = || {
        let family = role.iter().find(|tag| tag.id == "family")?;
        // The families of orc chiefs work like all others.
        family_with(game, person, &|npc| {
            !has_job(game, npc, &["JobOrcChiefFaction"])
        })?;
        let why = family.why.clone();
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
    let by_name = || {
        let why = great_family(person)?;
        Some(Tag { id: "rich", why })
    };
    let by_misery = || {
        let mut factions = person.factions.first()?.factions.iter();
        let faction = factions.find_map(|id| {
            let name = &*game.other(*id)?.editor_id;
            is(name, "RiftenRatway*").then(|| format!("is in the faction \"{name}\""))
        });
        let place = || {
            let mut all = game.places(person.npc.id).into_iter();
            let place = all.find(|one| is_any(&one.editor_id, &["*Ratway*", "*Warrens*"]))?;
            Some(format!("is at \"{}\"", place.editor_id))
        };
        let id = &person.npc.editor_id;
        let is_refugee = || words(id).iter().any(|word| word == "refugee");
        let why = faction
            .or_else(place)
            .or_else(|| is_refugee().then(|| format!("has the EditorID \"{id}\"")))?;
        Some(Tag { id: "poor", why })
    };
    let found = by_work.or_else(by_rank).or_else(by_family);
    let found = found.or_else(by_name).or_else(by_clothes);
    let found = found.or_else(by_misery);
    found.unwrap_or_else(|| Tag {
        id: COMMON,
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
    let is_peaceful = |tag: &&Tag| PEACEFUL.iter().any(|one| means(one, tag.id));
    let peaceful = work.first().filter(is_peaceful);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_work_is_in_a_group_and_all_names_are_known() {
        for work in &WORK {
            let is_in = SETS.iter().any(|set| set.2.contains(&work.id));
            assert!(is_in, "{} is in no group of `SETS`", work.id);
        }
        for tag in SETS.iter().flat_map(|set| set.2).chain(&PEACEFUL) {
            assert!(is_one(tag), "{tag}");
        }
        // One ID can only be of one kind.
        let all = serde_json::to_value(names()).unwrap();
        let kinds = all.as_object().unwrap().iter();
        for (kind, names) in kinds {
            for name in names.as_array().unwrap() {
                assert_eq!(kind_of(name[0].as_str().unwrap()), Some(&**kind), "{name}");
            }
        }
    }

    #[test]
    fn a_star_stands_for_anything() {
        for (name, one) in [
            ("JobJarlFaction", "jobjarlfaction"),
            ("ShipsCrewFaction", "Ships*Faction"),
            ("MyRoyalRobes", "*Royal*"),
            ("Ships", "Ships*"),
            ("Miner", "*Miner"),
        ] {
            assert!(is(name, one), "{name} {one}");
        }
        for (name, one) in [
            ("JobJarl", "JobJarlFaction"),
            ("JobJarlFactions", "JobJarlFaction"),
            ("ShipFaction", "Ships*Faction"),
            ("aba", "ab*ba"),
        ] {
            assert!(!is(name, one), "{name} {one}");
        }
    }
}
