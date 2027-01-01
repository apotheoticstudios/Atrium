//! What the program knows about people, on a made-up game.
#[path = "../../plugins/tests/made_up/mod.rs"]
mod made_up;

use made_up::*;
use serde_json::{Value, json};
use std::fs;
use std::process::Command;

const NORD: u32 = 0x13746;
const CHILD: u32 = 0x2C65B;
const PEOPLE: u32 = 0x800;
const COOK: u32 = 0x810;
const INNKEEPERS: u32 = 0x811;
const SELLERS: u32 = 0x812;
const JARLS: u32 = 0x813;
const RULING: u32 = 0x814;
const CHEF_OUTFIT: u32 = 0x820;
const BARKEEP_OUTFIT: u32 = 0x821;
const RAGS: u32 = 0x822;
const FARMER: u32 = 0x830;
const SNEAK: u32 = 0x831;

fn member(faction: u32, rank: i8) -> Vec<u8> {
    let data = [&faction.to_le_bytes()[..], &rank.to_le_bytes(), &[0; 3]].concat();
    field("SNAM", &data)
}

fn world() -> Made {
    let adult = [race_data(false, 1.0), link("KWDA", PEOPLE)];
    Made::new(MASTER, &[])
        .record("KYWD", PEOPLE, "ActorTypeNPC", &[])
        .record("RACE", NORD, "NordRace", &adult)
        .record("RACE", 0x850, "MyOrcRace", &adult)
        .race(CHILD, "SmallRace", true)
        .record("FACT", COOK, "ServicesMarkarthCastleCook", &[])
        .record("FACT", INNKEEPERS, "JobInnkeeperFaction", &[])
        .record("FACT", SELLERS, "JobMerchantFaction", &[])
        .record("FACT", JARLS, "JobJarlFaction", &[])
        .record("FACT", RULING, "GovRuling", &[])
        .record("OTFT", CHEF_OUTFIT, "ChefOutfit", &[])
        .record("OTFT", BARKEEP_OUTFIT, "BarkeepClothes01", &[])
        .record("OTFT", RAGS, "FarmClothesOutfit01", &[])
        .record("CLAS", FARMER, "Farmer", &[])
        .record("CLAS", SNEAK, "CombatThief", &[])
        .record("VTYP", 0x840, "MaleOldGrumpy", &[])
}

/// The program on this world. `command` is `choices`, or `why` with a name.
fn run(test: &str, world: Made, command: &str, name: Option<&str>) -> Result<Value, String> {
    let folder = Folder::new(&format!("tags-{test}"));
    folder.plugins(&[("Skyrim.esm", world.bytes())]);
    ask(&folder, command, name)
}

fn ask(folder: &Folder, command: &str, name: Option<&str>) -> Result<Value, String> {
    let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-clothing"));
    program.arg(command).arg(folder.data()).arg(folder.list());
    let output = program.args(name).output().unwrap();
    match output.status.success() {
        true => Ok(serde_json::from_slice(&output.stdout).unwrap()),
        false => Err(String::from_utf8(output.stderr).unwrap()),
    }
}

/// The tags of everybody, like "Bob: cook nord".
fn tags(test: &str, world: Made) -> Vec<String> {
    tags_in(&run(test, world, "choices", None).unwrap())
}

fn tags_in(choices: &Value) -> Vec<String> {
    let all = choices["npcs"].as_array().unwrap().iter().map(|npc| {
        let tags = npc["tags"].as_array().unwrap().iter();
        let tags: Vec<_> = tags.map(|tag| tag.as_str().unwrap()).collect();
        format!("{}: {}", npc["editor_id"].as_str().unwrap(), tags.join(" "))
    });
    all.collect()
}

#[test]
fn each_strong_sign_says_the_work() {
    let world = world()
        .npc(0x900, "ByFaction", NORD, &[member(COOK, 0)])
        // The game has many in the faction of their job with a rank below zero.
        .npc(0x901, "ByLaterFaction", NORD, &[member(INNKEEPERS, -1)])
        .npc(0x902, "ByName", NORD, &[text("FULL", "Griefstricken Chef")])
        .npc(0x903, "ByOutfit", NORD, &[link("DOFT", CHEF_OUTFIT)])
        .npc(
            0x904,
            "ByClass",
            NORD,
            &[link("CNAM", FARMER), link("DOFT", RAGS)],
        )
        .npc(0x905, "MyModCourier01", NORD, &[])
        .npc(0x906, "Nothing", 0x850, &[link("DOFT", RAGS)]);
    assert_eq!(
        tags("signs", world),
        [
            "ByClass: farmer nord peaceful",
            "ByFaction: cook nord peaceful",
            "ByLaterFaction: innkeeper nord peaceful",
            "ByOutfit: cook nord peaceful",
            "ByName: cook nord peaceful",
            "MyModCourier01: courier nord peaceful",
            "Nothing: orc",
        ]
    );
}

#[test]
fn a_strong_sign_wins_over_weak_ones() {
    let world = world()
        // A cook who sells something, in the clothes of an innkeeper, with the class of a farmer.
        .npc(
            0x900,
            "Anton",
            NORD,
            &[
                member(COOK, 0),
                member(SELLERS, 0),
                link("DOFT", BARKEEP_OUTFIT),
                link("CNAM", FARMER),
            ],
        )
        // Two jobs that are as sure.
        .npc(
            0x901,
            "Both",
            NORD,
            &[member(INNKEEPERS, 0), member(COOK, 0)],
        )
        // The war can make her a Jarl, and he is one.
        .npc(
            0x902,
            "Later",
            NORD,
            &[member(JARLS, -1), link("DOFT", BARKEEP_OUTFIT)],
        )
        .npc(
            0x903,
            "Now",
            NORD,
            &[member(JARLS, -1), member(RULING, 0), link("VTCK", 0x840)],
        );
    assert_eq!(
        tags("strong", world),
        [
            "Anton: cook nord peaceful",
            "Both: cook innkeeper nord peaceful",
            "Later: innkeeper nord peaceful",
            "Now: jarl leader ruler nord peaceful old",
        ]
    );
}

