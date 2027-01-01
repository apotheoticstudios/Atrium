//! Groups of people that everybody knows, by the factions of the game. The tool for looks may use
//! this too, so it only needs the reader.
use atrium_plugins::{Game, Id};

/// Both sides of the war.
pub const ARMIES: &str = "Soldiers";
pub const SELLERS: &str = "Shopkeepers, innkeepers and bards";

/// The more special ones first, because the first rule that fits counts. A star stands for
/// anything, so that new towns of mods belong to it as well.
pub const GROUPS: [(&str, &[&str]); 19] = [
    (
        "Jarls and stewards",
        &["JobJarlFaction", "JobStewardFaction", "JobOrcChiefFaction"],
    ),
    (
        "Housecarls",
        &["JobHousecarlFaction", "PlayerHousecarlFaction"],
    ),
    (
        "Mages",
        &["JobCourtWizardFaction", "CollegeofWinterholdFaction"],
    ),
    (
        "Priests",
        &[
            "JobPriestFaction",
            "VigilantOfStendarrFaction",
            "WhiterunTempleofKynarethFaction",
            "SolitudeTempleoftheDivinesFaction",
            "MarkarthTempleofDibellaFaction",
            "RiftenTempleofMaraFaction",
            "WindhelmTempleFaction",
            "DLC2RRTempleFaction",
        ],
    ),
    (
        "Guards",
        // The Companions and all orcs in strongholds are in `IsGuardFaction` too.
        &[
            "GuardDialogueFaction",
            "JobGuardCaptainFaction",
            "DLC2RavenRockGuardFaction",
        ],
    ),
    (ARMIES, &["CWImperialFaction", "CWSonsFaction"]),
    (
        "Thalmor",
        // The last two are for those at the College and in Northwatch Keep.
        &[
            "ThalmorFaction",
            "MGThalmorFaction",
            "MS09NorthwatchFaction",
        ],
    ),
    ("Companions", &["CompanionsFaction"]),
    ("Thieves Guild", &["ThievesGuildFaction"]),
    ("Dark Brotherhood", &["DarkBrotherhoodFaction"]),
    (
        "Vampire hunters and Silver Hand",
        &[
            "DLC1DawnguardFaction",
            "DLC1HunterFaction",
            "SilverHandFaction",
        ],
    ),
    ("Vampires", &["VampireFaction", "DLC1VampireFaction"]),
    (
        "Warlocks and necromancers",
        &["WarlockFaction", "NecromancerFaction"],
    ),
    ("Forsworn", &["ForswornFaction"]),
    ("Bandits", &["BanditFaction"]),
    ("Beggars", &["FavorJobsBeggarsFaction"]),
    (
        SELLERS,
        &[
            "JobMerchantFaction",
            "JobInnkeeperFaction",
            "JobBardFaction",
            "SolitudeBardsCollegeFaction",
            "JobBlacksmithFaction",
            "JobApothecaryFaction",
            "JobFletcherFaction",
            "JobJewelerFaction",
            "JobTailorFaction",
            "JobStreetVendorFaction",
        ],
    ),
    (
        "Farmers and workers",
        &[
            "JobFarmerFaction",
            "JobMinerFaction",
            "JobLumberjackFaction",
            "JobHostlerFaction",
        ],
    ),
    (
        "Townspeople",
        &[
            "Town*Faction",
            "DLC2SkaalVillageCitizenFaction",
            "DLC2CrimeRavenRockFaction",
        ],
    ),
];

/// Towns and all that belongs to them, by the factions of the town and of its hold.
pub const TOWNS: [(&str, &[&str]); 10] = [
    ("Whiterun", &["TownWhiterunFaction", "CrimeFactionWhiterun"]),
    (
        "Solitude",
        &["TownSolitudeFaction", "CrimeFactionHaafingar"],
    ),
    (
        "Windhelm",
        &["TownWindhelmFaction", "CrimeFactionEastmarch"],
    ),
    ("Markarth", &["TownMarkarthFaction", "CrimeFactionReach"]),
    ("Riften", &["TownRiftenFaction", "CrimeFactionRift"]),
    (
        "Falkreath",
        &["TownFalkreathFaction", "CrimeFactionFalkreath"],
    ),
    ("Morthal", &["TownMorthalFaction", "CrimeFactionHjaalmarch"]),
    ("Dawnstar", &["TownDawnstarFaction", "CrimeFactionPale"]),
    (
        "Winterhold",
        &["TownWinterholdFaction", "CrimeFactionWinterhold"],
    ),
    ("Raven Rock", &["DLC2CrimeRavenRockFaction"]),
];
/// Whom a town is about. The work of all others says more than where they live.
pub const OF_A_TOWN: [&str; 3] = [SELLERS, "Farmers and workers", "Townspeople"];

pub fn is_town(name: &str) -> bool {
    TOWNS
        .iter()
        .any(|(town, _)| town.eq_ignore_ascii_case(name))
}

/// The factions of a group or a town that are in this game. `None` if there is no such one.
pub fn factions(game: &Game, group: &str) -> Option<Vec<Id>> {
    let same = |(name, _): &&(&str, _)| name.eq_ignore_ascii_case(group);
    let (_, names) = GROUPS.iter().chain(&TOWNS).find(same)?;
    let names: Vec<_> = names.iter().map(|name| name.to_lowercase()).collect();
    let is_one = |name: &str| {
        names.iter().any(|one| match one.split_once('*') {
            // Prisoners wear what prisoners wear.
            Some((start, end)) => {
                name.starts_with(start) && name.ends_with(end) && !name.contains("prisoner")
            }
            None => name == one,
        })
    };
    let all = game.factions();
    let mut all: Vec<_> = all
        .filter(|faction| is_one(&faction.editor_id.to_lowercase()))
        .map(|faction| faction.id)
        .collect();
    all.sort();
    Some(all)
}
