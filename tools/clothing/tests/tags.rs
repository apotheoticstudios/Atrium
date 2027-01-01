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
    let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-clothing"));
    program.arg(command).arg(folder.data()).arg(folder.list());
    let output = program.args(name).output().unwrap();
    match output.status.success() {
        true => Ok(serde_json::from_slice(&output.stdout).unwrap()),
        false => Err(String::from_utf8(output.stderr).unwrap()),
    }
}

/// The tags of everybody, like "Bob: cook common nord".
fn tags(test: &str, world: Made) -> Vec<String> {
    let choices = run(test, world, "choices", None).unwrap();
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
        .npc(0x904, "ByClass", NORD, &[link("CNAM", FARMER)])
        .npc(0x905, "MyModCourier01", NORD, &[])
        .npc(0x906, "Nothing", 0x850, &[link("DOFT", RAGS)]);
    assert_eq!(
        tags("signs", world),
        [
            "ByClass: farmer common nord peaceful",
            "ByFaction: cook common nord peaceful",
            "ByLaterFaction: innkeeper common nord peaceful",
            "ByOutfit: cook common nord peaceful",
            "ByName: cook common nord peaceful",
            "MyModCourier01: courier common nord peaceful",
            "Nothing: common orc",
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
            "Anton: cook common nord peaceful",
            "Both: cook innkeeper common nord peaceful",
            "Later: innkeeper common nord peaceful",
            "Now: jarl ruler nord peaceful old",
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
            &[text("FULL", "Zed"), link("CNAM", SNEAK)],
        );
    assert_eq!(
        tags("words", world),
        [
            "A: common nord",
            "D: smith noble rich nord peaceful",
            "B: mercenary common nord",
            "C: common nord",
            "E: common nord stealth",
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
    assert_eq!(tags("adults", world()), ["Ann: cook common nord peaceful"]);
}

/// Who gets the clothes of a rule, from `plan`.
fn dressed(test: &str, world: Made, rules: &Value) -> (Vec<String>, Vec<String>) {
    let folder = Folder::new(&format!("tags-{test}"));
    folder.plugins(&[("Skyrim.esm", world.bytes())]);
    let path = folder.0.join("rules.json");
    fs::write(&path, rules.to_string()).unwrap();
    let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-clothing"));
    program.arg("plan").arg(folder.data()).arg(folder.list());
    let output = program.arg(path).output().unwrap();
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{error}");
    let plan: Value = serde_json::from_slice(&output.stdout).unwrap();
    let all = |key: &str, text: &dyn Fn(&Value) -> String| {
        plan[key].as_array().unwrap().iter().map(text).collect()
    };
    let name = |npc: &Value| npc["editor_id"].as_str().unwrap().to_owned();
    let problem = |one: &Value| one.as_str().unwrap().to_owned();
    (all("npcs", &name), all("problems", &problem))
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
    assert_eq!(who("said-rich", "rich", said), ["Bob"]);
    let (who, problems) = dressed("no-tag", world(), &rules("chef", json!({})));
    assert_eq!(who, [""; 0]);
    let text = "Rule \"R\": There is no tag with the name chef.";
    assert!(problems.iter().any(|one| one == text), "{problems:?}");
}