/// People with these clothes, this class and this faction, by their EditorIDs. In the game all of
/// these misled once.
#[test]
fn a_sign_that_others_have_too_says_nothing_alone() {
    const PIECES: u32 = 0xA00;
    let all: &[(&str, &str, &str, &str, &str)] = &[
        // Sells something, but makes staves, in the robes of a lord.
        (
            "Lord",
            "",
            "TrainerOfMine",
            "MyOutfit",
            "DLC2StaffMakerFaction",
        ),
        // The shaman of a village, and a soldier with the class of the Forsworn.
        ("Healing", "", "EncClassForswornShaman", "", ""),
        ("Old hero", "", "EncClassForsworn", "", ""),
        // A traveller in the robes of a monk, a real one, and one who has the class.
        ("Liar", "", "CombatWarrior1H", "MonkOutfit", ""),
        ("Psijic", "", "CombatSorcerer", "PsijicMonkOutfit", ""),
        ("Preacher", "", "Priest", "MonkOutfit", ""),
        (
            "Spy",
            "",
            "CombatMageElemental",
            "ThalmorOutfit01",
            "MGThalmorFaction",
        ),
        ("Daughter", "", "EncClassVampire", "RoyalOutfit", ""),
        ("Waitress", "", "EncClassVampire", "", ""),
        // Farmers who fight with magic.
        (
            "Farmhelp",
            "",
            "CombatMageElemental",
            "FarmClothesOutfit04",
            "ChillfurrowFarmFaction",
        ),
        ("Plain", "", "CombatSorcerer", "FarmClothesOutfit04", ""),
        // Commanders by the name, the faction and the clothes, and a name alone.
        ("Tull", "General Tull", "Soldier1", "", ""),
        ("Rikk", "", "Soldier1", "", "CWFieldCOFaction"),
        ("Galm", "", "Soldier1", "SonsOfSkyrimCommanderOutfit", ""),
        ("Private", "", "Soldier1", "", ""),
        ("Trader", "General Store Trader", "", "", ""),
    ];
    let mut world = clothes(
        world(),
        PIECES,
        NORD,
        &[
            ("DLC2TelvaniRobes", 0x4, 2, 0),
            ("ArmorRoyalRed", 0x4, 0, 2000),
        ],
    );
    for (at, (name, called, class, outfit, faction)) in (0..).zip(all) {
        let id = 0xB00 + at * 4;
        let on_body = match *outfit {
            "MyOutfit" => vec![link("INAM", PIECES)],
            "RoyalOutfit" => vec![link("INAM", PIECES + 2)],
            _ => Vec::new(),
        };
        let mut more = vec![
            link("CNAM", id + 1),
            link("DOFT", id + 2),
            member(id + 3, 0),
        ];
        more.extend((!called.is_empty()).then(|| text("FULL", called)));
        more.extend((*name == "Lord").then(|| member(SELLERS, 0)));
        world = world
            .record("CLAS", id + 1, class, &[])
            .record("OTFT", id + 2, outfit, &on_body)
            .record("FACT", id + 3, faction, &[])
            .npc(id, name, NORD, &more);
    }
    let mut found = tags("misled", world);
    let place = |one: &String| {
        let name = one.split(':').next().unwrap();
        all.iter().position(|(own, ..)| *own == name)
    };
    found.sort_by_key(place);
    assert_eq!(
        found,
        [
            "Lord: mage rich nord magic",
            "Healing: mage nord magic",
            "Old hero: nord",
            "Liar: nord",
            "Psijic: priest nord magic",
            "Preacher: priest nord",
            "Spy: thalmor nord magic",
            "Daughter: vampire rich nord light",
            "Waitress: servant nord peaceful",
            "Farmhelp: farmer nord peaceful",
            "Plain: nord magic",
            "Tull: soldier leader rich nord",
            "Rikk: soldier leader rich nord",
            "Galm: soldier rich nord",
            "Private: soldier nord",
            "Trader: merchant nord peaceful",
        ]
    );
}

#[test]
fn only_whole_words_of_a_name_count() {
    let named = |name| [text("FULL", name)];
    let world = world()
        .npc(0x900, "A", NORD, &named("Cookeson"))
        .npc(0x901, "B", NORD, &named("Treasure Hunter"))
        .npc(0x902, "C", NORD, &named("Vampire's Thrall"))
        .npc(0x903, "D", NORD, &named("Lord Smith"))
        .npc(
            0x904,
            "E",
            NORD,
            &[text("FULL", "Zed"), link("CNAM", SNEAK), link("DOFT", RAGS)],
        );
    assert_eq!(
        tags("words", world),
        [
            "A: nord",
            "D: smith noble rich nord peaceful",
            "B: mercenary nord",
            "C: nord",
            "E: nord stealth",
        ]
    );
}

#[test]
fn says_why_and_nothing_about_children() {
    let world = || {
        let named = [text("FULL", "Ann"), link("DOFT", CHEF_OUTFIT)];
        world()
            .npc(0x900, "Ann", NORD, &named)
            .npc(0x901, "Tim", CHILD, &named)
            .npc(0x902, "DBUrchin", NORD, &named)
    };
    let all = run("why", world(), "why", Some("Ann")).unwrap();
    assert_eq!(all.as_array().unwrap().len(), 1, "{all}");
    let work = &all[0]["tags"]["work"][0];
    assert_eq!(work["id"], "cook");
    assert_eq!(work["why"], "wears \"ChefOutfit\"");
    for name in ["Tim", "DBUrchin"] {
        assert!(run("why-not", world(), "why", Some(name)).is_err());
    }
    assert_eq!(tags("adults", world()), ["Ann: cook nord peaceful"]);
}

/// A relation between two people, with the number of its kind.
fn relation(one: u32, other: u32, kind: u32) -> Vec<u8> {
    let ids = [one, other, 0, kind].map(u32::to_le_bytes);
    field("DATA", &ids.concat())
}

#[test]
fn knows_who_is_not_like_other_people_and_who_leads() {
    let named = |name| [text("FULL", name), link("DOFT", RAGS)];
    let world = world()
        .record(
            "RACE",
            0x851,
            "DremoraRace",
            &[race_data(false, 1.0), link("KWDA", PEOPLE)],
        )
        .record(
            "RACE",
            0x852,
            "InvisibleRace",
            &[race_data(false, 1.0), link("KWDA", PEOPLE)],
        )
        .record("KYWD", 0x853, "ActorTypeGhost", &[])
        .record("FACT", 0x854, "FolkWerewolvesFaction", &[])
        .record("FACT", 0x5C84D, "PotentialFollowerFaction", &[])
        .record("FACT", 0x856, "CompanionsHarbingerFaction", &[])
        .record("ASTP", 0x857, "ParentChild", &[])
        .record("ASTP", 0x858, "BossEmployee", &[])
        .npc(0x900, "Heard", NORD, &named("Voice of Azura"))
        .npc(0x901, "Pious", NORD, &named("Azura Hill"))
        .npc(
            0x902,
            "Shade",
            NORD,
            &[link("KWDA", 0x853), member(COOK, 0)],
        )
        .npc(0x903, "Demon", 0x851, &named("Kyn"))
        .npc(0x904, "Howler", NORD, &[member(0x854, 0)])
        .npc(0x905, "Friend", NORD, &[member(0x5C84D, -1)])
        .npc(0x906, "Kod", NORD, &[member(0x856, 0)])
        .npc(0x907, "Ruler", NORD, &[member(JARLS, 0)])
        .npc(0x908, "Heir", NORD, &[link("DOFT", RAGS)])
        .npc(0x909, "Clerk", NORD, &[link("DOFT", RAGS)])
        .npc(0x90A, "Trader", NORD, &named("General Store Trader"))
        // These are nobody.
        .npc(0x90B, "Ghost Axe", 0x852, &named("Axe"))
        .npc(0x90C, "TestReadingDude", NORD, &named("Bob"))
        .npc(
            0x90D,
            "MyPlanter",
            NORD,
            &[text("FULL", "Planter"), link("CNAM", FARMER)],
        )
        // The relations, also with a child, whom nobody hears of.
        .npc(0x90E, "Tim", CHILD, &named("Tim"))
        .record("RELA", 0x910, "", &[relation(0x907, 0x908, 0x857)])
        .record("RELA", 0x911, "", &[relation(0x907, 0x909, 0x858)])
        .record("RELA", 0x912, "", &[relation(0x907, 0x90E, 0x857)]);
    let mut found = tags("beings", world);
    found.sort();
    assert_eq!(
        found,
        [
            "Clerk: worker nord peaceful",
            "Demon: dremora",
            "Friend: mercenary follower nord",
            "Heard: god nord",
            "Heir: noble family rich nord peaceful",
            "Howler: werewolf nord",
            "Kod: leader nord",
            "Pious: nord",
            "Ruler: jarl leader ruler nord peaceful",
            "Shade: ghost cook nord peaceful",
            "Trader: merchant nord peaceful",
        ]
    );
}

#[test]
fn guesses_only_if_nothing_else_says_it() {
    const ARMOR: u32 = 0x880;
    let rags = || link("DOFT", RAGS);
    let routine = |id| link("PKID", id);
    let world = clothes(world(), ARMOR, NORD, &[("Plates", 0x4, 1, 0)])
        .record("OTFT", 0x870, "Armored", &[link("INAM", ARMOR)])
        .record("CLAS", 0x871, "CombatWarrior1H", &[])
        .record("PACK", 0x872, "TownBobWorkMillPackage8x12", &[])
        .record("PACK", 0x873, "TownBobVisitInn", &[])
        .record("PACK", 0x874, "TownBobWork8x12", &[])
        .record("FACT", 0x875, "CrimeFactionWhiterun", &[])
        .record("FACT", 0x876, "TownWindhelmFaction", &[])
        .record("KYWD", 0x877, "LocTypeFarm", &[])
        .record("LCTN", 0x878, "PaleHoldLocation", &[])
        .record(
            "LCTN",
            0x879,
            "SomeFarm",
            &[
                link("PNAM", 0x878),
                link("KWDA", 0x877),
                field("LCUN", &[0x905, 0, 0x879].map(u32::to_le_bytes).concat()),
            ],
        )
        .npc(
            0x900,
            "Mill",
            NORD,
            &[rags(), routine(0x873), routine(0x872)],
        )
        .npc(0x901, "Work", NORD, &[rags(), routine(0x874)])
        .npc(0x902, "Inn", NORD, &[rags(), routine(0x873)])
        .npc(0x903, "Cook", NORD, &[member(COOK, 0), routine(0x872)])
        .npc(
            0x904,
            "Fighter",
            NORD,
            &[link("DOFT", 0x870), link("CNAM", 0x871), member(0x876, 0)],
        )
        .npc(0x905, "Hand", NORD, &[rags()])
        .npc(
            0x906,
            "Jon",
            NORD,
            &[text("FULL", "Jon Battle-Born"), rags(), member(0x875, 0)],
        )
        .npc(
            0x907,
            "Hired",
            NORD,
            &[text("FULL", "Battle-Born Helper"), rags()],
        )
        .npc(0x908, "DLC1RefugeeAnn", NORD, &[rags()])
        .npc(0x909, "Plain", NORD, &[rags(), link("CNAM", FARMER)]);
    let folder = Folder::new("tags-guess");
    folder.plugins(&[("Skyrim.esm", world.bytes())]);
    let why = |name: &str| {
        let all = ask(&folder, "why", Some(name)).unwrap();
        all[0]["tags"]["work"][0]["why"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(
        why("Mill"),
        "probably: has the routine \"TownBobWorkMillPackage8x12\""
    );
    assert_eq!(why("Plain"), "probably: has the class \"Farmer\"");
    assert_eq!(
        why("Cook"),
        "is in the faction \"ServicesMarkarthCastleCook\""
    );
    let choices = ask(&folder, "choices", None).unwrap();
    let mut found = tags_in(&choices);
    found.sort();
    assert_eq!(
        found,
        [
            "Cook: cook nord peaceful",
            "DLC1RefugeeAnn: poor nord",
            "Fighter: mercenary windhelm cold nord heavy",
            "Hand: farmer dawnstar cold nord peaceful",
            "Hired: nord",
            "Inn: nord",
            "Jon: noble rich whiterun nord peaceful",
            "Mill: lumberjack nord peaceful",
            "Plain: farmer nord peaceful",
            "Work: worker nord peaceful",
        ]
    );
}

#[test]
fn several_tags_together_mean_one_of_each_kind() {
    let world = || {
        let cook = [member(COOK, 0), link("DOFT", RAGS)];
        let keeper = [member(INNKEEPERS, 0), link("DOFT", RAGS)];
        let ghost = [text("FULL", "Ghost"), member(COOK, 0), link("DOFT", RAGS)];
        let coat = [link("BOD2", 0x4), link("MODL", 0x860)];
        let for_both = [link("RNAM", NORD), link("MODL", 0x850)];
        world()
            .record("ARMA", 0x860, "ForBoth", &for_both)
            .record("ARMO", 0x861, "Coat", &coat)
            .record("OTFT", 0x862, "New", &[link("INAM", 0x861)])
            .npc(0x900, "NordCook", NORD, &cook)
            .npc(0x901, "OrcCook", 0x850, &cook)
            .npc(0x902, "NordKeeper", NORD, &keeper)
            .npc(0x903, "NordNobody", NORD, &[link("DOFT", RAGS)])
            .npc(0x904, "GhostCook", NORD, &ghost)
    };
    let fits = |test: &str, tags: Value| {
        let rule = json!({"name": "A", "who": {"tags": tags}, "outfits": ["New"]});
        dressed(test, world(), &json!({"rules": [rule]}))
    };
    let (who, _) = fits("one", json!(["cook"]));
    assert_eq!(who, ["NordCook", "OrcCook", "GhostCook"]);
    let (who, _) = fits("two", json!(["cook", "nord"]));
    assert_eq!(who, ["NordCook", "GhostCook"]);
    let (who, _) = fits("same-kind", json!(["cook", "innkeeper", "nord"]));
    assert_eq!(who, ["NordCook", "NordKeeper", "GhostCook"]);
    // One that is not there fits nobody, whatever else there is.
    let (who, problems) = fits("unknown", json!(["cook", "wizrd"]));
    assert_eq!(who, [""; 0]);
    assert!(
        problems[0].contains("There is no tag with the name wizrd"),
        "{problems:?}"
    );
}

/// The plan for these rules.
fn plan(test: &str, world: Made, rules: &Value) -> Value {
    let folder = Folder::new(&format!("tags-{test}"));
    folder.plugins(&[("Skyrim.esm", world.bytes())]);
    planned(&folder, rules)
}

fn planned(folder: &Folder, rules: &Value) -> Value {
    let path = folder.0.join("rules.json");
    fs::write(&path, rules.to_string()).unwrap();
    let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-clothing"));
    program.arg("plan").arg(folder.data()).arg(folder.list());
    let output = program.arg(path).output().unwrap();
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{error}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn texts(all: &Value, text: impl Fn(&Value) -> String) -> Vec<String> {
    all.as_array().unwrap().iter().map(text).collect()
}

/// Who gets new clothes by these rules, and what is wrong with them.
fn dressed(test: &str, world: Made, rules: &Value) -> (Vec<String>, Vec<String>) {
    let plan = plan(test, world, rules);
    let name = |npc: &Value| npc["editor_id"].as_str().unwrap().to_owned();
    let problem = |one: &Value| one.as_str().unwrap().to_owned();
    (
        texts(&plan["npcs"], name),
        texts(&plan["problems"], problem),
    )
}

#[test]
fn a_rule_can_be_for_a_tag_and_the_user_knows_better() {
    let world = || {
        let cook = [member(COOK, 0), link("DOFT", RAGS)];
        world()
            .record("ARMA", 0x860, "ForNords", &[link("RNAM", NORD)])
            .record(
                "ARMO",
                0x861,
                "Coat",
                &[link("BOD2", 0x4), link("MODL", 0x860)],
            )
            .record("OTFT", 0x862, "New", &[link("INAM", 0x861)])
            .npc(0x900, "Anton", NORD, &cook)
            .npc(0x901, "Bob", NORD, &[link("DOFT", RAGS)])
    };
    let rules = |tag: &str, tags: Value| {
        let rule = json!({"name": "R", "who": {"tags": [tag]}, "outfits": ["New"]});
        json!({"rules": [rule], "people": {"tags": tags}})
    };
    let who = |test, tag, tags| dressed(test, world(), &rules(tag, tags)).0;
    assert_eq!(who("rule", "cook", json!({})), ["Anton"]);
    let said = json!({
        "0x900~Skyrim.esm": {"work": "none"},
        "0x901~Skyrim.esm": {"work": "cook", "standing": "rich"},
        "0x999~Gone.esp": {"work": "cook"},
    });
    assert_eq!(who("said", "cook", said.clone()), ["Bob"]);
    assert_eq!(who("said-rich", "rich", said.clone()), ["Bob"]);

    // The list of everybody, and why somebody is what they are, know it too.
    let folder = Folder::new("tags-said-to-all");
    folder.plugins(&[("Skyrim.esm", world().bytes())]);
    let file = folder.0.join("tags.json");
    fs::write(&file, said.to_string()).unwrap();
    let ask = |command: &str, name: Option<&str>| -> Value {
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-clothing"));
        program.arg(command).arg(folder.data()).arg(folder.list());
        let output = program.args(name).arg("--tags").arg(&file).output();
        serde_json::from_slice(&output.unwrap().stdout).unwrap()
    };
    let tags = texts(&ask("choices", None)["npcs"], |npc| npc["tags"].to_string());
    let [anton, bob] = [r#"["nord"]"#, r#"["cook","rich","nord","peaceful"]"#];
    assert_eq!(tags, [anton, bob]);
    let why = &ask("why", Some("Bob"))[0];
    assert_eq!(why["tags"]["work"][0]["why"], "is what you chose");
    assert_eq!(why["tags"]["fights"]["why"], "has the work that you chose");
    let names = why["all_tags"]["work"].as_array().unwrap();
    assert!(names.contains(&json!(["cook", "Cooks"])));
    let (who, problems) = dressed("no-tag", world(), &rules("chef", json!({})));
    assert_eq!(who, [""; 0]);
    let text = "Rule \"R\": There is no tag with the name chef.";
    assert!(problems.iter().any(|one| one == text), "{problems:?}");
}

const ARMOR: u32 = 0x870;
const SIMPLE_NOW: u32 = 0x871;
const ARMED_NOW: u32 = 0x872;

/// Clothes: EditorID, slots, 0 and 1 for armor and 2 for cloth, and how well it protects.
type Wear = (&'static str, u32, u32, u32);

fn clothes(mut mod_: Made, first: u32, race: u32, all: &[Wear]) -> Made {
    for ((name, slots, weight, rating), at) in all.iter().zip(0..) {
        let id = first + at * 2;
        let worn = field("BOD2", &[*slots, *weight].map(u32::to_le_bytes).concat());
        let data = field("DATA", &[5u32, 0].map(u32::to_le_bytes).concat());
        let rating = field("DNAM", &rating.to_le_bytes());
        let mesh = [link("RNAM", race), text("MOD2", &format!("{name}.nif"))];
        mod_ = mod_.record("ARMA", id + 1, "", &mesh).record(
            "ARMO",
            id,
            name,
            &[text("FULL", name), worn, data, rating, link("MODL", id + 1)],
        );
    }
    mod_
}

/// People of each kind, in simple clothes or armor of the game.
fn town() -> Made {
    let mut world = clothes(
        world()
            .record("FACT", 0x815, "JobBlacksmithFaction", &[])
            .record("FACT", 0x816, "JobCourtWizardFaction", &[])
            .record("FACT", 0x817, "BanditFaction", &[])
            .record("FACT", 0x818, "JobHousecarlFaction", &[]),
        ARMOR,
        NORD,
        &[("Smock", 0x4, 2, 0), ("Mail", 0x4, 1, 2500)],
    );
    for (id, piece) in [(SIMPLE_NOW, ARMOR), (ARMED_NOW, ARMOR + 2)] {
        world = world.record("OTFT", id + 0x10, "", &[link("INAM", piece)]);
    }
    let (simple, armed) = (SIMPLE_NOW + 0x10, ARMED_NOW + 0x10);
    for (at, (name, wears, faction)) in [
        ("Anton", simple, Some(COOK)),
        ("Smith", simple, Some(0x815)),
        ("Bob", simple, None),
        ("Wizard", simple, Some(0x816)),
        ("Bandit1", armed, Some(0x817)),
        ("Bandit2", armed, Some(0x817)),
        ("BanditChief", armed, Some(0x817)),
        ("Carl", armed, Some(0x818)),
    ]
    .into_iter()
    .enumerate()
    {
        let faction = faction.map_or(Vec::new(), |id| member(id, 0));
        world = world.npc(
            0x900 + at as u32,
            name,
            NORD,
            &[link("DOFT", wears), faction],
        );
    }
    world
}

/// Who gets which pieces of this mod, like "Anton: ChefTunic".
fn given(test: &str, wears: &[Wear], rules: Value) -> (Vec<String>, Value) {
    let own = 0x0100_0800;
    let new = clothes(Made::new(0, &["Skyrim.esm"]), own, NORD, wears);
    let folder = Folder::new(&format!("suits-{test}"));
    folder.plugins(&[("Skyrim.esm", town().bytes()), ("New.esp", new.bytes())]);
    let plan = planned(&folder, &rules);
    let all = texts(&plan["npcs"], |npc| {
        let look = &plan["looks"][npc["gets"]["id"].as_str().unwrap()];
        let pieces = texts(look, |piece| piece["name"].as_str().unwrap().to_owned());
        format!(
            "{}: {}",
            npc["editor_id"].as_str().unwrap(),
            pieces.join(" ")
        )
    });
    (all, plan)
}

fn for_all(mods: &str, kinds: &[&str]) -> Value {
    json!({"rules": [{"name": "All", "who": {}, "mods": [mods], "kinds": kinds}]})
}

#[test]
fn clothes_of_a_work_are_only_for_those_who_have_it() {
    let chef: [Wear; 1] = [("ChefTunic", 0x4, 2, 0)];
    let all = for_all("*", &[]);
    let (who, plan) = given("must", &chef, all.clone());
    assert_eq!(who, ["Anton: ChefTunic"]);
    // All others keep their own, and the plan says it once.
    let why = "nothing in your mods suits them";
    let keep = plan["not"].as_array().unwrap().iter();
    let keep: Vec<_> = keep.filter(|one| one["why"] == why).collect();
    assert_eq!(keep.len(), 3, "{keep:?}");
    let told = "Some people keep their clothes, because nothing in your mods suits them. People \
                with that: 3.";
    let problems = plan["problems"].as_array().unwrap();
    assert_eq!(problems.iter().filter(|one| **one == told).count(), 1);
    // The same if somebody asks for a whole type, in a rule or with a slider.
    assert_eq!(given("type", &chef, for_all("*", &["simple"])).0, who);
    let slider = json!({"rules": [], "general": {"men": {"simple": 100}}});
    assert_eq!(given("slider", &chef, slider).0, who);
    let others = json!({"rules": [], "general": {"others": true}});
    let (by_itself, plan) = given("others", &chef, others);
    assert_eq!(by_itself, who);
    let mut keep = plan["not"].as_array().unwrap().iter();
    let bob = keep.find(|one| one["name"] == "Bob").unwrap();
    assert_eq!(bob["why"], why);
    // With clothes for everybody, a cook still looks like one.
    let more: [Wear; 2] = [chef[0], ("BrownTunic", 0x4, 2, 0)];
    assert_eq!(
        given("more", &more, all).0,
        [
            "Anton: ChefTunic",
            "Smith: BrownTunic",
            "Bob: BrownTunic",
            "Wizard: BrownTunic"
        ]
    );
}

#[test]
fn whoever_asks_for_exactly_these_clothes_gets_them() {
    let chef: [Wear; 2] = [("ChefTunic", 0x4, 2, 0), ("BrownTunic", 0x4, 2, 0)];
    let chefs =
        |(who, _): (Vec<String>, Value)| who.iter().filter(|one| one.contains("ChefTunic")).count();
    assert_eq!(
        chefs(given("style", &chef, for_all("*", &["simple/cook"]))),
        8
    );
    // An older rule for the tavern, when that was one style.
    assert_eq!(
        chefs(given("older", &chef, for_all("*", &["simple/tavern"]))),
        8
    );
    let named = json!({"rules": [{"name": "A", "who": {}, "outfits": ["0x800~New.esp"]}]});
    assert_eq!(chefs(given("named", &chef, named)), 8);
    let slider = json!({"rules": [], "general": {"men": {"simple/cook": 50}}});
    let (who, _) = given("half", &chef, slider);
    assert!(who.len() == 4 && who[0].starts_with("Anton"), "{who:?}");
    // A mod that is chosen by its name and has nothing else is for all of them.
    assert_eq!(chefs(given("mod", &chef[..1], for_all("New.esp", &[]))), 4);
    assert_eq!(chefs(given("mod-more", &chef, for_all("New.esp", &[]))), 1);
}

/// A slider can ask for more than there is, and then it says for whom nothing is made.
#[test]
fn a_slider_that_cannot_be_reached_says_for_whom() {
    let robes: [Wear; 2] = [("MageRobes", 0x4, 2, 0), ("Mage Robes Blue", 0x4, 2, 0)];
    let ask = |test, share: u32| {
        let general = json!({"men": {"robes": share}, "women": {}, "others": false});
        let (got, plan) = given(test, &robes, json!({"general": general, "rules": []}));
        (got.len(), plan["general"]["men"].clone())
    };
    let (got, men) = ask("too-much", 100);
    assert_eq!((got, &men["types"]["robes"]), (1, &json!(1)));
    let who = json!({
        "bandits": 3, "cooks": 1, "housecarls": 1, "people without a job": 1, "smiths": 1,
    });
    let now = json!({"heavy": 4, "simple": 3});
    assert_eq!(men["short"], json!({"robes": {"who": who, "now": now}}));
    // One of eight is there.
    let (got, men) = ask("enough", 12);
    assert_eq!((got, &men["short"]), (1, &Value::Null));
}

#[test]
fn no_smith_wears_the_boots_of_a_mage() {
    let boots: [Wear; 2] = [("MageBoots", 0x80, 0, 500), ("BrownTunic", 0x4, 2, 0)];
    let (who, plan) = given("mage", &boots, for_all("*", &["simple", "light"]));
    assert_eq!(who.len(), 8);
    assert!(!plan["looks"].to_string().contains("MageBoots"), "{who:?}");
    let robe: [Wear; 1] = [("MageTunic", 0x4, 2, 0)];
    let (who, _) = given("wizard", &robe, for_all("*", &["robes"]));
    assert_eq!(who, ["Wizard: MageTunic"]);
}

#[test]
fn strong_armor_is_for_those_who_lead() {
    // The user says that it is heavy armor, and it still looks like that.
    let armor: [Wear; 1] = [("DragonplateCuirass", 0x4, 1, 2000)];
    let mut rules = for_all("*", &[]);
    rules["clothes"] = json!({"New.esp": "heavy"});
    let (who, _) = given("strong", &armor, rules);
    let lead = ["BanditChief", "Carl"].map(|name| format!("{name}: DragonplateCuirass"));
    assert_eq!(who, lead);
    let (who, _) = given("asked", &armor, for_all("*", &["strong"]));
    assert_eq!(who.len(), 8);
}

#[test]
fn nobody_gets_invisible_things() {
    // Mods give them the name of real ones.
    let own = 0x0100_0800;
    let new = clothes(
        Made::new(0, &["Skyrim.esm"]),
        own,
        NORD,
        &[("BrownTunic", 0x4, 2, 0)],
    );
    let new = new.record(
        "OTFT",
        0x0100_0900,
        "MyInvisibleOutfit",
        &[link("INAM", own)],
    );
    let folder = Folder::new("suits-invisible");
    folder.plugins(&[("Skyrim.esm", town().bytes()), ("New.esp", new.bytes())]);
    let plan = planned(&folder, &for_all("*", &[]));
    assert!(!plan.to_string().contains("MyInvisibleOutfit"));
    let hidden: [Wear; 1] = [("DummyTunic", 0x4, 2, 0)];
    assert_eq!(given("dummy", &hidden, for_all("*", &[])).0, [""; 0]);
}

/// A mod that has a mesh of its own for women, and for men the one of the game.
#[test]
fn men_get_nothing_that_is_made_for_women() {
    let her = |made: Made, id, name, slots: u32, men: &str| {
        let worn = field("BOD2", &[slots, 2].map(u32::to_le_bytes).concat());
        let meshes = [
            link("RNAM", NORD),
            text("MOD2", men),
            text("MOD3", "her.nif"),
        ];
        made.record("ARMA", id + 0x100, "", &meshes).record(
            "ARMO",
            id,
            name,
            &[text("FULL", name), worn, link("MODL", id + 0x100)],
        )
    };
    let world = |body, boots| {
        let ann = [
            base(1, 0),
            link("RNAM", NORD),
            link("DOFT", SIMPLE_NOW + 0x10),
        ];
        let game = town().record("NPC_", 0x980, "Ann", &ann);
        let mod_ = Made::new(0, &["Skyrim.esm"]);
        let mod_ = her(mod_, 0x0100_0800, "BrownTunic", 0x4, body);
        let mod_ = her(mod_, 0x0100_0801, "BrownBoots", 0x80, boots);
        let items = [0x0100_0800_u32, 0x0100_0801].map(u32::to_le_bytes);
        let items = [field("INAM", &items.concat())];
        (game, mod_.record("OTFT", 0x0100_0A00, "BrownSet", &items))
    };
    let folder = |test: &str, (game, mod_): (Made, Made)| {
        let folder = Folder::new(&format!("suits-{test}"));
        folder.plugins(&[("Skyrim.esm", game.bytes()), ("New.esp", mod_.bytes())]);
        folder
    };
    let who = |folder: &Folder, rules: &Value| {
        texts(&planned(folder, rules)["npcs"], |npc| {
            npc["editor_id"].as_str().unwrap().to_owned()
        })
    };
    let hers = folder("hers", world("Smock.nif", "Smock.nif"));
    let pieces = ["0x800~New.esp", "0x801~New.esp"];
    let uniform =
        json!({"name": "U", "who": {}, "mods": ["*"], "kinds": ["simple"], "uniform": true});
    for rules in [
        json!({"rules": [], "general": {"others": true}}),
        json!({"rules": [], "general": {"men": {"simple": 100}, "women": {"simple": 100}}}),
        for_all("*", &[]),
        for_all("*", &["simple"]),
        for_all("New.esp", &["simple"]),
        json!({"rules": [uniform]}),
        // Also for who picks exactly this, as with clothes that have nothing for men.
        json!({"rules": [{"name": "A", "who": {}, "outfits": ["BrownSet"]}]}),
        json!({"rules": [{"name": "A", "who": {}, "combine": pieces}]}),
        json!({"rules": [{"name": "A", "who": {}, "pieces": pieces}]}),
    ] {
        assert_eq!(who(&hers, &rules), ["Ann"], "{rules}");
    }
    let only_women = |folder: &Folder| {
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-clothing"));
        program.arg("choices").arg(folder.data()).arg(folder.list());
        let choices: Value = serde_json::from_slice(&program.output().unwrap().stdout).unwrap();
        let mods = choices["mods"].as_array().unwrap().iter();
        mods.map(|one| one["only_women"] == true)
            .collect::<Vec<_>>()
    };
    assert_eq!(only_women(&hers), [false, true]);

    // With a body for men, the boots of the game are fine.
    let both = folder("both", world("his.nif", "Smock.nif"));
    let named = json!({"rules": [{"name": "A", "who": {}, "outfits": ["BrownSet"]}]});
    assert_eq!(who(&both, &named).len(), 9);
    assert_eq!(only_women(&both), [false, false]);
}

/// Bob and others, with the work and the standing that the user says.
fn with_work(all: &[(&str, &str, Option<&str>)], rules: Value) -> (Made, Value) {
    let (mut world, mut rules, mut said) = (town(), rules, json!({}));
    for ((name, work, standing), id) in all.iter().zip(0x980..) {
        world = world.npc(id, name, NORD, &[link("DOFT", SIMPLE_NOW + 0x10)]);
        said[format!("{id:#X}~Skyrim.esm").replace("0X", "0x")] =
            json!({"work": work, "standing": standing});
    }
    rules["people"] = json!({"tags": said});
    (world, rules)
}

/// Who of those with such a name gets which pieces of this mod.
fn of_work(test: &str, wears: &[Wear], all: &[(&str, &str, Option<&str>)], rules: Value) -> String {
    let (world, rules) = with_work(all, rules);
    let new = clothes(Made::new(0, &["Skyrim.esm"]), 0x0100_0800, NORD, wears);
    let folder = Folder::new(&format!("suits-{test}"));
    folder.plugins(&[("Skyrim.esm", world.bytes()), ("New.esp", new.bytes())]);
    let plan = planned(&folder, &rules);
    let found = texts(&plan["npcs"], |npc| {
        let look = &plan["looks"][npc["gets"]["id"].as_str().unwrap()];
        let pieces = texts(look, |piece| piece["name"].as_str().unwrap().to_owned());
        format!(
            "{} {}",
            npc["editor_id"].as_str().unwrap(),
            pieces.join(" ")
        )
    });
    let is_one = |one: &&String| {
        all.iter()
            .any(|(name, ..)| one.starts_with(&format!("{name} ")))
    };
    found
        .iter()
        .filter(is_one)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ")
}

#[test]
fn nobody_with_hard_work_wears_fine_clothes() {
    let all = [
        ("Farmer", "farmer", None),
        ("Miner", "miner", None),
        ("Servant", "servant", None),
        ("Beggar", "beggar", Some("poor")),
        ("Captive", "prisoner", Some("poor")),
        ("Guard", "guard", None),
        ("Refugee", "none", Some("poor")),
        ("Idle", "none", None),
        ("Seller", "merchant", None),
        ("Host", "innkeeper", None),
        ("Singer", "bard", None),
        ("Lord", "noble", None),
        ("Owner", "farmer", Some("rich")),
    ];
    let suited = ["Idle", "Seller", "Host", "Singer", "Lord", "Owner"];
    let wears = |name: &str| suited.map(|who| format!("{who} {name}")).join(", ");
    let skimpy: [Wear; 1] = [("SkimpyFineTunic", 0x4, 2, 0)];
    let fine: [Wear; 1] = [("FineTunic", 0x4, 2, 0)];
    // The share is a wish: whom it does not suit keeps what they have.
    let share = |kind: &str| json!({"rules": [], "general": {"men": {kind: 100}}});
    let got = of_work("fine-skimpy", &skimpy, &all, share("skimpy"));
    assert_eq!(got, wears("SkimpyFineTunic"));
    let got = of_work("fine-share", &fine, &all, share("fine"));
    assert_eq!(got, wears("FineTunic"));
    let got = of_work("fine-mixed", &skimpy, &all, for_all("*", &["skimpy"]));
    assert_eq!(got, wears("SkimpyFineTunic"));
    // Whoever wants fine clothes for these people says so.
    let got = of_work("fine-asked", &fine, &all, for_all("*", &["fine"]));
    assert_eq!(got.matches("FineTunic").count(), all.len());
}

#[test]
fn clothes_of_the_own_work_come_before_the_shares() {
    let wears: [Wear; 3] = [
        ("SkimpyFineTunic", 0x4, 2, 0),
        ("SkimpyTunic", 0x4, 2, 0),
        ("ChefTunic", 0x4, 2, 0),
    ];
    let all = [("Chef", "cook", None), ("Seller", "merchant", None)];
    let general =
        |others| json!({"rules": [], "general": {"men": {"skimpy": 100}, "others": others}});
    let got = of_work("work-first", &wears, &all, general(true));
    assert_eq!(got, "Chef ChefTunic, Seller SkimpyTunic");
    // Without new clothes for the others, they keep those of the game.
    let got = of_work("work-keeps", &wears, &all, general(false));
    assert_eq!(got, "Seller SkimpyTunic");
    // With skimpy ones for the same work, the share is right.
    let both = [wears[1], ("SkimpyChefTunic", 0x4, 2, 0), wears[2]];
    let got = of_work("work-both", &both, &all, general(true));
    assert_eq!(got, "Chef SkimpyChefTunic, Seller SkimpyTunic");
}

#[test]
fn each_type_says_whom_it_is_for() {
    let choices = run("for", town(), "choices", None).unwrap();
    let styles = choices["types"]["styles"].as_array().unwrap();
    let of = |id: &str| styles.iter().find(|style| style["id"] == id).unwrap();
    assert_eq!(of("cook")["for"], "Only for cooks");
    assert_eq!(of("cook")["in"], "tavern");
    assert_eq!(
        of("tavern")["for"],
        "Mostly for innkeepers, servants and waitresses"
    );
    assert_eq!(of("royal")["for"], "Mostly for Jarls and rulers");
    assert_eq!(of("elven")["for"], Value::Null);
}
