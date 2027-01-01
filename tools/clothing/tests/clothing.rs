//! Runs the program on a made-up game.
mod made_nif;
#[path = "../../plugins/tests/made_up/mod.rs"]
mod made_up;

use made_up::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::process::Command;

const NORD: u32 = 0x13746;
const CHILD: u32 = 0x2C65B;
const PEOPLE: u32 = 0x800;
const BOOTS: u32 = 0x801;
const RAGS: u32 = 0x803;
const IRON: u32 = 0x804;
const STEEL: u32 = 0x805;
const BANDITS: u32 = 0x810;
const GUARDS: u32 = 0x811;

const FIRST: &str = "!Atrium clothing_DISTR.ini";
const LAST: &str = "~Atrium clothing_DISTR.ini";

/// Clothes for Nords, and nobody yet.
fn world() -> Made {
    let outfit = |world: Made, id, name, pieces: &[u32]| {
        let pieces: Vec<_> = pieces.iter().flat_map(|id| id.to_le_bytes()).collect();
        world.record("OTFT", id, name, &[field("INAM", &pieces)])
    };
    let world = Made::new(MASTER, &[])
        .record("KYWD", PEOPLE, "ActorTypeNPC", &[])
        .record("KYWD", 0x820, "IsTall", &[])
        .record("CLAS", 0x821, "Thief", &[])
        .record(
            "RACE",
            NORD,
            "NordRace",
            &[race_data(false, 1.0), link("KWDA", PEOPLE)],
        )
        .record("RACE", 0x850, "WolfRace", &[race_data(false, 1.0)])
        .race(CHILD, "SmallRace", true)
        .record("ARMA", 0x830, "ForNords", &[link("RNAM", NORD)])
        .record("ARMA", 0x831, "ForWolves", &[link("RNAM", 0x850)])
        .record("ARMA", 0x833, "BootsForNords", &[link("RNAM", NORD)])
        .record(
            "ARMO",
            0x832,
            "Coat",
            &[link("BOD2", 0x4), link("MODL", 0x830)],
        )
        .record(
            "ARMO",
            BOOTS,
            "Boots",
            &[link("BOD2", 0x80), link("MODL", 0x833)],
        )
        .record(
            "ARMO",
            0x834,
            "Collar",
            &[link("BOD2", 0x4), link("MODL", 0x831)],
        )
        .record("FACT", BANDITS, "BanditFaction", &[])
        .record("FACT", GUARDS, "GuardFaction", &[]);
    let world = outfit(world, RAGS, "Rags", &[0x832]);
    let world = outfit(world, IRON, "Iron", &[0x832, BOOTS]);
    let world = outfit(world, STEEL, "Steel", &[0x832]);
    let world = outfit(world, 0x806, "ChildClothes", &[0x832]);
    let world = outfit(world, 0x807, "Nothing", &[]);
    let world = outfit(world, 0x808, "OnlyBoots", &[BOOTS]);
    let world = outfit(world, 0x809, "ForAWolf", &[0x834]);
    let name = text("FULL", "Coat for Children");
    let world = world.record("ARMO", 0x835, "CoatSmall", &[name, link("MODL", 0x830)]);
    outfit(world, 0x80A, "Small", &[0x835])
}

fn member(faction: u32) -> Vec<u8> {
    field("SNAM", &[&faction.to_le_bytes()[..], &[0; 4]].concat())
}

trait People {
    /// Somebody in rags.
    fn man(self, id: u32, name: &str, faction: u32) -> Self;
}

impl People for Made {
    fn man(self, id: u32, name: &str, faction: u32) -> Self {
        self.npc(id, name, NORD, &[link("DOFT", RAGS), member(faction)])
    }
}

/// Bob is a bandit, and Gus a guard.
fn town() -> Made {
    world()
        .man(0x900, "Bob", BANDITS)
        .man(0x901, "Gus", GUARDS)
        .record("LCTN", 0x90F, "SomePlace", &[])
}

fn folder(test: &str, world: Made) -> Folder {
    let folder = Folder::new(&format!("clothing-{test}"));
    folder.plugins(&[("Skyrim.esm", world.bytes())]);
    folder
}

/// What the program prints, or its message.
fn run(folder: &Folder, command: &str, rules: Option<Value>) -> Result<Value, String> {
    let mut program = program(folder, command);
    if let Some(rules) = rules {
        let path = folder.0.join("rules.json");
        let rules = match rules.is_array() {
            true => json!({ "rules": rules }),
            // With what else is in the file.
            false => rules,
        };
        fs::write(&path, rules.to_string()).unwrap();
        program.arg(path);
    }
    if command == "write" {
        program.arg(folder.0.join("out"));
    }
    printed(program)
}

fn program(folder: &Folder, command: &str) -> Command {
    let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-clothing"));
    program.args([command.as_ref(), folder.data().as_os_str()]);
    program.arg(folder.list());
    program
}

fn printed(mut program: Command) -> Result<Value, String> {
    let output = program.output().unwrap();
    if output.status.success() {
        Ok(serde_json::from_slice(&output.stdout).unwrap())
    } else {
        Err(String::from_utf8(output.stderr).unwrap())
    }
}

fn rule(name: &str, who: Value, outfits: &[&str]) -> Value {
    json!({"name": name, "who": who, "outfits": outfits})
}

fn bandits() -> Value {
    json!([rule(
        "Bandits",
        json!({"factions": ["BanditFaction"]}),
        &["Iron"]
    )])
}

/// A rule for everybody.
fn iron() -> Value {
    json!([rule("All", json!({}), &["Iron"])])
}

/// The plan, and the lines in both files.
fn write(folder: &Folder, rules: Value) -> (Value, String, String) {
    let plan = run(folder, "write", Some(rules)).unwrap();
    let read = |name| {
        let text = fs::read_to_string(folder.0.join("out").join(name)).unwrap();
        text.lines()
            .skip(1)
            .map(|line| format!("{line}\n"))
            .collect()
    };
    (plan, read(FIRST), read(LAST))
}

/// Who gets what, as "Bob: Iron", and who does not and why.
fn told(plan: &Value) -> (Vec<String>, Vec<String>) {
    let list = |key: &str, of: &dyn Fn(&Value) -> String| {
        let line = |npc| format!("{}: {}", npc_name(npc), of(npc));
        plan[key].as_array().unwrap().iter().map(line).collect()
    };
    fn npc_name(npc: &Value) -> &str {
        npc["name"].as_str().unwrap()
    }
    (
        list("npcs", &|npc| npc_name(&npc["gets"]).into()),
        list("not", &|npc| npc["why"].as_str().unwrap().into()),
    )
}

fn problems(plan: &Value) -> Vec<&str> {
    let all = plan["problems"].as_array().unwrap();
    all.iter().map(|text| text.as_str().unwrap()).collect()
}

/// Puts a file of another mod into the Data folder.
fn other_mod(folder: &Folder, name: &str, text: &str) {
    let path = folder.data().join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    if name == SKYPATCHER {
        fs::write(folder.data().join(SKYPATCHER_ITSELF), "").unwrap();
    }
}

const SKYPATCHER: &str = "SKSE/Plugins/SkyPatcher/npc/Mod/a.ini";
const SKYPATCHER_ITSELF: &str = "SKSE/Plugins/SkyPatcher.dll";

/// The plan when another mod has this file.
fn beside(test: &str, name: &str, text: &str) -> Value {
    let folder = folder(test, town());
    other_mod(&folder, name, text);
    run(&folder, "plan", Some(bandits())).unwrap()
}

#[test]
fn names_everybody_that_a_rule_is_about() {
    let folder = folder("names", town());
    let (plan, first, last) = write(&folder, bandits());
    assert_eq!(told(&plan), (vec!["Bob: Iron".into()], vec![]));
    assert_eq!(
        plan["npcs"][0],
        json!({
            "id": "0x900~Skyrim.esm", "name": "Bob", "editor_id": "Bob", "rule": "Bandits",
            "what": "outfit", "woman": false, "group": "Bandits",
            "now": {"id": "0x803~Skyrim.esm", "name": "Rags"},
            "gets": {"id": "0x804~Skyrim.esm", "name": "Iron"},
        })
    );
    assert_eq!(problems(&plan), [""; 0]);
    assert_eq!(first, "");
    let line = "Outfit = 0x804~Skyrim.esm|NONE|0x900~Skyrim.esm|NONE|-C/-T\n";
    assert_eq!(last, line);
}

#[test]
fn a_plan_changes_nothing() {
    let folder = folder("plan", town());
    run(&folder, "plan", Some(bandits())).unwrap();
    assert!(!folder.0.join("out").exists());
}

#[test]
fn never_dresses_children() {
    let world = town()
        .record(
            "NPC_",
            0x90E,
            "Face",
            &[base(4, 0), link("RNAM", NORD), link("DOFT", RAGS)],
        )
        .npc(0x90F, "Wolf", 0x850, &[link("DOFT", RAGS)])
        .npc(0x910, "Tim", CHILD, &[link("DOFT", RAGS), member(BANDITS)])
        .man(0x911, "BanditChild", BANDITS)
        // Takes nothing from Bob, but SPID sees Bob in it.
        .from(0x912, "Ann", CHILD, 0x900, 0)
        // Made from Bob over a list and over Ann.
        .list(0x913, "SomeBandit", &[0x900])
        .from(0x914, "Zoe", CHILD, 0x913, 0)
        .from(0x915, "Kim", NORD, 0x912, 0)
        // Nobody knows who this is.
        .flagged("NPC_", 0x916, 0, &[]);
    let folder = folder("children", world);
    // A rule for everybody.
    let (plan, first, last) = write(&folder, iron());
    let (dressed, not) = told(&plan);
    assert_eq!(dressed, ["Bob: Iron", "Gus: Iron"]);
    assert_eq!(not, [""; 0]);
    assert_eq!(plan["left_out"], 6);
    let (id, end) = ("~Skyrim.esm", "|NONE|-C/-T\n");
    let bob = format!("0x900{id},-0x912{id},-0x914{id},-0x915{id},-0x916{id}{end}");
    let gus = format!("0x901{id},-0x916{id}{end}");
    let start = format!("Outfit = 0x804{id}|NONE|");
    assert_eq!(first, "");
    assert_eq!(last, format!("{start}{bob}{start}{gus}"));
    let names = json!({"npcs": ["0x910~Skyrim.esm", "Zoe"]});
    let rules = json!([rule("Tim", names, &["Iron"])]);
    let (other, _, last) = write(&folder, rules);
    assert_eq!(last, "");
    let why = "is not surely an adult, so no rule can be about them.";
    assert_eq!(
        problems(&other),
        [
            format!("Rule \"Tim\": 0x910~Skyrim.esm {why}"),
            format!("Rule \"Tim\": Zoe {why}"),
            "Rule \"Tim\": Nobody fits it, so it does nothing.".into(),
        ]
    );
    let all = plan.to_string() + &run(&folder, "choices", None).unwrap().to_string();
    for name in ["Tim", "Child", "Ann", "Zoe", "Kim", "Small"] {
        assert!(!all.contains(name), "{name}");
    }
}

/// Wherever such a rule is in the list.
#[test]
fn one_person_gets_exactly_what_was_chosen_for_them() {
    let folder = folder("personal", town());
    let bob = |outfit| rule("For Bob", json!({"npcs": ["0x900~Skyrim.esm"]}), &[outfit]);
    let with = |mut last: Vec<Value>| {
        let mut rules = bandits().as_array().unwrap().clone();
        rules.append(&mut last);
        run(&folder, "plan", Some(json!(rules))).unwrap()
    };
    let guards = rule("Guards", json!({"factions": ["GuardFaction"]}), &["Iron"]);
    let plan = with(vec![guards, bob("0x805~Skyrim.esm")]);
    assert_eq!(told(&plan).0, ["Bob: Steel", "Gus: Iron"]);
    assert_eq!(plan["npcs"][0]["rule"], "For Bob");
    assert_eq!(plan["npcs"][0]["gets"]["id"], "0x805~Skyrim.esm");
    assert_eq!(plan["npcs"][0]["woman"], false);
    // One about more than names keeps its place.
    let more = json!({"npcs": ["Bob"], "factions": ["BanditFaction"]});
    let plan = with(vec![rule("More", more, &["Steel"])]);
    assert_eq!(told(&plan).0, ["Bob: Iron"]);
    // Without the mod, Bob gets what the others get.
    let plan = with(vec![bob("0x805~Gone.esp")]);
    assert_eq!(told(&plan).0, ["Bob: Iron"]);
    assert_eq!(problems(&plan), [""; 0]);
    let gone = json!([{"needs": ["Gone.esp"], "rules": ["For Bob"]}]);
    assert_eq!(plan["gone"], gone);
    // The mod is there, but a new version of it is without the outfit. That is said once.
    let old = json!({"name": "Old", "outfits": ["0xABC~Skyrim.esm", "0xABD~Skyrim.esm"]});
    let why = "Rule \"Old\": Skyrim.esm no longer has the outfit that you chose.";
    assert_eq!(problems(&with(vec![old]))[0], why);
    let gone = rule("For Jo", json!({"npcs": ["0x900~Gone.esp"]}), &["Steel"]);
    let plan = with(vec![gone]);
    assert_eq!(plan["gone"][0]["rules"], json!(["For Jo"]));
}

#[test]
fn keeps_an_outfit_from_those_who_only_have_the_npc_as_a_template() {
    let world = town()
        // A guard with the looks of Bob.
        .record(
            "NPC_",
            0x920,
            "Tom",
            &[
                base(0, TRAITS),
                link("RNAM", NORD),
                link("TPLT", 0x900),
                link("DOFT", RAGS),
                member(GUARDS),
            ],
        );
    // Another guard who looks like a bandit, but is only made from Bob over a list.
    let world = world.list(0x930, "OnlyBob", &[0x900]).record(
        "NPC_",
        0x921,
        "Ulf",
        &[
            base(0, TRAITS),
            link("RNAM", NORD),
            link("TPLT", 0x930),
            link("DOFT", RAGS),
            member(GUARDS),
        ],
    );
    let folder = folder("template", world);
    let (_, _, last) = write(&folder, bandits());
    let line = "Outfit = 0x804~Skyrim.esm|NONE|0x900~Skyrim.esm,-0x920~Skyrim.esm,-0x921~Skyrim.esm|NONE|-C/-T\n";
    assert_eq!(last, line);
    // Both get the same, so nobody has to be kept out.
    let (_, _, last) = write(&folder, iron());
    assert!(last.contains("0x920~") && !last.contains(",-"), "{last}");
}

/// Somebody whom the game replaces with Bob or Gus each time.
fn picked(name: &str, parts: u16, faction: u32) -> Vec<Vec<u8>> {
    vec![
        text("EDID", name),
        base(0, parts),
        link("RNAM", NORD),
        link("TPLT", 0x930),
        member(faction),
    ]
}

#[test]
fn dresses_those_that_the_game_picks() {
    let all = TRAITS | FACTIONS | INVENTORY;
    let world = town()
        .list(0x930, "BobOrGus", &[0x900, 0x901])
        // Is as Bob or as Gus in everything.
        .flagged("NPC_", 0x931, 0, &picked("Either", all, GUARDS))
        // Is a bandit, whoever it looks like.
        .flagged(
            "NPC_",
            0x932,
            0,
            &picked("Bandit", TRAITS | INVENTORY, BANDITS),
        )
        // Is a guard, whoever it looks like.
        .flagged(
            "NPC_",
            0x933,
            0,
            &picked("Guard", TRAITS | INVENTORY, GUARDS),
        );
    let folder = folder("picks", world);
    let (plan, _, last) = write(&folder, bandits());
    assert_eq!(told(&plan).0, ["Bob: Iron", "Bandit: Iron"]);
    let id = "~Skyrim.esm";
    // "Either" is dressed with Bob, "Bandit" by its own name too, and "Guard" never.
    let (start, end) = (format!("Outfit = 0x804{id}|NONE|"), "|NONE|-C/-T\n");
    assert_eq!(
        last,
        format!("{start}0x932{id}{end}{start}0x900{id},-0x933{id}{end}")
    );
    // Those that are picked are enough.
    let (plan, _, last) = write(&folder, iron());
    assert_eq!(told(&plan).0, ["Bob: Iron", "Gus: Iron"]);
    assert_eq!(last, format!("{start}0x900{id},0x901{id}{end}"));
    // Gus may be the one who is picked for "Bandit".
    other_mod(
        &folder,
        "Mod_DISTR.ini",
        "Outfit = Steel|Gus\nOutfit = Steel|NONE|Gus",
    );
    other_mod(&folder, "Other_DISTR.ini", "Outfit = Steel|Gus");
    let plan = run(&folder, "plan", Some(bandits())).unwrap();
    assert_eq!(
        plan["npcs"][1]["unless"],
        json!([
            "Mod_DISTR.ini, line 1 and 1 more",
            "Other_DISTR.ini, line 1"
        ])
    );
}

#[test]
fn a_rule_for_something_that_is_gone_is_for_nobody() {
    let folder = folder("gone", town());
    for (key, what) in [
        ("factions", "faction"),
        ("races", "race"),
        ("classes", "class"),
        ("keywords", "keyword"),
        ("npcs", "NPC"),
        ("plugins", "plugin"),
    ] {
        let rules = json!([rule("All", json!({ key: ["Gone"] }), &["Iron"])]);
        let (plan, first, last) = write(&folder, rules);
        assert_eq!(told(&plan), (vec![], vec![]));
        assert_eq!((first, last), (String::new(), String::new()));
        assert!(problems(&plan)[0].contains(&format!("The {what} Gone is not")));
    }
    // The next rule counts instead of one without an outfit.
    let rules = json!([rule("Old", json!({}), &["Gone"]), iron()[0]]);
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    assert_eq!(told(&plan).0, ["Bob: Iron", "Gus: Iron"]);
    assert!(problems(&plan)[0].contains("The outfit Gone is not"));
}

#[test]
fn a_rule_can_ask_for_sex_race_and_plugin() {
    let folder = Folder::new("clothing-asks");
    let plugin = Made::new(0, &["Skyrim.esm"])
        .record(
            "NPC_",
            0x0100_0800,
            "Eva",
            &[
                base(1, 0),
                link("RNAM", NORD),
                link("DOFT", RAGS),
                link("CNAM", 0x821),
                link("KWDA", 0x820),
            ],
        )
        .record(
            "NPC_",
            0x0100_0801,
            "Rex",
            &[base(0, 0), link("RNAM", 0x850), link("DOFT", RAGS)],
        );
    folder.plugins(&[("Skyrim.esm", town().bytes()), ("Mod.esp", plugin.bytes())]);
    let who = |who: Value| {
        let rules = json!([rule("A rule", who, &["Iron"])]);
        told(&run(&folder, "plan", Some(rules)).unwrap()).0
    };
    assert_eq!(who(json!({"sex": "female"})), ["Eva: Iron"]);
    assert_eq!(who(json!({"sex": "male"})), ["Bob: Iron", "Gus: Iron"]);
    assert_eq!(who(json!({"plugins": ["mod.esp"]})), ["Eva: Iron"]);
    assert_eq!(who(json!({"races": ["0x850~Skyrim.esm"]})), [""; 0]);
    assert_eq!(who(json!({"classes": ["Thief"]})), ["Eva: Iron"]);
    assert_eq!(who(json!({"keywords": ["istall"]})), ["Eva: Iron"]);
    assert_eq!(
        who(json!({"npcs": ["gus", "0x800~Mod.esp"]})),
        ["Gus: Iron", "Eva: Iron"]
    );
    let both = json!({"factions": ["BanditFaction", "GuardFaction"], "npcs": ["Bob", "Eva"]});
    assert_eq!(who(both), ["Bob: Iron"]);
}

#[test]
fn the_first_rule_that_fits_counts() {
    let folder = folder("first", town());
    let rules = json!([bandits()[0], rule("Rest", json!({}), &["Steel"])]);
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    assert_eq!(told(&plan).0, ["Bob: Iron", "Gus: Steel"]);
}

#[test]
fn refuses_outfits_that_do_not_work() {
    let world = town().npc(0x940, "Nia", NORD, &[member(BANDITS)]);
    let folder = folder("unfit", world);
    let outfits = |names: &[&str]| {
        let rules = json!([rule("A", json!({"factions": ["BanditFaction"]}), names)]);
        write(&folder, rules)
    };
    let (plan, _, last) = outfits(&["ChildClothes", "Nothing", "Small"]);
    assert_eq!(last, "");
    assert!(problems(&plan)[0].contains("ChildClothes is for children"));
    assert!(problems(&plan)[1].contains("Nothing is empty"));
    assert!(problems(&plan)[2].contains("Small is for children"));
    let (plan, _, last) = outfits(&["ForAWolf"]);
    assert_eq!(last, "");
    assert!(told(&plan).1[0].contains("has a race or sex that none of these is made for"));
    // Nia has no outfit, and SPID gives none then.
    let (plan, _, last) = outfits(&["OnlyBoots", "ForAWolf"]);
    assert!(problems(&plan)[0].contains("OnlyBoots has nothing for the body"));
    assert!(last.contains("0x808~"));
    assert!(told(&plan).1[0].contains("Nia: has no outfit"));
}

#[test]
fn the_same_npc_keeps_its_outfit() {
    let names: Vec<_> = (0..40)
        .map(|n| format!("Bandit {}", (b'A' + n) as char))
        .collect();
    let mut world = world();
    for (id, name) in (0x900..).zip(&names) {
        world = world.man(id, name, BANDITS);
    }
    let folder = folder("keeps", world);
    let gets = |outfits: &[&str]| {
        let plan = run(
            &folder,
            "plan",
            Some(json!([rule("All", json!({}), outfits)])),
        )
        .unwrap();
        told(&plan).0
    };
    let all = gets(&["Iron", "Steel", "OnlyBoots"]);
    assert_eq!(all.len(), 40);
    // One line for each outfit.
    let (_, _, last) = write(
        &folder,
        json!([rule("All", json!({}), &["Iron", "Steel", "OnlyBoots"])]),
    );
    assert_eq!(last.lines().count(), 3);
    let less = gets(&["Steel", "Iron"]);
    for outfit in ["Iron", "Steel", "OnlyBoots"] {
        let some: Vec<_> = all.iter().filter(|npc| npc.ends_with(outfit)).collect();
        assert!(some.len() > 5, "{outfit}: {}", some.len());
        let same = some.iter().all(|npc| less.contains(npc));
        assert_eq!(same, outfit != "OnlyBoots");
    }
}

#[test]
fn leaves_those_alone_who_have_an_outfit_from_spid() {
    let covered = |test: &str, text: &str| {
        let plan = beside(test, "Mod_DISTR.ini", text);
        let (dressed, not) = told(&plan);
        assert_eq!(dressed.len() + not.len(), 1, "{plan}");
        let unless = &plan["npcs"][0]["unless"];
        match not.first() {
            Some(why) => why.clone(),
            None if unless.is_null() => "no".into(),
            None => format!("maybe {}", unless[0].as_str().unwrap()),
        }
    };
    let yes = "Bob: another mod dresses them (Mod_DISTR.ini, line 1)";
    let maybe = "maybe Mod_DISTR.ini, line 1";
    for (number, (line, expected)) in [
        ("Outfit = Steel|Bob", yes),
        ("Outfit = 0x805~Skyrim.esm|NONE|BanditFaction", yes),
        (
            "Outfit = 0x805 - Skyrim.esm|ActorTypeNPC,-Gus|-GuardFaction|NONE|M",
            yes,
        ),
        ("FinalOutfit = Steel|*bo", yes),
        ("Form = Steel|NordRace+ActorTypeNPC|Skyrim.esm", "no"),
        ("Outfit = Steel|NONE|NordRace+BanditFaction|NONE|-F/-U", yes),
        ("Form = Steel|Bob", yes),
        ("Outfit = Steel|Gus", "no"),
        ("Outfit = Steel|*gu", "no"),
        ("Outfit = Steel|NONE|Rags", yes),
        ("Outfit = Steel|NONE|Iron", "no"),
        ("Outfit = Steel|NONE|Coat", "no"),
        ("Outfit = Steel|-*Bob|0x901", "no"),
        ("Outfit = Steel|NONE|GuardFaction", "no"),
        ("Outfit = Steel|NONE|0x1~Gone.esp", "no"),
        ("Outfit = Steel|NONE|-0x1~Gone.esp", "no"),
        ("Outfit = Steel|NONE|-0x1~Gone.esp,-GuardFaction", yes),
        ("Outfit = Steel|NONE|NONE|NONE|C", "no"),
        ("Outfit = Steel|NONE|NONE|NONE|F", "no"),
        ("Outfit = Steel|NONE|NONE|NONE|U", "no"),
        ("Outfit = Steel|NONE|NONE|10/20", maybe),
        ("Outfit = Steel|NONE|NONE|NONE|NONE|1|50", maybe),
        ("Outfit = Steel|NONE|NONE|NONE|NONE|1|0", "no"),
        ("Outfit = Steel|NONE|SomePlace", maybe),
        ("Outfit = Steel|NONE|0x90F~Skyrim.esm", maybe),
        // SPID skips what is not there.
        ("Outfit = Steel|NONE|GoneFaction", "no"),
        ("Outfit = Steel|NONE|GoneFaction,BanditFaction", yes),
        ("Outfit = Steel|NONE|-GoneFaction,BanditFaction", "no"),
        ("Outfit = Steel|NONE|NONE|NONE|NONE|1|100|x", "no"),
        ("Outfit = Gone|Bob", "no"),
        ("; Outfit = Steel|Bob", "no"),
        ("Keyword = Steel|Bob", "no"),
        ("Outfit = Steel|NONE|00000900", yes),
        ("[Later]\nOutfit = Steel|Bob", "no"),
        // SPID does not give an outfit that has no mesh for the race.
        ("Outfit = ForAWolf|Bob", "no"),
        ("Item = Steel|Bob", "no"),
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(&covered(&format!("spid{number}"), line), expected, "{line}");
    }
}

#[test]
fn knows_the_keywords_that_spid_gives() {
    let covered = |test: &str, lines: &str| {
        let plan = beside(test, "Mod_DISTR.ini", lines);
        (told(&plan).1.len(), plan["npcs"][0]["unless"].is_null())
    };
    let chain = "Outfit = Steel|Second\nKeyword = Second|First\nKeyword = First|Bob";
    assert_eq!(covered("chain", chain), (1, true));
    assert_eq!(
        covered("rolled", &chain.replace("|Bob", "|Bob|||||50")),
        (0, false)
    );
    assert_eq!(
        covered("never", &chain.replace("|Bob", "|Bob|||||0")),
        (0, true)
    );
    assert_eq!(covered("nobody", &chain.replace("|Bob", "|Gus")), (0, true));
    let parts = "Outfit = Steel|*Econ\nKeyword = Second|*irs\nKeyword = First|Bob";
    assert_eq!(covered("parts", parts), (1, true));
    let both = "Outfit = Steel|Third\nKeyword = Third|Second+ActorTypeNPC\nKeyword = Second|Bob";
    assert_eq!(covered("both", both), (1, true));
    // Whoever is a "Second" is no "Third" any more, wherever that stands.
    let not = "Keyword = Second|Bob\nKeyword = Third|-Second\nOutfit = Steel|Third";
    assert_eq!(covered("without", not), (0, true));
}

#[test]
fn only_reads_what_spid_reads() {
    let folder = folder("files", town());
    let line = "Outfit = Steel|Bob";
    for name in [
        FIRST,
        LAST,
        "Mod_distr.ini",
        "Mod_DISTR.txt",
        "SKSE/Mod_DISTR.ini",
    ] {
        other_mod(&folder, name, line);
    }
    let plan = run(&folder, "plan", Some(bandits())).unwrap();
    assert_eq!(told(&plan).0, ["Bob: Iron"]);
}

#[test]
fn files_for_skypatcher_do_nothing_without_it() {
    let folder = folder("no-sky", town());
    other_mod(&folder, SKYPATCHER, "filterByNpcs=Bob:outfitDefault=Steel");
    let dressed = || told(&run(&folder, "plan", Some(bandits())).unwrap()).0;
    assert_eq!(dressed(), [""; 0]);
    fs::remove_file(folder.data().join(SKYPATCHER_ITSELF)).unwrap();
    assert_eq!(dressed(), ["Bob: Iron"]);
}

#[test]
fn leaves_those_alone_who_have_an_outfit_from_skypatcher() {
    for (number, (line, covered)) in [
        (
            "filterByNpcs=Skyrim.esm|000900:outfitDefault=Skyrim.esm|805",
            true,
        ),
        (
            "filterByNpcs=Skyrim.esm|901:outfitDefault=Skyrim.esm|805",
            false,
        ),
        // One kind is enough.
        (
            "filterByNpcs=Gus:filterByFactions=BanditFaction:outfitDefault=Steel",
            true,
        ),
        (
            "filterByFactionsOr=GuardFaction,BanditFaction:outfitDefault=Steel",
            true,
        ),
        (
            "filterByFactions=GuardFaction,BanditFaction:outfitDefault=Steel",
            false,
        ),
        (
            "filterByEditorIdContains=bo:filterByEditorIdContainsOr=x,y:outfitDefault=Steel",
            false,
        ),
        (
            "filterByRaces=NordRace:filterByGender=female:outfitDefault=Steel",
            false,
        ),
        (
            "filterByRaces=NordRace:filterByModNames=Other.esp:outfitDefault=Steel",
            false,
        ),
        ("filterByRaces=none:outfitDefault=Steel", true),
        (
            "filterByKeywords=ActorTypeNPC:filterByNpcsExcluded=Bob:outfitDefault=Steel",
            false,
        ),
        (
            "filterByFactions=BanditFaction:filterByFactionsOr=GuardFaction:outfitDefault=Steel",
            false,
        ),
        (
            "filterByFactionsOr=BanditFaction:filterByRaces=WolfRace:outfitDefault=Steel",
            true,
        ),
        // Not known here, so nobody touches it.
        (
            "filterByRaces=NordRace:restrictToTraits=x:outfitDefault=Steel",
            true,
        ),
        ("filterByNpcs=Bob:outfitDefault=none", false),
        ("filterByNpcs=Bob:outfitSleep=Steel", false),
        (";filterByNpcs=Bob:outfitDefault=Steel", false),
    ]
    .iter()
    .enumerate()
    {
        let (dressed, not) = told(&beside(&format!("sky{number}"), SKYPATCHER, line));
        assert_eq!(
            (dressed.len(), not.len()),
            (usize::from(!covered), usize::from(*covered)),
            "{line}"
        );
        if *covered {
            assert!(
                not[0].starts_with("Bob: another mod dresses them (SkyPatcher: Mod"),
                "{not:?}"
            );
        }
    }
}

#[test]
fn can_win_over_other_mods() {
    let folder = folder("wins", town());
    other_mod(&folder, "Mod_DISTR.ini", "Outfit = Steel|Bob");
    let mut rules = bandits();
    rules[0]["over_others"] = json!(true);
    let (plan, first, last) = write(&folder, rules);
    assert_eq!(told(&plan).0, ["Bob: Iron"]);
    assert!(first.contains("0x900~Skyrim.esm"));
    assert_eq!(last, "");
}

#[test]
fn a_choice_for_one_person_wins_over_other_mods() {
    let folder = folder("one-wins", town());
    other_mod(&folder, "Mod_DISTR.ini", "Outfit = Steel|Bob");
    let bob = json!({"npcs": ["Bob"]});
    let (plan, first, last) = write(&folder, json!([rule("For Bob", bob.clone(), &["Iron"])]));
    assert_eq!(told(&plan).0, ["Bob: Iron"]);
    assert!(first.contains("0x900~Skyrim.esm"));
    assert_eq!(last, "");
    // Clothes for the night still go to nobody who has some, and so do those of a group.
    other_mod(&folder, "Mod_DISTR.ini", "SleepOutfit = Steel|Bob");
    let night = json!([{"name": "Night", "sleep_outfits": ["Rags"], "who": bob}]);
    let (_, first, last) = write(&folder, night);
    assert_eq!((first, last), (String::new(), String::new()));
    // Without another mod for them, it stands behind those of others as before.
    other_mod(&folder, "Mod_DISTR.ini", "Outfit = Steel|Gus");
    let (_, first, last) = write(&folder, json!([rule("For Bob", bob, &["Iron"])]));
    assert_eq!(first, "");
    assert!(last.contains("0x900~Skyrim.esm"));
}

#[test]
fn does_not_write_names_that_spid_breaks() {
    let folder = Folder::new("clothing-broken-names");
    let plugin = |id| {
        let npc = [link("DOFT", RAGS), member(BANDITS)];
        Made::new(0, &["Skyrim.esm"])
            .npc(0x0100_0800, id, NORD, &npc)
            .bytes()
    };
    // The numbers of the other plugins do not matter, nobody uses their own records.
    let names = [
        "A+B.esp",
        "Mod 001.esp",
        "A, B.esp",
        "Böb.esp",
        "Good_001.esp",
    ];
    folder.plugins(&[("Skyrim.esm", world().bytes())]);
    let mut plugins = vec![("Skyrim.esm", world().bytes())];
    plugins.extend(names.iter().map(|name| (*name, plugin(name))));
    folder.plugins(&plugins);
    let (plan, _, last) = write(&folder, bandits());
    let (dressed, not) = told(&plan);
    assert_eq!(dressed, ["Good_001.esp: Iron"]);
    assert_eq!(not.len(), 4);
    assert!(not[0].contains("SPID cannot read the name A+B.esp"));
    assert_eq!(last.matches('~').count(), 2);
}

#[test]
fn says_which_plugins_are_not_right() {
    let folder = Folder::new("clothing-plugins");
    let broken = Made::new(0, &["Skyrim.esm"]).race(0x0100_0800, "MyRace", false);
    let mut broken = broken.bytes();
    broken.truncate(broken.len() - 5);
    folder.plugins(&[
        ("Skyrim.esm", town().bytes()),
        ("Alone.esp", Made::new(0, &["Gone.esm"]).bytes()),
    ]);
    let plan = run(&folder, "plan", Some(bandits())).unwrap();
    assert_eq!(
        problems(&plan),
        ["Alone.esp needs Gone.esm, which is not active."]
    );
    folder.plugins(&[("Skyrim.esm", town().bytes()), ("Broken.esp", broken)]);
    let plan = run(&folder, "plan", Some(bandits())).unwrap();
    assert!(problems(&plan)[0].starts_with("Broken.esp is damaged."));
    // Nobody knows what it changes in the game.
    assert_eq!(told(&plan), (vec![], vec![]));
}

#[test]
fn says_what_a_rule_can_name() {
    let folder = folder("choices", town());
    let choices = run(&folder, "choices", None).unwrap();
    let names = |key: &str| -> Vec<_> {
        let all = choices[key].as_array().unwrap().iter();
        all.map(|choice| choice["name"].as_str().unwrap()).collect()
    };
    assert_eq!(
        names("outfits"),
        ["ForAWolf", "Iron", "OnlyBoots", "Rags", "Steel"]
    );
    assert_eq!(names("factions"), ["BanditFaction", "GuardFaction"]);
    assert_eq!(names("races"), ["NordRace"]);
    assert_eq!(names("npcs"), ["Bob", "Gus"]);
    let bob = &choices["npcs"][0];
    assert_eq!(bob["editor_id"], "Bob");
    assert_eq!(
        (&bob["woman"], &bob["other_records"]),
        (&json!(false), &json!([]))
    );
    assert!(bob["wears"].is_string() && bob["group"].is_string());
    assert_eq!(choices["races"][0]["npcs"], 2);
    assert_eq!(choices["outfits"][1]["pieces"], json!(["Coat", "Boots"]));
    let pieces = choices["pieces"].as_array().unwrap().iter();
    let pieces = pieces.map(|piece| format!("{} {}", piece["place"], piece["name"]));
    let expected = [
        "\"body\" \"Coat\"",
        "\"body\" \"Collar\"",
        "\"feet\" \"Boots\"",
    ];
    assert_eq!(pieces.collect::<Vec<_>>(), expected);
    assert_eq!(choices["plugins"], json!({"Skyrim.esm": 2}));
}

#[test]
fn refuses_rules_that_it_does_not_understand() {
    let folder = folder("unknown", town());
    let rules = json!([rule("All", json!({"race": ["NordRace"]}), &["Iron"])]);
    // Atrium offers to clear the list for what starts like this, and for nothing else.
    let place = format!("{}: ", folder.0.join("rules.json").display());
    let message = run(&folder, "plan", Some(rules)).unwrap_err();
    assert!(message.contains("unknown field `race`"), "{message}");
    assert!(message.starts_with(&place), "{message}");
    let too_much = json!({"rules": [], "general": {"women": {"robes": 101}, "men": {}}});
    let message = run(&folder, "plan", Some(too_much)).unwrap_err();
    assert!(message.contains("more than 100%"), "{message}");
    assert!(message.starts_with(&place), "{message}");
    // An empty file would replace the one that is there.
    fs::remove_file(folder.data().join("Skyrim.esm")).unwrap();
    let message = run(&folder, "write", Some(bandits())).unwrap_err();
    assert!(message.contains("no active plugin"), "{message}");
    assert!(!message.starts_with(&place), "{message}");
    assert!(!folder.0.join("out").exists());
    fs::remove_file(folder.list()).unwrap();
    let message = run(&folder, "choices", None).unwrap_err();
    assert!(message.contains("plugins.txt: "), "{message}");
}

/// The program files of the four, as the check looks at them.
fn install(folder: &Folder, kid: &str, swapper: &str) {
    for (name, bytes) in [
        ("po3_SpellPerkItemDistributor", "Data\\"),
        ("po3_KeywordItemDistributor", kid),
        ("po3_BaseObjectSwapper", swapper),
        ("SkyPatcher", "\\SkyPatcher\\npc\\..\\SkyPatcher\\Cell\\"),
    ] {
        other_mod(
            folder,
            &format!("SKSE/Plugins/{name}.dll"),
            &format!("..{bytes}.."),
        );
    }
}

const NEW: [&str; 2] = ["Data\\KeywordItemDistributor", "Data\\BaseObjectSwapper"];

fn check(folder: &Folder) -> Vec<Value> {
    let report = run(folder, "check", None).unwrap();
    report["faults"].as_array().unwrap().clone()
}

#[test]
fn finds_files_that_no_program_reads() {
    let folder = folder("places", town());
    let files = [
        "A_DISTR.ini",
        "B_KID.ini",
        "C_SWAP.ini",
        "KeywordItemDistributor/D_KID.ini",
        "BaseObjectSwapper/E_SWAP.ini",
        "SKSE/Plugins/F_DISTR.ini",
        "G_distr.ini",
        "H_KID.INI",
        "SKSE/Plugins/SkyPatcher/npc/x/I.ini",
        "SKSE/Plugins/SkyPatcher/J.ini",
        "SKSE/Plugins/SkyPatcher/NPCs/K.ini",
        "SKSE/Plugins/SkyPatcher/npc/L.txt",
        "KeywordItemDistributor/more/M_KID.ini",
        "N_KID (1).ini",
        "Kids.ini",
        "SKSE/Plugins/Other.ini",
    ];
    for name in files {
        other_mod(&folder, name, "");
    }
    let unread = || -> Vec<(String, String)> {
        let text = |file: &Value, key: &str| file[key].as_str().unwrap().to_string();
        let mut all: Vec<_> = check(&folder)
            .iter()
            .map(|file| (text(file, "file"), text(file, "unread")))
            .collect();
        all.sort();
        all
    };
    let files = |all: &[(String, String)]| -> Vec<String> {
        all.iter()
            .map(|(file, _)| file.rsplit('/').next().unwrap()[..1].to_string())
            .collect()
    };
    // Without the programs, all of them do nothing.
    let all = unread();
    assert_eq!(all.len(), 13);
    assert!(
        all.iter()
            .all(|(_, why)| why.ends_with("is not installed."))
    );

    install(&folder, "Data\\", "Data\\");
    let old = unread();
    assert_eq!(files(&old), ["E", "G", "H", "D", "M", "F", "J", "K"]);
    assert_eq!(old[0].1, "It must be in the Data folder itself.");
    assert!(old[1].1.contains("_DISTR.ini") && old[2].1.contains("_KID.ini"));
    assert!(old[6].1.contains("such as npc") && old[7].1.ends_with("the folder NPCs."));

    install(&folder, NEW[0], NEW[1]);
    let new = unread();
    assert_eq!(files(&new), ["B", "C", "G", "H", "M", "N", "F", "J", "K"]);
    for (at, program, only) in [
        (0, "KID", "KeywordItemDistributor"),
        (1, "Base Object Swapper", "BaseObjectSwapper"),
        (4, "KID", "KeywordItemDistributor"),
    ] {
        let why = format!("This version of {program} only reads the folder {only}.");
        assert_eq!(new[at].1, why);
    }
}

#[test]
fn it_knows_the_folder_of_each_program() {
    let folder = folder("folders", town());
    for (name, file) in [
        ("AnimObjectSwapper", "G_ANIO.ini"),
        ("CraftingRecipeDistributor", "H_CRD.ini"),
    ] {
        let dll = format!("SKSE/Plugins/po3_{name}.dll");
        other_mod(&folder, &dll, &format!("Data\\{name}"));
        other_mod(&folder, file, "");
    }
    let faults = check(&folder);
    let unread =
        |file: &str| faults.iter().find(|one| one["file"] == file).unwrap()["unread"].clone();
    let only = "This version of AnimObject Swapper only reads the folder AnimObjectSwapper.";
    assert_eq!(unread("G_ANIO.ini"), only);
    assert!(
        unread("H_CRD.ini")
            .as_str()
            .unwrap()
            .ends_with("CraftingRecipeDistributor.")
    );
}

#[test]
fn it_names_files_that_dress_nobody() {
    let folder = folder("idle", town());
    for (file, text) in [
        (
            "Coats_DISTR.ini",
            "Outfit = 0x800~Coats.esp|NONE|0x1~Skyrim.esm\nOutfit = 0x801~Coats.esp",
        ),
        (
            "Named_DISTR.ini",
            "Keyword = Rich|NONE\nOutfit = LostOutfit|NONE",
        ),
        ("Half_DISTR.ini", "Outfit = 0x800~Coats.esp\nOutfit = Iron"),
        ("Gold_DISTR.ini", "Item = 0x800~Coats.esp"),
    ] {
        other_mod(&folder, file, text);
    }
    let choices = run(&folder, "choices", None).unwrap();
    assert_eq!(
        choices["idle"],
        json!([
            {"name": "Coats_DISTR.ini", "needs": ["Coats.esp"]},
            {"name": "Named_DISTR.ini", "needs": []},
        ])
    );
}

/// What the check says about a file of another mod, as "line: why" and the missing plugins.
fn faults(test: &str, name: &str, text: &str) -> Vec<String> {
    let folder = Folder::new(&format!("clothing-{test}"));
    let light = Made::new(LIGHT, &["Skyrim.esm"]).record("SPEL", 0x0100_0800, "Spark", &[]);
    folder.plugins(&[("Skyrim.esm", town().bytes()), ("A+B C.esp", light.bytes())]);
    install(&folder, "Data\\", "Data\\");
    other_mod(&folder, name, text);
    let Some(file) = check(&folder).pop() else {
        return Vec::new();
    };
    let wrong = file["wrong"].as_array().cloned().unwrap_or_default();
    let wrong = wrong
        .iter()
        .map(|w| format!("{}: {}", w["line"], w["why"].as_str().unwrap()));
    let missing = file["missing"].as_object().cloned().unwrap_or_default();
    let missing = missing
        .iter()
        .map(|(name, lines)| format!("{name} {lines}"));
    wrong.chain(missing).collect()
}

#[test]
fn finds_lines_for_spid_that_do_nothing() {
    let good = "; Spel = x\n\
        Spell = Spark|Bob,-Gus|BanditFaction+NordRace,Skyrim.esm|1/2|M|NONE|50\n\
        Spell = 0x800~A+B C.esp|NONE|0x900\n\
        Spell = 0x800 - A+B C.esp\n\
        GlobalLinkedFinalDeathItem = 0x832~Skyrim.esm|Spark\n\
        FinalDeathOutfit = 0x0000804~Skyrim.esm\n\
        FinalOutfit = Iron\n\
        Keyword = MyNewKeyword|Bob\n\
        Keyword = Iron\n\
        Form = Iron\n\
        Skin = Coat\n\
        Faction = 0x13~Skyrim.esm\n\
        ExclusiveGroup = Mine|Iron,Rags";
    assert_eq!(faults("spid-good", "Good_DISTR.ini", good), [""; 0]);
    let bad = "Spel = Spark\n\
        Spell = Sparc\n\
        Spell = Spark|a|b|c|d|e|f|g\n\
        Spell\n\
        Spell = |Bob\n\
        Spell = 0x801~A+B C.esp\n\
        Spell = 0x01000800~A+B C.esp\n\
        Spell = Spark|NONE|0x5~Gone.esp,0x6~Gone.esp,-Off.esm\n\
        Spell = 0x7~Gone.esp\n\
        LinkedItem = Rags|NONE\n\
        LinkedItem = Rags|Iron|1|100|x\n\
        ExclusiveGroup = Mine\n\
        Spell = Spark|Bob,,Gus\n\
        DeathFinalItem = Rags\n\
        Outfit = Coat\n\
        Item = 0x804~Skyrim.esm\n\
        FinalSpell = IsTall\n\
        Skin = Iron\n\
        [Later]\n\
        Spell = Spark";
    let expected = [
        "1: SPID does not know \"Spel\".",
        "2: Nothing has the name Sparc.",
        "3: It has more than 7 parts.",
        "4: It has no \"=\".",
        "5: It gives nothing.",
        "6: 0x801~A+B C.esp is not in this plugin.",
        "7: 0x01000800~A+B C.esp has too many digits for this plugin.",
        "10: It has no names behind the \"|\".",
        "11: It has more than 4 parts.",
        "12: It has no names behind the \"|\".",
        "13: There is a comma too many.",
        "14: SPID does not know \"DeathFinalItem\".",
        "15: Coat is no outfit.",
        "16: 0x804~Skyrim.esm is no thing to carry.",
        "17: IsTall is no spell.",
        "18: Iron is no armour.",
        "20: It is below [Later]. SPID stops there.",
        "Gone.esp 2",
        "Off.esm 1",
    ];
    assert_eq!(faults("spid-bad", "Bad_DISTR.ini", bad), expected);
}

#[test]
fn finds_lines_for_the_other_programs_that_do_nothing() {
    let kid = "Keyword = 0x800~Skyrim.esm|Armor|*Coat,0x01000832~Skyrim.esm\n\
        Keyword = Mine|armor|Coat\n\
        Keyword = Mine\n\
        Keyword = Mine|Misc Item|0x999~Skyrim.esm,Gone.esp\n\
        ExclusiveGroup = Mine|Yours\n\
        ExclusiveGroup = Mine\n\
        Keyword = Mine | Armor | Coat";
    let expected = [
        "2: KID does not know the type \"armor\".",
        "3: KID does not know the type \"\".",
        "4: 0x999~Skyrim.esm is not in this plugin.",
        "6: It has no names behind the \"|\".",
        "7: KID does not know the type \" Armor \".",
        "Gone.esp 1",
    ];
    assert_eq!(faults("kid", "Bad_KID.ini", kid), expected);
    // References are in the world, and that is not read.
    let swap = "[Forms|0x999~Skyrim.esm,Off.esm]\n\
        0x832~Skyrim.esm|0x801~Skyrim.esm|posR(1,2,3)|chanceR(50)\n\
        0x832~Skyrim.esm|0x998~Skyrim.esm,0x801~Gone.esp\n\
        [References]\n\
        0x999~Skyrim.esm|0x832~Skyrim.esm\n\
        [forms]";
    let expected = [
        "3: 0x998~Skyrim.esm is not in this plugin.",
        "6: Base Object Swapper does not know the heading \"forms\".",
        "Gone.esp 1",
        "Off.esm 1",
    ];
    assert_eq!(faults("swap", "Bad_SWAP.ini", swap), expected);
    let patch = "filterByNpcs=Skyrim.esm|00000900,Bob:outfitDefault=Skyrim.esm|0x804\n\
        filterByNpcs=Skyrim.esm|998,Gone.esp|1:filterByModNames=Skyrim.esm:outfitDefault=Iron\n\
        ;filterByNpcs=Skyrim.esm|999:outfitDefault=Iron";
    let expected = ["2: 0x998~Skyrim.esm is not in this plugin.", "Gone.esp 1"];
    assert_eq!(faults("patch", SKYPATCHER, patch), expected);
    assert_eq!(
        faults("cells", "SKSE/Plugins/SkyPatcher/cell/a.ini", patch),
        ["Gone.esp 1"]
    );
}

const CLOAK: u32 = 0x840;
const HOOD: u32 = 0x841;
const CAPE: u32 = 0x842;
const SWORD: u32 = 0x844;
const LISTED: u32 = 0x847;

/// The town with things to wear besides an outfit.
fn shop() -> Made {
    let piece = |world: Made, id, name, slots| {
        world.record(
            "ARMO",
            id,
            name,
            &[link("BOD2", slots), link("MODL", 0x830)],
        )
    };
    let world = piece(town(), CLOAK, "Cloak", 0x1_0000);
    let world = piece(world, HOOD, "Hood", 0x2);
    let world = piece(world, CAPE, "Cape", 0x1_8000);
    let world = piece(world, 0x843, "ChildHood", 0x2);
    let entry = |id: u32| {
        let data = [[1, 0, 0, 0], id.to_le_bytes(), [1, 0, 0, 0]].concat();
        field("LVLO", &data)
    };
    let pieces = [0x832_u32, 0x846].map(u32::to_le_bytes).concat();
    world
        .record("WEAP", SWORD, "Sword", &[text("FULL", "Old Sword")])
        .flagged(
            "ARMO",
            0x845,
            0x4,
            &[text("EDID", "Skin"), link("MODL", 0x830)],
        )
        .record("LVLI", 0x846, "SomeHood", &[entry(HOOD), entry(BOOTS)])
        .record("OTFT", LISTED, "Listed", &[field("INAM", &pieces)])
        .record(
            "LVLI",
            0x848,
            "Many",
            &[HOOD, BOOTS, CLOAK, CAPE, 0x846].map(entry),
        )
        .record("LVLI", 0x849, "ForSomebodySmall", &[entry(0x843)])
        .record("OTFT", 0x84A, "Loose", &[link("INAM", 0x848)])
        .record("OTFT", 0x84B, "Tiny", &[link("INAM", 0x849)])
}

/// A rule for everybody that gives pieces.
fn pieces(who: Value, names: &[&str]) -> Value {
    json!({"name": "Pieces", "who": who, "pieces": names})
}

/// A line for SPID about NPCs such as "900,-901".
fn line(what: &str, thing: u32, npcs: &str) -> String {
    let npcs = npcs.split(',').map(|npc| match npc.strip_prefix('-') {
        Some(id) => format!("-0x{id}~Skyrim.esm"),
        None => format!("0x{npc}~Skyrim.esm"),
    });
    let npcs = npcs.collect::<Vec<_>>().join(",");
    format!("{what} = 0x{thing:X}~Skyrim.esm|NONE|{npcs}|NONE|-C/-T\n")
}

#[test]
fn gives_pieces_where_there_is_room() {
    let folder = folder("pieces", shop());
    let bandits = json!({"factions": ["BanditFaction"]});
    let rules = json!([
        rule("Bandits", bandits, &["Iron"]),
        pieces(json!({}), &["Cloak"]),
        // Iron has boots already, the rags of Gus have none.
        pieces(json!({}), &["Boots"]),
        // At the same place as the cloak.
        pieces(json!({}), &["Cape"]),
        pieces(json!({}), &["Sword"]),
        pieces(json!({}), &["Sword"]),
        // There is only room for the hood.
        pieces(json!({}), &["Coat", "Hood", "Cape"]),
    ]);
    let (plan, first, last) = write(&folder, rules);
    let (gets, not) = told(&plan);
    let expected = [
        "Bob: Iron",
        "Bob: Cloak",
        "Gus: Cloak",
        "Gus: Boots",
        "Bob: Old Sword",
        "Gus: Old Sword",
        "Bob: Hood",
        "Gus: Hood",
    ];
    assert_eq!(gets, expected);
    let full = "has something for the same place already";
    let expected = ["Bob", "Bob", "Gus", "Bob", "Gus"].map(|name| format!("{name}: {full}"));
    assert_eq!(not, expected);
    assert_eq!(plan["npcs"][1]["what"], "piece");
    assert!(plan["npcs"][1].get("now").is_none() && plan["npcs"][1].get("unless").is_none());
    assert_eq!(first, "");
    let expected = [
        line("Outfit", IRON, "900"),
        line("Item", CLOAK, "900,901"),
        line("Item", BOOTS, "901"),
        line("Item", SWORD, "900,901"),
        line("Item", HOOD, "900,901"),
    ];
    assert_eq!(last, expected.concat());
}

#[test]
fn a_new_outfit_makes_room() {
    let folder = folder("room", shop());
    let rules = json!([
        rule("Bare", json!({"npcs": ["Bob"]}), &["OnlyBoots"]),
        rule("Rest", json!({}), &["Listed"]),
        pieces(json!({}), &["Coat"]),
        // Gus may have a hood or boots from the list, but surely no cape.
        pieces(json!({"npcs": ["Gus"]}), &["Hood", "Boots", "Cape"]),
        pieces(json!({"npcs": ["Gus"]}), &["Hood", "Boots"]),
    ]);
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    let (gets, not) = told(&plan);
    assert_eq!(
        gets[..4],
        ["Bob: OnlyBoots", "Gus: Listed", "Bob: Coat", "Gus: Cape"]
    );
    assert_eq!(not, ["Gus: has something for the same place already"]);
    let unless = |npc: usize| plan["npcs"][npc]["unless"][0].as_str();
    assert_eq!(unless(3), None);
    assert_eq!(unless(4), Some("it has something else for the same place"));
}

#[test]
fn refuses_pieces_that_nobody_can_wear() {
    let folder = folder("no-pieces", shop());
    let names = ["ChildHood", "Skin", "Gone", "Iron", "Collar"];
    let plan = run(&folder, "plan", Some(json!([pieces(json!({}), &names)]))).unwrap();
    let expected = [
        "ChildHood is for children",
        "Skin is nothing that people can have",
        "Gone is not there",
        "Iron is not there",
    ];
    let expected = expected.map(|text| format!("Rule \"Pieces\": The piece {text}."));
    let all = problems(&plan);
    assert_eq!(all[..4], expected);
    // It is for wolves, and somebody may want it anyway.
    let why = "Collar is made for creatures and not for people. It can look broken on them.";
    assert_eq!(all[4..], [format!("Rule \"Pieces\": {why}")]);
    let why = "has a race or sex that none of these is made for";
    assert_eq!(
        told(&plan).1,
        [format!("Bob: {why}"), format!("Gus: {why}")]
    );
    let plan = run(&folder, "plan", Some(json!([pieces(json!({}), &["Skin"])]))).unwrap();
    assert_eq!(problems(&plan).len(), 1);
    let plan = run(&folder, "plan", Some(json!([{"name": "Pieces"}]))).unwrap();
    assert!(problems(&plan)[0].contains("nothing to give"));
    // What is in the lists of an outfit counts too.
    let rules = json!([rule("A", json!({}), &["Tiny", "Loose"])]);
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    assert!(problems(&plan)[0].contains("Tiny is for children"));
    assert!(problems(&plan)[1].contains("Loose has nothing for the body"));
}

/// SPID adds up what all lines give, so nobody may be reached by two.
#[test]
fn gives_a_piece_only_once() {
    let all = TRAITS | FACTIONS | INVENTORY;
    let world = shop()
        .from(0x902, "Tom", NORD, 0x900, all)
        // Too far away from Bob.
        .from(0x903, "Ulf", NORD, 0x902, all)
        .npc(0x904, "Ann", CHILD, &[])
        .from(0x905, "Zoe", CHILD, 0x901, 0)
        .list(0x930, "BobOrGus", &[0x900, 0x901])
        .flagged("NPC_", 0x931, 0, &picked("Either", all, GUARDS))
        .flagged(
            "NPC_",
            0x932,
            0,
            &picked("Bandit", TRAITS | INVENTORY, BANDITS),
        );
    let folder = folder("once", world);
    let everybody = json!([pieces(json!({}), &["Cloak"])]);
    let (plan, _, last) = write(&folder, everybody);
    assert_eq!(
        told(&plan).0,
        ["Bob", "Gus", "Tom", "Ulf"].map(|name| format!("{name}: Cloak"))
    );
    let expected = [
        line("Item", CLOAK, "903"),
        line("Item", CLOAK, "900,-902"),
        line("Item", CLOAK, "902,-903"),
        line("Item", CLOAK, "901,-905"),
    ];
    assert_eq!(last, expected.concat());
    // "Bandit" has a line of its own, "Either" gets the cloak with Bob.
    let bandits = json!([pieces(json!({"factions": ["BanditFaction"]}), &["Cloak"])]);
    let (plan, _, last) = write(&folder, bandits);
    assert_eq!(
        told(&plan).0,
        ["Bob", "Tom", "Ulf", "Bandit"].map(|name| format!("{name}: Cloak"))
    );
    assert!(
        last.contains(&line("Item", CLOAK, "900,-902,-932")),
        "{last}"
    );
}

#[test]
fn keeps_pieces_away_from_what_other_mods_give() {
    let told = |test: &str, name: &str, text: &str, piece: &str| {
        let folder = folder(test, shop());
        other_mod(&folder, name, text);
        let bob = pieces(json!({"npcs": ["Bob"]}), &[piece]);
        let plan = run(&folder, "plan", Some(json!([bob]))).unwrap();
        match plan["npcs"].get(0) {
            Some(npc) => npc["unless"][0].as_str().unwrap_or("yes").to_string(),
            None => told(&plan).1[0].clone(),
        }
    };
    let spid = "Mod_DISTR.ini";
    let (yes, no) = ("yes", "Bob: has something for the same place already");
    let maybe = "it has something else for the same place";
    for (number, (name, text, piece, expected)) in [
        (spid, "Item = Cape|Bob", "Cloak", no),
        (spid, "Form = Cape|Bob", "Cloak", no),
        (spid, "Item = Cape|Bob|||||50", "Cloak", maybe),
        (spid, "Item = Cape|Gus", "Cloak", yes),
        (spid, "Item = Hood|Bob", "Cloak", yes),
        (spid, "Item = Sword|Bob", "Sword", no),
        // The wrong word, so SPID gives nothing.
        (spid, "Outfit = Cape|Bob", "Cloak", yes),
        (spid, "Item = Iron|Bob", "Boots", yes),
        (spid, "Item = SomeHood|Bob", "Hood", maybe),
        (spid, "SleepOutfit = Iron|Bob", "Boots", yes),
        (spid, "Outfit = Iron|Bob", "Boots", no),
        (spid, "Outfit = Iron|Bob|||||50", "Boots", maybe),
        (spid, "Outfit = Listed|Bob", "Boots", maybe),
        // The outfit of the other mod takes the place of the rags.
        (spid, "Outfit = OnlyBoots|Bob", "Coat", yes),
        (spid, "Outfit = OnlyBoots|Bob|||||50", "Coat", maybe),
        (
            SKYPATCHER,
            "filterByNpcs=Bob:outfitDefault=Iron",
            "Boots",
            no,
        ),
        (
            SKYPATCHER,
            "filterByNpcs=Bob:outfitSleep=Iron",
            "Boots",
            yes,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let test = format!("beside-{number}");
        assert_eq!(told(&test, name, text, piece), expected, "{text}");
    }
}

#[test]
fn warns_if_the_outfit_of_another_mod_may_win() {
    let folder = folder("may-win", shop());
    other_mod(&folder, "Mod_DISTR.ini", "Outfit = OnlyBoots|Bob|||||50");
    // For more than one person by name, so it wins over nothing.
    let bandits = json!({"npcs": ["Bob"], "factions": ["BanditFaction"]});
    let mut outfit = rule("Coat", bandits, &["Steel"]);
    let boots = pieces(json!({"npcs": ["Bob"]}), &["Boots"]);
    let plan = run(&folder, "plan", Some(json!([outfit, boots]))).unwrap();
    let maybe = "it has something else for the same place";
    assert_eq!(plan["npcs"][1]["unless"], json!([maybe]));
    outfit["over_others"] = true.into();
    let plan = run(&folder, "plan", Some(json!([outfit, boots]))).unwrap();
    assert_eq!(plan["npcs"][1].get("unless"), None);
}

#[test]
fn gives_outfits_for_the_night() {
    let world = shop().npc(0x902, "Nia", NORD, &[member(GUARDS)]);
    let folder = folder("night", world);
    let sleep = |who: Value, name: &str, over: bool| json!({"name": "Night", "who": who, "sleep_outfits": [name], "over_others": over});
    let rules = json!([
        sleep(json!({"factions": ["BanditFaction"]}), "Rags", true),
        sleep(json!({}), "Steel", false),
        rule("Day", json!({}), &["Iron"]),
        // The rags of the night do not count for the day.
        pieces(json!({}), &["Hood"]),
    ]);
    // Nia needs no outfit for the day to get one for the night.
    let (plan, first, last) = write(&folder, rules.clone());
    let expected = [
        "Bob: Iron",
        "Gus: Iron",
        "Bob: Rags",
        "Gus: Steel",
        "Nia: Steel",
        "Bob: Hood",
        "Gus: Hood",
        "Nia: Hood",
    ];
    assert_eq!(told(&plan).0, expected);
    assert_eq!(plan["npcs"][2]["what"], "sleep");
    let boots = json!([
        sleep(json!({}), "Iron", false),
        pieces(json!({}), &["Boots"])
    ]);
    let plan = run(&folder, "plan", Some(boots)).unwrap();
    assert!(told(&plan).0.contains(&"Bob: Boots".into()));
    assert_eq!(first, line("SleepOutfit", RAGS, "900"));
    let expected = [
        line("Outfit", IRON, "900,901"),
        line("SleepOutfit", STEEL, "901,902"),
        line("Item", HOOD, "900,901,902"),
    ];
    assert_eq!(last, expected.concat());
    // Only a rule for the night is in the way, and only without "over_others".
    other_mod(
        &folder,
        "Mod_DISTR.ini",
        "SleepOutfit = Iron|Bob,Gus\nOutfit = Rags|Nia",
    );
    other_mod(&folder, SKYPATCHER, "filterByNpcs=Nia:outfitSleep=Rags");
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    let expected = [
        "Nia: has no outfit, and SPID gives one only in place of another",
        "Gus: another mod dresses them (Mod_DISTR.ini, line 1)",
        "Nia: another mod dresses them (SkyPatcher: Mod/a.ini, line 1)",
    ];
    assert_eq!(told(&plan).1, expected);
}

#[test]
fn shows_what_a_list_can_give() {
    let folder = folder("lists", shop());
    let choices = run(&folder, "choices", None).unwrap();
    let find = |key: &str, name: &str| {
        let all = choices[key].as_array().unwrap();
        all.iter().find(|choice| choice["name"] == name).cloned()
    };
    let listed = find("outfits", "Listed").unwrap();
    assert_eq!(listed["pieces"], json!(["Coat", "Hood or Boots"]));
    let many = find("outfits", "Loose").unwrap();
    assert_eq!(many["pieces"], json!(["Hood or Boots or Cloak or 1 more"]));
    assert_eq!(find("pieces", "Old Sword").unwrap()["place"], "weapon");
    assert_eq!(find("pieces", "Cape").unwrap()["place"], "neck");
    for name in ["Skin", "ChildHood"] {
        assert_eq!(find("pieces", name), None);
    }
}

/// The game picks Bob or Gus for "Either", and then it also gets what they get.
#[test]
fn counts_what_a_placeholder_gets_from_others() {
    let all = TRAITS | FACTIONS | INVENTORY;
    let world = shop().list(0x930, "BobOrGus", &[0x900, 0x901]).flagged(
        "NPC_",
        0x931,
        0,
        &picked("Either", all, GUARDS),
    );
    let folder = folder("placeholder", world);
    let only = |name: &str, piece: &str| pieces(json!({"npcs": [name]}), &[piece]);
    let cape_first = json!([only("Either", "Cape"), pieces(json!({}), &["Cloak"])]);
    let (plan, _, last) = write(&folder, cape_first);
    assert_eq!(told(&plan).0, ["Either: Cape", "Bob: Cloak", "Gus: Cloak"]);
    let expected = line("Item", CAPE, "931") + &line("Item", CLOAK, "900,901,-931");
    assert_eq!(last, expected);

    let cape_last = json!([only("Bob", "Cloak"), only("Either", "Cape")]);
    let plan = run(&folder, "plan", Some(cape_last)).unwrap();
    assert_eq!(told(&plan).0, ["Bob: Cloak"]);

    // Iron has boots, but the game may also pick Gus, who has none.
    let iron = |who: &str| rule("Iron", json!({"npcs": [who]}), &["Iron"]);
    let plan = run(
        &folder,
        "plan",
        Some(json!([iron("Bob"), only("Either", "Boots")])),
    )
    .unwrap();
    assert_eq!(told(&plan).0, ["Bob: Iron", "Either: Boots"]);
    let maybe = "it has something else for the same place";
    assert_eq!(plan["npcs"][1]["unless"], json!([maybe]));

    // With an outfit of its own, that of Bob does not matter.
    let bare = rule("Bare", json!({"npcs": ["Either"]}), &["OnlyBoots"]);
    let rules = json!([bare, iron("Bob"), only("Either", "Coat")]);
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    assert_eq!(told(&plan).0[2], "Either: Coat");
    assert_eq!(plan["npcs"][2].get("unless"), None);
}

#[test]
fn leaves_out_who_wears_it_already() {
    let all = TRAITS | FACTIONS | INVENTORY;
    let world = shop()
        .npc(0x902, "Ulf", NORD, &[link("DOFT", IRON)])
        .list(0x930, "BobOrGus", &[0x900, 0x901])
        .list(0x932, "BobOrUlf", &[0x900, 0x902])
        .flagged("NPC_", 0x931, 0, &picked("Same", all, GUARDS))
        .from(0x933, "Other", NORD, 0x932, all);
    let folder = folder("already", world);
    let mut rags = rule("Rags", json!({}), &["Rags"]);
    let (plan, first, last) = write(&folder, json!([rags]));
    // Whoever is picked for the others has rags then too.
    assert_eq!(told(&plan).0, ["Ulf: Rags"]);
    assert_eq!(
        told(&plan).1,
        ["Bob: wears it already", "Gus: wears it already"]
    );
    assert_eq!((first, last), (String::new(), line("Outfit", RAGS, "902")));
    // For "Other" it depends on who is picked.
    let other = rule("Rags", json!({"npcs": ["Other"]}), &["Rags"]);
    let plan = run(&folder, "plan", Some(json!([other]))).unwrap();
    assert_eq!(told(&plan).0, ["Other: Rags"]);
    // For the night it is something new.
    let night = json!([{"name": "Night", "sleep_outfits": ["Rags"]}]);
    assert_eq!(told(&run(&folder, "plan", Some(night)).unwrap()).1, [""; 0]);
    // Rules of others may not take it away.
    rags["over_others"] = true.into();
    let (_, first, _) = write(&folder, json!([rags]));
    assert_eq!(first, line("Outfit", RAGS, "900,901,902"));
}

#[test]
fn leaves_out_the_exceptions() {
    let world = shop()
        .npc(0x902, "Ulf", NORD, &[member(BANDITS), member(GUARDS)])
        .npc(0x903, "Eva", NORD, &[member(BANDITS)])
        .list(0x930, "UlfOrEva", &[0x902, 0x903])
        .from(0x904, "Tom", NORD, 0x930, FACTIONS);
    let folder = folder("except", world);
    let gets = |except: Value| {
        let mut cloak = pieces(json!({"factions": ["BanditFaction"]}), &["Cloak"]);
        cloak["except"] = except;
        let plan = run(&folder, "plan", Some(json!([cloak]))).unwrap();
        let problems: Vec<_> = problems(&plan).iter().map(ToString::to_string).collect();
        (told(&plan).0, problems)
    };
    let cloaks = |names: &[&str]| -> Vec<String> {
        names.iter().map(|name| format!("{name}: Cloak")).collect()
    };
    assert_eq!(gets(json!({})).0, cloaks(&["Bob", "Ulf", "Eva", "Tom"]));
    // One of the lists is enough, and for Tom it is not sure that he is no guard.
    let except = json!({"factions": ["GuardFaction"], "npcs": ["Eva"]});
    assert_eq!(gets(except), (cloaks(&["Bob"]), vec![]));
    assert_eq!(gets(json!({"sex": "male"})).0, cloaks(&[]));
    // Nobody is on a list that is not there.
    let (names, problems) = gets(json!({"factions": ["Gone"]}));
    assert_eq!(names, cloaks(&["Bob", "Ulf", "Eva", "Tom"]));
    assert_eq!(
        problems,
        ["Rule \"Pieces\": The faction Gone is not there."]
    );
}

/// The one that is picked decides, so the bandits of one camp are not all the same.
#[test]
fn a_chance_is_always_for_the_same_ones() {
    let all = TRAITS | FACTIONS | INVENTORY;
    let bandits: Vec<u32> = (0xA00..0xB00).collect();
    let mut world = shop().list(0x930, "Bandits", &bandits).flagged(
        "NPC_",
        0x931,
        0,
        &picked("Camp", all, BANDITS),
    );
    for id in &bandits {
        world = world.man(*id, &format!("Bandit{id:X}"), BANDITS);
    }
    let folder = folder("chance", world);
    let with = |chance: u32| {
        let mut some = rule("Some", json!({"factions": ["BanditFaction"]}), &["Iron"]);
        some["chance"] = chance.into();
        some
    };
    let rest = rule("Rest", json!({"factions": ["BanditFaction"]}), &["Steel"]);
    let (plan, _, last) = write(&folder, json!([with(30), rest]));
    let gets = told(&plan).0;
    let count = |end: &str| gets.iter().filter(|text| text.ends_with(end)).count();
    // 257 with Bob, and the camp needs no line.
    assert_eq!(count(": Iron") + count(": Steel"), 257);
    // About 30 of 100. With another number, people would change their clothes after an update.
    assert_eq!(count(": Iron"), 68);
    // Names that are alike do not choose the same ones.
    let half = |name: &str| {
        let mut half = with(50);
        half["name"] = name.into();
        let plan = run(&folder, "plan", Some(json!([half]))).unwrap();
        told(&plan).0.into_iter().collect::<HashSet<_>>()
    };
    let both = half("Rule 1").intersection(&half("Rule 2")).count();
    assert!((45..85).contains(&both), "{both}");
    assert!(!last.contains("931"), "{last}");
    let more = run(&folder, "plan", Some(json!([with(60)]))).unwrap();
    let more = told(&more).0;
    assert!(
        gets.iter()
            .filter(|text| text.ends_with(": Iron"))
            .all(|text| more.contains(text))
    );
    for wrong in [0, 101] {
        let message = run(&folder, "plan", Some(json!([with(wrong)]))).unwrap_err();
        assert!(
            message.contains("rules.json: The rule \"Some\" has a chance"),
            "{message}"
        );
    }
}

#[test]
fn counts_what_an_npc_carries() {
    let carries = |id: u32| field("CNTO", &[id.to_le_bytes(), [1, 0, 0, 0]].concat());
    let npc = |world: Made, id, name, things: &[u32]| {
        let things: Vec<_> = things.iter().map(|id| carries(*id)).collect();
        world.npc(id, name, NORD, &things)
    };
    let world = npc(shop(), 0x902, "Ulf", &[CLOAK, SWORD]);
    let world = npc(world, 0x903, "Eva", &[0x846]);
    // The same as Ulf, and either Ulf or Eva.
    let world = world
        .from(0x904, "Tom", NORD, 0x902, INVENTORY)
        .list(0x930, "UlfOrEva", &[0x902, 0x903])
        .from(0x905, "Zoe", NORD, 0x930, INVENTORY);
    let folder = folder("carries", world);
    let give = |piece: &str| {
        let who = json!({"npcs": ["Ulf", "Eva", "Tom", "Zoe"]});
        let plan = run(&folder, "plan", Some(json!([pieces(who, &[piece])]))).unwrap();
        let npcs = plan["npcs"].as_array().unwrap().iter();
        npcs.map(|npc| {
            let maybe = if npc.get("unless").is_some() { "?" } else { "" };
            npc["name"].as_str().unwrap().to_string() + maybe
        })
        .collect::<Vec<_>>()
    };
    // Never the same twice.
    assert_eq!(give("Cloak"), ["Eva", "Zoe?"]);
    assert_eq!(give("Sword"), ["Eva", "Zoe?"]);
    // Something else for the same place may stay in the bag. Zoe gets it with Ulf or Eva.
    assert_eq!(give("Cape"), ["Ulf?", "Eva", "Tom?"]);
    assert_eq!(give("Hood"), ["Ulf", "Eva?", "Tom"]);
    assert_eq!(give("Coat"), ["Ulf", "Eva", "Tom"]);
}

/// Their outfits have it in them, and new clothes take the place of the whole outfit.
#[test]
fn guards_keep_their_shields_and_weapons() {
    let shield = [link("BOD2", 1 << 9), link("MODL", 0x830)];
    let entry = |id: u32| field("LVLO", &[1, id, 1].map(u32::to_le_bytes).concat());
    let later = |id: u32| field("LVLO", &[9, id, 1].map(u32::to_le_bytes).concat());
    let list = |flags: u8, none: u8, all: &[u32]| {
        let head = [field("LVLD", &[none]), field("LVLF", &[flags])];
        head.into_iter()
            .chain(all.iter().map(|id| entry(*id)))
            .collect::<Vec<_>>()
    };
    let (own, other, sword, hat) = (0x860, 0x861, 0x862, 0x867);
    let world = town()
        .record(
            "ARMA",
            0x833,
            "",
            &[link("RNAM", NORD), text("MOD2", "a.nif")],
        )
        .record("ARMO", own, "HoldShield", &shield)
        .record("ARMO", other, "OtherShield", &shield)
        .record("WEAP", sword, "Sword", &[])
        .record("LVLI", 0x863, "All", &list(4, 0, &[0x832, own, sword]))
        .record("LVLI", 0x864, "OneShield", &list(0, 0, &[own, other]))
        // Nobody knows whether these give a shield.
        .record("LVLI", 0x865, "Mixed", &list(1, 0, &[own, hat]))
        .record(
            "LVLI",
            0x868,
            "Later",
            &[field("LVLF", &[4]), entry(hat), later(own)],
        )
        .record("LVLI", 0x866, "Seldom", &list(4, 50, &[own, hat]))
        .record(
            "ARMO",
            hat,
            "Hat",
            &[link("BOD2", 0x2), link("MODL", 0x830)],
        );
    let world = outfit(world, 0x870, "Direct", &[0x832, own]);
    // The same sword twice is one.
    let world = outfit(world, 0x871, "OfAll", &[0x863, sword]);
    let world = outfit(world, 0x872, "OfOne", &[0x832, 0x864]);
    let world = outfit(world, 0x873, "Unsure", &[0x832, hat, 0x865, 0x866, 0x868]);
    let world = outfit(world, 0x874, "Shielded", &[0x832, other]);
    let guard = |world: Made, id, name, outfit| {
        world.npc(id, name, NORD, &[link("DOFT", outfit), member(GUARDS)])
    };
    let world = guard(world, 0x910, "Ann", 0x870);
    let world = guard(world, 0x911, "Ben", 0x871);
    let world = guard(world, 0x912, "Cat", 0x872);
    let world = guard(world, 0x913, "Dan", 0x873);
    let carries = field("CNTO", &[other, 1].map(u32::to_le_bytes).concat());
    let fields = [link("DOFT", 0x870), member(GUARDS), carries];
    let world = world
        .npc(0x914, "Eli", NORD, &fields)
        .from(0x915, "Kim", CHILD, 0x910, 0);
    let folder = folder("shields", world);
    let keeps = |plan: &Value| -> Vec<String> {
        let keeps = |npc: &Value| {
            let all = npc["keeps"].as_array()?.iter();
            let all: Vec<_> = all.map(|one| one["name"].as_str().unwrap()).collect();
            Some(format!("{}: {}", npc["name"].as_str()?, all.join(", ")))
        };
        let npcs = plan["npcs"].as_array().unwrap().iter();
        npcs.filter_map(keeps).collect()
    };
    let guards = |what: &str, names: &[&str]| json!({"name": "Guards", "who": {"factions": ["GuardFaction"]}, what: names});
    let (plan, first, last) = write(&folder, json!([guards("outfits", &["Iron"])]));
    assert_eq!(told(&plan).0.len(), 6);
    assert_eq!(
        keeps(&plan),
        [
            "Ann: HoldShield",
            "Ben: HoldShield, Sword",
            "Cat: HoldShield"
        ]
    );
    let items: BTreeSet<_> = last
        .lines()
        .filter(|line| line.starts_with("Item"))
        .collect();
    let wanted = [
        // Not to the child that is made from Ann.
        line("Item", own, "910,-915"),
        line("Item", own, "911"),
        line("Item", 0x864, "912"),
        line("Item", sword, "911"),
    ];
    assert_eq!(items, wanted.iter().map(|line| line.trim_end()).collect());
    assert_eq!(first, "");

    // The new clothes can have a shield, and so can a rule.
    let plan = |rules| run(&folder, "plan", Some(rules)).unwrap();
    let shielded = plan(json!([guards("outfits", &["Shielded"])]));
    assert_eq!(keeps(&shielded), ["Ben: Sword"]);
    let both = [
        guards("outfits", &["Iron"]),
        guards("pieces", &["OtherShield"]),
    ];
    let both = plan(json!(both));
    assert_eq!(keeps(&both), ["Ben: Sword"]);
    assert!(told(&both).0.contains(&"Ann: OtherShield".into()));
    // Without a new outfit nobody loses anything, and one with the own clothes has it all.
    assert_eq!(
        keeps(&plan(json!([guards("sleep_outfits", &["Iron"])]))),
        [""; 0]
    );
    let mixed = plan(json!([guards("combine", &["Boots"])]));
    assert!(
        told(&mixed)
            .0
            .contains(&"Ann: Boots, Coat, HoldShield".into()),
        "{:?}",
        told(&mixed)
    );
    assert_eq!(keeps(&mixed), [""; 0]);
    // One of several outfits can have a shield too.
    spid(&folder, [7, 3, 0]);
    let crowd = plan(json!([guards("outfits", &["Iron", "Shielded"])]));
    assert!(crowd.to_string().contains("\"or\""));
    assert_eq!(keeps(&crowd), ["Ben: Sword"]);
}

#[test]
fn gives_nobody_a_shield_that_they_may_not_have_had() {
    let shield = [link("BOD2", 1 << 9), link("MODL", 0x830)];
    let world = town().record("ARMO", 0x860, "HoldShield", &shield);
    let world = outfit(world, 0x870, "Guard", &[0x832, 0x860]);
    let guard = |world: Made, id, name, outfit| {
        world.npc(id, name, NORD, &[link("DOFT", outfit), member(GUARDS)])
    };
    let world = guard(world, 0x910, "Ann", 0x870);
    let world = world.man(0x911, "Ben", BANDITS);
    // The game takes the outfit of one of the two.
    let nia = picked("Nia", INVENTORY, GUARDS);
    let world = world
        .list(0x930, "AnnOrBen", &[0x910, 0x911])
        .flagged("NPC_", 0x931, 0, &nia);
    let folder = folder("unsure-shields", world);
    let rules = json!([rule(
        "Guards",
        json!({"factions": ["GuardFaction"]}),
        &["Iron"]
    )]);
    let keeps = |plan: &Value| -> Vec<String> {
        let npcs = plan["npcs"].as_array().unwrap().iter();
        let keeps = npcs.filter(|npc| npc.get("keeps").is_some());
        keeps
            .map(|npc| npc["name"].as_str().unwrap().into())
            .collect()
    };
    let (plan, _, last) = write(&folder, rules.clone());
    assert!(
        told(&plan).0.contains(&"Nia: Iron".into()),
        "{:?}",
        told(&plan)
    );
    assert_eq!(keeps(&plan), ["Ann"]);
    assert_eq!(last.matches("Item = 0x860~").count(), 1, "{last}");

    // SPID cannot read the name of the plugin with this shield.
    let theirs = Made::new(0, &["Skyrim.esm"]).record("ARMO", 0x0100_0801, "Theirs", &shield);
    let theirs = outfit(theirs, 0x870, "Guard", &[0x832, 0x0100_0801]);
    let ours = fs::read(folder.data().join("Skyrim.esm")).unwrap();
    folder.plugins(&[("Skyrim.esm", ours), ("A+B.esp", theirs.bytes())]);
    let (plan, _, last) = write(&folder, rules);
    assert!(told(&plan).0.contains(&"Ann: Iron".into()));
    assert_eq!(keeps(&plan), [""; 0]);
    assert!(!last.contains("Item"), "{last}");
}

#[test]
fn gives_arrows_with_a_bow() {
    let world = shop()
        .record("AMMO", 0x1397D, "IronArrow", &[])
        .record("WEAP", 0x860, "Bow", &[field("DNAM", &[7, 0, 0, 0])])
        .record("WEAP", 0x861, "Crossbow", &[field("DNAM", &[9, 0, 0, 0])]);
    let folder = folder("bow", world);
    let bob = |piece: &str| pieces(json!({"npcs": ["Bob"]}), &[piece]);
    let (_, _, last) = write(&folder, json!([bob("Bow"), bob("Sword"), bob("Crossbow")]));
    let arrows = line("Item", 0x1397D, "900").replace("-T\n", "-T|20\n");
    let expected = [
        line("Item", 0x860, "900") + &arrows,
        line("Item", SWORD, "900"),
        // Bolts are only there with Dawnguard.
        line("Item", 0x861, "900"),
    ];
    assert_eq!(last, expected.concat());
}

#[test]
fn knows_voice_skin_and_class_in_the_rules_of_others() {
    let ulf = [
        link("VTCK", 0x870),
        link("WNAM", CLOAK),
        link("CNAM", 0x821),
    ];
    let world = shop()
        .record("VTYP", 0x870, "Deep", &[])
        .record("VTYP", 0x871, "High", &[])
        .npc(0x902, "Ulf", NORD, &ulf);
    let folder = folder("voice", world);
    for (filter, fits) in [
        ("Deep", true),
        ("High", false),
        ("Cloak", true),
        ("Cape", false),
        ("Thief", true),
        ("Deep+Cloak,-High", true),
        ("-Deep", false),
    ] {
        other_mod(
            &folder,
            "Mod_DISTR.ini",
            &format!("Item = Hood|NONE|{filter}"),
        );
        let hood = pieces(json!({"npcs": ["Ulf"]}), &["Hood"]);
        let plan = run(&folder, "plan", Some(json!([hood]))).unwrap();
        assert_eq!(told(&plan).1.len(), usize::from(fits), "{filter}");
    }
}

/// Bob is a bandit, but whoever is Bob here is a guard.
#[test]
fn a_placeholder_can_have_another_rule_than_the_one_that_is_picked() {
    let world = shop().list(0x930, "OnlyBob", &[0x900]).flagged(
        "NPC_",
        0x931,
        0,
        &picked("Guard", TRAITS | INVENTORY, GUARDS),
    );
    let folder = folder("another-rule", world);
    let bandits = rule("Bandits", json!({"factions": ["BanditFaction"]}), &["Iron"]);
    let guards = rule("Guards", json!({"factions": ["GuardFaction"]}), &["Steel"]);
    let (plan, _, last) = write(&folder, json!([bandits, guards]));
    assert_eq!(told(&plan).0, ["Bob: Iron", "Gus: Steel", "Guard: Steel"]);
    let expected = line("Outfit", IRON, "900,-931") + &line("Outfit", STEEL, "901,931");
    assert_eq!(last, expected);
}

#[test]
fn tells_which_rules_do_nothing() {
    let folder = folder("idle", shop());
    let night =
        |name: &str, who: Value| json!({"name": name, "who": who, "sleep_outfits": ["Rags"]});
    let rules = json!([
        rule("Bandits", json!({"factions": ["BanditFaction"]}), &["Iron"]),
        rule("Guards", json!({"factions": ["GuardFaction"]}), &["Iron"]),
        rule("Late", json!({}), &["Steel"]),
        night("Night", json!({})),
        night("Later", json!({"npcs": ["Bob"]})),
        rule(
            "Nobody",
            json!({"npcs": ["Bob"], "factions": ["GuardFaction"]}),
            &["Steel"]
        ),
        json!({"name": "Rings", "pieces": ["Cloak"]}),
    ]);
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    let first = "from it, because these rules come first";
    let expected = [
        format!("Rule \"Late\": Nobody gets an outfit {first}: Bandits, Guards."),
        format!("Rule \"Later\": Nobody gets an outfit for the night {first}: Night."),
        "Rule \"Nobody\": Nobody fits it, so it does nothing.".into(),
    ];
    assert_eq!(problems(&plan), expected, "{plan}");
}

#[test]
fn a_name_also_counts_for_the_one_that_is_picked() {
    let world = shop().list(0x930, "Some", &[0x900, 0x901]).flagged(
        "NPC_",
        0x931,
        0,
        &picked("Guard", TRAITS | INVENTORY, GUARDS),
    );
    let folder = folder("picked-name", world);
    let bob = json!([rule("Bob", json!({"npcs": ["Bob"]}), &["Iron"])]);
    let (plan, _, last) = write(&folder, bob);
    assert_eq!(told(&plan).0, ["Bob: Iron"]);
    assert_eq!(last, line("Outfit", IRON, "900"));
    let not_bob = json!([{"name": "All", "except": {"npcs": ["Bob"]}, "outfits": ["Iron"]}]);
    let (plan, _, last) = write(&folder, not_bob);
    assert_eq!(told(&plan).0, ["Gus: Iron"]);
    assert_eq!(last, line("Outfit", IRON, "901"));
    // Gus keeps what the other mod gives, so the guard cannot get it through Gus. But the guard may
    // be Bob.
    other_mod(
        &folder,
        "Mod_DISTR.ini",
        "Outfit = Steel|NONE|0x901~Skyrim.esm",
    );
    let not_bob = json!([{"name": "All", "except": {"npcs": ["Bob"]}, "outfits": ["Iron"]}]);
    let (plan, _, last) = write(&folder, not_bob);
    assert_eq!((told(&plan).0, last), (vec![], String::new()));
    // What somebody chose for one person wins.
    let guard = json!([rule("Guard", json!({"npcs": ["Guard"]}), &["Iron"])]);
    let (plan, first, _) = write(&folder, guard);
    assert_eq!(told(&plan).0, ["Guard: Iron"]);
    assert_eq!(first, line("Outfit", IRON, "931"));
}

/// A mod adds a bandit of its own to a list of the game.
#[test]
fn a_plugin_also_counts_for_the_one_that_is_picked() {
    let world = shop().list(0x930, "Some", &[0x901]).flagged(
        "NPC_",
        0x931,
        0,
        &picked("Guard", TRAITS | INVENTORY, GUARDS),
    );
    let plugin = Made::new(0, &["Skyrim.esm"])
        .npc(0x0100_0801, "Rex", NORD, &[link("DOFT", RAGS)])
        .list(0x930, "Some", &[0x901, 0x0100_0801]);
    let folder = folder("picked-plugin", Made::new(0, &[]));
    folder.plugins(&[("Skyrim.esm", world.bytes()), ("Mod.esp", plugin.bytes())]);

    let (plan, _, last) = write(
        &folder,
        json!([rule("Mod", json!({"plugins": ["mod.esp"]}), &["Iron"])]),
    );
    assert_eq!(told(&plan).0, ["Rex: Iron"]);
    assert!(!last.contains("0x931"), "{last}");
    let others = json!([{"name": "All", "except": {"plugins": ["Mod.esp"]}, "outfits": ["Iron"]}]);
    let (plan, _, last) = write(&folder, others);
    assert_eq!(told(&plan).0, ["Bob: Iron", "Gus: Iron"]);
    assert!(
        !last.contains("0x801~Mod.esp") && !last.contains("0x931"),
        "{last}"
    );
}

/// SkyPatcher changes the NPC, and the game makes the guard from that one later.
#[test]
fn a_placeholder_keeps_what_skypatcher_gives_to_the_one_that_is_picked() {
    let guard = |parts| picked("Guard", parts, GUARDS);
    let world = |parts| {
        let world = shop().list(0x930, "Some", &[0x900, 0x901]);
        let own = [guard(parts), vec![link("DOFT", RAGS)]].concat();
        let world = world.flagged("NPC_", 0x931, 0, &own);
        // As far as known, the game copies from a fixed template before SkyPatcher comes.
        world.from(0x932, "Copy", NORD, 0x900, TRAITS | INVENTORY)
    };
    for (test, parts, expected) in [
        (
            "sky-picked",
            TRAITS | INVENTORY,
            vec!["Gus: Iron", "Copy: Iron"],
        ),
        // This one has an outfit of its own.
        (
            "sky-traits",
            TRAITS,
            vec!["Gus: Iron", "Guard: Iron", "Copy: Iron"],
        ),
    ] {
        let folder = folder(test, world(parts));
        other_mod(&folder, SKYPATCHER, "filterByNpcs=Bob:outfitDefault=Steel");
        let (plan, _, last) = write(&folder, iron());
        assert_eq!(told(&plan).0, expected, "{plan}");
        assert_eq!(last.contains(",0x931~"), expected.len() == 3, "{last}");
        let mut over = iron();
        over[0]["over_others"] = true.into();
        let (plan, ..) = write(&folder, over);
        assert_eq!(told(&plan).0[..2], ["Bob: Iron", "Gus: Iron"]);
    }
}

#[test]
fn tells_why_an_npc_wears_something() {
    let world = shop()
        .list(0x930, "Some", &[0x900, 0x901])
        .flagged(
            "NPC_",
            0x931,
            0,
            &picked("Guard", TRAITS | INVENTORY, GUARDS),
        )
        .npc(0x932, "Tim", CHILD, &[link("DOFT", RAGS)])
        .npc(0x933, "Bare", NORD, &[]);
    let folder = folder("why", world);
    let why = |name: &str| {
        let mut program = program(&folder, "why");
        program.arg(name);
        printed(program)
    };
    // As "Iron from a.ini", with a question mark if it is not sure.
    let list = |name: &str, key: &str| -> Vec<String> {
        let all = why(name).unwrap();
        assert_eq!(all.as_array().unwrap().len(), 1, "{all}");
        let all = all[0][key].as_array().unwrap().iter();
        let text = |value: &Value| value.as_str().unwrap().to_string();
        let one = |reason: &Value| {
            let mark = if reason["sure"] == true { "" } else { "?" };
            format!(
                "{} from {}{mark}",
                text(&reason["gives"]["name"]),
                text(&reason["place"])
            )
        };
        all.map(one).collect()
    };
    assert_eq!(list("Bob", "day"), ["Rags from the NPC itself"]);
    assert_eq!(list("Bob", "night"), [""; 0]);

    // Of SkyPatcher the last one counts.
    let two = "filterByNpcs=Bob:outfitDefault=Steel\nfilterByNpcs=Bob:outfitDefault=Iron";
    other_mod(&folder, SKYPATCHER, two);
    assert_eq!(
        list("0x900~Skyrim.esm", "day"),
        ["Iron from SkyPatcher: Mod/a.ini, line 2"]
    );
    assert_eq!(
        list("Guard", "day"),
        [
            "Iron from SkyPatcher: Mod/a.ini, line 2?",
            "Steel from SkyPatcher: Mod/a.ini, line 1?",
            "Rags from the NPC itself"
        ]
    );

    // Our own files count too. SPID is asked first, and of SPID the first one counts.
    let rules = json!([{"name": "Iron", "over_others": true, "who": {"npcs": ["Gus"]}, "outfits": ["Iron"]}]);
    let (_, first, _) = write(&folder, rules);
    assert_ne!(first, "");
    for name in [FIRST, LAST] {
        fs::copy(folder.0.join("out").join(name), folder.data().join(name)).unwrap();
    }
    let lines = "Outfit = Steel|ActorTypeNPC|||||50\nOutfit = Rags|ActorTypeNPC\nOutfit = Iron|Bob
        SleepOutfit = Steel|Bob\nItem = Cloak|Bob\nItem = Hood|Bob|||||50";
    other_mod(&folder, "Mod_DISTR.ini", lines);
    let mod_line = |thing: &str, line: &str| format!("{thing} from Mod_DISTR.ini, line {line}");
    assert_eq!(
        list("bob", "day"),
        [mod_line("Steel", "1?"), mod_line("Rags", "2")]
    );
    assert_eq!(list("Bob", "night"), [mod_line("Steel", "4")]);
    assert_eq!(
        list("Bob", "pieces"),
        [mod_line("Cloak", "5"), mod_line("Hood", "6?")]
    );
    assert_eq!(list("Gus", "day"), [format!("Iron from {FIRST}, line 2")]);
    // SPID gives an outfit only in place of another.
    assert_eq!(list("Bare", "day"), [""; 0]);

    for name in ["Tim", "0x932~Skyrim.esm", "Nobody"] {
        let message = format!("Nobody who is surely an adult has the name {name}.\n");
        assert_eq!(why(name), Err(message));
    }
}

#[test]
fn tells_why_for_all_with_the_same_name() {
    let bandit = [text("FULL", "Bandit"), link("DOFT", RAGS)];
    let world = shop()
        .npc(0x932, "One", NORD, &bandit)
        .npc(0x933, "Two", NORD, &bandit)
        .npc(0x934, "Small", CHILD, &bandit);
    let folder = folder("why-all", world);
    let mut program = program(&folder, "why");
    program.arg("bandit");
    let all = printed(program).unwrap();
    let names = all.as_array().unwrap().iter().map(|npc| &npc["editor_id"]);
    assert_eq!(names.collect::<Vec<_>>(), ["One", "Two"]);
}

#[test]
fn says_how_likely_an_outfit_is() {
    let folder = folder("odds", shop());
    // Two do not count, because levels and places are only known in the game.
    let lines = "Outfit = Steel|Bob|||||30\nOutfit = Rags|Bob|||||30\nOutfit = Steel|Gus|||||30
        Outfit = Steel|Bob||5/10|||50\nOutfit = Steel|Bob|SomePlace\nSleepOutfit = Steel|Bob|||||90";
    other_mod(&folder, "Mod_DISTR.ini", lines);
    let mut rules = iron();
    let plan = run(&folder, "plan", Some(rules.clone())).unwrap();
    assert_eq!(told(&plan).0, ["Bob: Iron", "Gus: Iron"]);
    let chances = |plan: &Value| [0, 1].map(|npc| plan["npcs"][npc]["chance"].clone());
    assert_eq!(chances(&plan), [json!(49), json!(70)]);
    let end = "by chance, and those win most of the time. People with that:";
    assert_eq!(
        problems(&plan),
        [format!(
            "Rule \"All\": Another mod also gives clothes {end} 1 of 2."
        )]
    );

    let mut program = program(&folder, "why");
    program.arg("Bob");
    let why = printed(program).unwrap();
    let chances_of = |key: &str| -> Vec<Value> {
        let all = why[0][key].as_array().unwrap().iter();
        all.map(|reason| reason["chance"].clone()).collect()
    };
    let day = [
        json!(30.0),
        json!(30.0),
        json!(null),
        json!(null),
        json!(null),
    ];
    assert_eq!(chances_of("day"), day);
    assert_eq!(chances_of("night"), [json!(90.0)]);

    rules[0]["over_others"] = true.into();
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    assert_eq!(chances(&plan), [json!(null), json!(null)]);
    assert_eq!(problems(&plan), [""; 0]);

    let night = json!([{"name": "Night", "sleep_outfits": ["Rags"], "who": {"npcs": ["Bob"]}}]);
    let plan = run(&folder, "plan", Some(night)).unwrap();
    assert_eq!(plan["npcs"][0]["chance"], 10);
    assert_eq!(
        problems(&plan),
        [format!(
            "Rule \"Night\": Another mod also gives clothes for the night {end} 1 of 1."
        )]
    );
}

#[test]
fn says_if_a_name_is_something_else() {
    let who = json!({"factions": ["SomePlace", "BanditFaction"], "races": ["Iron", "NordRace"]});
    let plan = run(
        &folder("kinds", town()),
        "plan",
        Some(json!([rule("A", who, &["Iron"])])),
    )
    .unwrap();
    let expected = [
        "Rule \"A\": Iron is no race.",
        "Rule \"A\": SomePlace is no faction.",
    ];
    assert_eq!(problems(&plan), expected);
    assert_eq!(told(&plan).0, ["Bob: Iron"]);
}

const PLUGIN: &str = "Atrium clothing.esp";
const WARDROBE: &str = "Wardrobe.esp";

/// A mod that only brings single pieces: name, slots, and the addon with its meshes.
fn wardrobe(pieces: &[(&str, u32, u32)]) -> Made {
    let own = |id: u32| 0x0100_0000 | id;
    let mesh = |kind| text(kind, "a.nif");
    let nord = || link("RNAM", NORD);
    let mut world = Made::new(LIGHT, &["Skyrim.esm"])
        .record(
            "ARMA",
            own(0x801),
            "Both",
            &[nord(), mesh("MOD2"), mesh("MOD3")],
        )
        .record("ARMA", own(0x802), "Women", &[nord(), mesh("MOD3")]);
    for ((name, slots, addon), id) in pieces.iter().zip(0x810..) {
        // Each has an addon of its own, or they would look the same.
        let meshes: &[&str] = if *addon == 0x802 {
            &["MOD3"]
        } else {
            &["MOD2", "MOD3"]
        };
        let meshes = meshes.iter().map(|kind| mesh(kind));
        let fields: Vec<_> = [nord()].into_iter().chain(meshes).collect();
        world = world.record("ARMA", own(id + 0x100), "", &fields);
        let fields = [link("BOD2", *slots), link("MODL", own(id + 0x100))];
        world = world.record("ARMO", own(id), name, &fields);
    }
    world
}

const BOTH: u32 = 0x801;
const WOMEN: u32 = 0x802;

/// Bob, Gus and 60 more, with a mod of single pieces.
fn with_wardrobe(test: &str, pieces: &[(&str, u32, u32)]) -> Folder {
    let mut world = town();
    for id in 0..60 {
        world = world.man(0xA00 + id, &format!("Man{id}"), BANDITS);
    }
    let ann = [base(1, 0), link("RNAM", NORD), link("DOFT", RAGS)];
    let world = world.record("NPC_", 0xB00, "Ann", &ann);
    let folder = Folder::new(&format!("clothing-{test}"));
    let mod_ = wardrobe(pieces).bytes();
    folder.plugins(&[("Skyrim.esm", world.bytes()), (WARDROBE, mod_)]);
    folder
}

fn combined(names: &[&str]) -> Value {
    json!([{"name": "Mix", "combine": names}])
}

/// Makes our plugin active, as Atrium does after `write`.
fn install_ours(folder: &Folder) {
    let list = fs::read_to_string(folder.list()).unwrap();
    if !list.contains(PLUGIN) {
        fs::write(folder.list(), format!("{list}*{PLUGIN}\r\n")).unwrap();
    }
    for name in [PLUGIN, FIRST, LAST] {
        fs::copy(folder.0.join("out").join(name), folder.data().join(name)).unwrap();
    }
}

/// Who gets which outfit.
fn looks(plan: &Value) -> Vec<(String, String, Vec<String>)> {
    let npcs = plan["npcs"].as_array().unwrap().iter();
    let text = |value: &Value| value.as_str().unwrap().to_string();
    let look = |npc: &Value| {
        let pieces = text(&npc["gets"]["name"]);
        let pieces = pieces.split(", ").map(str::to_string).collect();
        (text(&npc["name"]), text(&npc["gets"]["id"]), pieces)
    };
    npcs.map(look).collect()
}

const PIECES: [(&str, u32, u32); 9] = [
    ("RedCoat", 0x4, BOTH),
    ("BlueCoat", 0x4, BOTH),
    // A dress with sleeves, which leaves no room for gloves.
    ("Dress", 0x4 | 0x8, BOTH),
    ("Shoes", 0x80, BOTH),
    ("Sandals", 0x80, BOTH),
    ("Gloves", 0x8, BOTH),
    ("Hat", 0x2, BOTH),
    ("Hood", 0x1 | 0x2, BOTH),
    ("Shield", 0x200, BOTH),
];

/// Who chooses by pictures does not know what is a whole outfit.
#[test]
fn a_single_piece_can_be_the_outfit_of_somebody() {
    let mut pieces = PIECES.to_vec();
    pieces.extend([("RedShoes", 0x80, BOTH), ("Suit", 0x4 | 0x80, BOTH)]);
    let folder = with_wardrobe("single", &pieces);
    let gets = |outfits: &[&str]| {
        let rules = json!([rule("For Bob", json!({"npcs": ["Bob"]}), outfits)]);
        let plan = run(&folder, "plan", Some(rules)).unwrap();
        assert_eq!(problems(&plan), [""; 0]);
        looks(&plan).remove(0).2
    };
    // Nothing on hands or head that nobody asked for, and the shoes that go with it by name.
    assert_eq!(gets(&["RedCoat"]), ["RedCoat", "RedShoes"]);
    let blue = gets(&["BlueCoat"]);
    assert_eq!((&*blue[0], blue.len()), ("BlueCoat", 2));
    assert_eq!(gets(&["Suit"]), ["Suit"]);
    assert_eq!(gets(&["Steel"]), ["Steel"]);
    // One of several, each as a whole.
    assert!(["RedCoat", "Steel"].contains(&&*gets(&["RedCoat", "Steel"])[0]));
}

/// A cloak from the pictures is not one more outfit, but goes over the others.
#[test]
fn what_is_picked_by_hand_is_worn_together() {
    let mut pieces = PIECES.to_vec();
    pieces.extend([("Cloak", 1 << 16, BOTH), ("Cape", 1 << 16, BOTH)]);
    pieces.extend([("WomensCloak", 1 << 16, WOMEN), ("Gown", 0x4, WOMEN)]);
    let folder = with_wardrobe("by-hand", &pieces);
    let gets = |uniform: bool, outfits: &[&str]| {
        let who = json!({"factions": ["BanditFaction"]});
        let rule = json!({"name": "A", "who": who, "outfits": outfits, "uniform": uniform});
        let plan = run(&folder, "plan", Some(json!([rule]))).unwrap();
        assert_eq!(problems(&plan), [""; 0]);
        let looks = looks(&plan);
        assert_eq!(looks.len(), 61);
        let looks = looks.into_iter().map(|look| look.2.join(" "));
        looks
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
    };
    let shoes = |clothes: &str| ["Sandals", "Shoes"].map(|shoes| clothes.replace("Shoes", shoes));
    // Whatever else there is, and whether the colours go together or not.
    assert_eq!(
        gets(false, &["RedCoat", "Hat", "Cloak"]),
        shoes("RedCoat Shoes Hat Cloak")
    );
    // Over an outfit of the game, and always one of the two.
    let iron = ["Boots Coat Cape", "Boots Coat Cloak"];
    assert_eq!(gets(false, &["Iron", "Cloak", "Cape"]), iron);
    let all = gets(false, &["Iron", "RedCoat", "Cloak"]);
    let [sandals, shoes] = shoes("RedCoat Shoes Cloak");
    assert_eq!(all, [iron[1], &sandals, &shoes]);
    // No man has a turn with the gown.
    assert_eq!(gets(false, &["Gown", "Iron", "Cloak"]), [iron[1]]);
    // A uniform is the same for all.
    assert_eq!(gets(true, &["Iron", "RedCoat", "Cloak"]).len(), 1);
    // One of a whole mod does not take the place of the one that was picked.
    let who = json!({"factions": ["BanditFaction"]});
    let mut mixed = rule("A", who.clone(), &["RedCoat", "Cape"]);
    mixed["combine"] = json!([WARDROBE]);
    for look in looks(&run(&folder, "plan", Some(json!([mixed]))).unwrap()) {
        assert!(look.2.iter().any(|piece| piece == "Cape"), "{look:?}");
    }
    // An outfit that has it already stays as it is, and is no way to one without it.
    // Rags with boots are the same as "Iron".
    assert_eq!(gets(false, &["Iron", "Rags", "Boots"]), ["Iron"]);
    // Whom the cloak does not fit still gets the outfit, and without a cloak it is as before.
    assert_eq!(gets(false, &["Iron", "WomensCloak"]), ["Iron"]);
    assert_eq!(gets(false, &["Iron", "Steel"]), ["Iron", "Steel"]);
    // Also what the dice give to others who are made from the same record.
    spid(&folder, [7, 3, 0]);
    let rules = json!([rule("A", who, &["Iron", "RedCoat", "Cloak", "Cape"])]);
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    let all = by_luck(&plan, "Man1");
    let is_one = |look: &String| look.ends_with("Cloak") || look.ends_with("Cape");
    assert!(all.len() > 2 && all.iter().all(is_one), "{all:?}");
    assert!(all.iter().any(|look| look.starts_with("Boots")), "{all:?}");
    // The dice do not give a woman what a man has, who gets no cloak.
    let rules = json!([rule("A", json!({}), &["Iron", "RedCoat", "WomensCloak"])]);
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    assert!(!by_luck(&plan, "Man1").is_empty());
    let all = by_luck(&plan, "Ann");
    assert!(
        all.iter().all(|look| look.ends_with("WomensCloak")),
        "{all:?}"
    );
}

/// Else Atrium would always say that something is not saved yet.
#[test]
fn a_second_run_chooses_the_same() {
    let folder = with_wardrobe("second", &PIECES);
    let rules = |combine: &[&str]| json!([{"name": "Mix", "outfits": ["Steel", "Iron", "Rags"], "combine": combine}]);
    let files = |rules: Value| {
        write(&folder, rules);
        let files = [PLUGIN, FIRST, LAST].map(|name| fs::read(folder.0.join("out").join(name)));
        install_ours(&folder);
        files.map(Result::unwrap)
    };
    // The outfits of another list have taken some of the numbers already.
    files(rules(&["Dress", "Sandals", "Hat"]));
    let first = files(rules(&[WARDROBE]));
    assert!(files(rules(&[WARDROBE])) == first);
}

#[test]
fn combines_single_pieces_into_outfits() {
    let folder = with_wardrobe("combine", &PIECES);
    let (plan, first, last) = write(&folder, combined(&[WARDROBE]));
    assert_eq!(problems(&plan), [""; 0]);
    // Nobody knows the outfits of ours before they are there, so the pieces are named too.
    let choices = run(&folder, "choices", None).unwrap();
    let known = choices["pieces"].as_array().unwrap();
    for npc in plan["npcs"].as_array().unwrap() {
        let pieces = npc["gets"]["pieces"].as_array().unwrap().iter();
        let name = |id: &Value| known.iter().find(|one| one["id"] == *id).unwrap()["name"].clone();
        let names: Vec<_> = pieces
            .map(|id| name(id).as_str().unwrap().to_string())
            .collect();
        assert_eq!(npc["gets"]["name"], names.join(", "));
    }
    let looks = looks(&plan);
    assert_eq!((looks.len(), &*first), (63, ""));
    let slots = |name: &String| PIECES.iter().find(|piece| piece.0 == name).unwrap().1;
    for (name, id, pieces) in &looks {
        let all: u32 = pieces.iter().map(slots).sum();
        // Nothing twice in one place, and always something for body and feet.
        assert_eq!(
            pieces.iter().map(slots).fold(0, |a, b| a | b),
            all,
            "{name}"
        );
        assert_eq!(all & 0x84, 0x84, "{name}");
        assert!(id.ends_with("~Atrium clothing.esp"));
        assert!(!pieces.contains(&"Shield".to_string()));
    }
    let different: HashSet<_> = looks.iter().map(|look| &look.1).collect();
    let made: HashSet<_> = looks.iter().map(|look| &look.2).collect();
    assert_eq!(different.len(), made.len());
    assert!(made.len() > 15, "{}", made.len());
    for piece in [
        "RedCoat", "BlueCoat", "Dress", "Shoes", "Sandals", "Gloves", "Hat", "Hood",
    ] {
        let has = |look: &&(_, _, Vec<String>)| look.2.contains(&piece.to_string());
        let count = looks.iter().filter(has).count();
        assert!((1..63).contains(&count), "{piece}: {count}");
    }
    let ours = json!({"name": PLUGIN, "outfits": made.len(), "needs": [WARDROBE]});
    assert_eq!(plan["plugin"], ours);
    assert_eq!(last.lines().count(), made.len());

    // Without the plugin, SPID would skip our lines.
    let list = fs::read_to_string(folder.list()).unwrap();
    install_ours(&folder);
    fs::write(folder.list(), &list).unwrap();
    other_mod(&folder, "SKSE/Plugins/po3_SpellPerkItemDistributor.dll", "");
    let faults = run(&folder, "check", None).unwrap().to_string();
    assert!(faults.contains("Atrium clothing.esp"), "{faults}");
    // The game sees the same outfits as the plan.
    install_ours(&folder);
    let mut program = program(&folder, "why");
    program.arg("Bob");
    let why = printed(program).unwrap();
    let bob = looks.iter().find(|look| look.0 == "Bob").unwrap();
    assert_eq!(why[0]["day"][0]["gives"]["name"], bob.2.join(", "));
    assert_eq!(why[0]["day"][0]["gives"]["id"], bob.1);
    // And nothing of ours is offered as an outfit of others.
    let choices = run(&folder, "choices", None).unwrap();
    assert!(!choices["outfits"].to_string().contains("Atrium"));
    assert!(!choices["mods"].to_string().contains("Atrium"));
}

#[test]
fn an_outfit_of_ours_keeps_its_id() {
    let folder = with_wardrobe("combine-again", &PIECES);
    let mut before = write(&folder, combined(&[WARDROBE]));
    install_ours(&folder);
    before.0["changes"] = json!({});
    assert_eq!(write(&folder, combined(&[WARDROBE])), before);

    // Without the hood, those who had none keep theirs.
    let names = [
        "RedCoat", "BlueCoat", "Dress", "Shoes", "Sandals", "Gloves", "Hat",
    ];
    let after = looks(&write(&folder, combined(&names)).0);
    let mut kept = 0;
    let used: HashSet<_> = looks(&before.0)
        .into_iter()
        .map(|look| (look.1, look.2))
        .collect();
    for (old, new) in looks(&before.0).into_iter().zip(&after) {
        assert_eq!(old.0, new.0);
        if old.2.contains(&"Hood".to_string()) {
            // What is new has a new ID, because the old one stands in the save.
            let known = used.iter().find(|(id, _)| *id == new.1);
            assert!(known.is_none_or(|(_, pieces)| *pieces == new.2));
        } else {
            assert_eq!(old, *new);
            kept += 1;
        }
    }
    assert!((1..63).contains(&kept));

    // An old plugin would stop the game without the mod that it needs.
    let (plan, ..) = write(&folder, iron());
    assert_eq!(plan["plugin"], json!(null));
    assert!(!folder.0.join("out").join(PLUGIN).exists());
}

#[test]
fn a_man_gets_nothing_that_is_only_for_women() {
    let pieces = [
        ("Top", 0x4, WOMEN),
        ("Shoes", 0x80, BOTH),
        ("Skirt", 1 << 19, WOMEN),
    ];
    let folder = with_wardrobe("combine-women", &pieces);
    let plan = run(&folder, "plan", Some(combined(&[WARDROBE]))).unwrap();
    // Men keep their own coat.
    for (name, _, pieces) in looks(&plan) {
        let expected = if name == "Ann" {
            &["Top", "Shoes", "Skirt"][..]
        } else {
            &["Coat", "Shoes"]
        };
        assert_eq!(pieces, expected, "{name}");
    }
    assert_eq!(looks(&plan).len(), 63);
    let plan = run(&folder, "plan", Some(combined(&["Top", "Skirt"]))).unwrap();
    assert_eq!(told(&plan).0, ["Ann: Top, Skirt"]);
    let why = "has a race or sex that none of these is made for";
    assert!(told(&plan).1.contains(&format!("Bob: {why}")));

    // The same for a piece, or an outfit of another mod.
    let rules = json!([{"name": "Piece", "pieces": ["Skirt"]}]);
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    assert_eq!(told(&plan).0, ["Ann: Skirt"]);
    let items = |all: &[u32]| {
        let all = all.iter().flat_map(|id| id.to_le_bytes());
        field("INAM", &all.collect::<Vec<_>>())
    };
    let outfits = Made::new(LIGHT, &["Skyrim.esm", WARDROBE])
        .record(
            "OTFT",
            0x0200_0800,
            "WithTop",
            &[items(&[0x0100_0810, BOOTS])],
        )
        .record(
            "OTFT",
            0x0200_0801,
            "WithSkirt",
            &[items(&[0x832, 0x0100_0812])],
        );
    fs::write(folder.data().join("Outfits.esp"), outfits.bytes()).unwrap();
    let list = fs::read_to_string(folder.list()).unwrap();
    fs::write(folder.list(), list + "*Outfits.esp\r\n").unwrap();
    let plan = |outfit| {
        run(
            &folder,
            "plan",
            Some(json!([rule("A", json!({}), &[outfit])])),
        )
        .unwrap()
    };
    assert_eq!(told(&plan("WithTop")).0, ["Ann: WithTop"]);
    // Without the skirt he still has a coat.
    assert_eq!(told(&plan("WithSkirt")).0.len(), 63);
}

#[test]
fn pieces_without_a_body_go_with_the_own_clothes() {
    let cloak = ("Cloak", 1 << 16, BOTH);
    let pieces = [
        cloak,
        ("Shoes", 0x80, BOTH),
        ("Robe", 0x4 | 0x80, BOTH),
        ("LongHood", 0x2 | 0x80, BOTH),
    ];
    let folder = with_wardrobe("combine-own", &pieces);
    // The boots of the game get a mesh here.
    let boots = [link("RNAM", NORD), text("MOD2", "a.nif")];
    let mut world = with_boots(town()).record("ARMA", 0x833, "", &boots);
    world = world.npc(0x903, "Eve", NORD, &[member(BANDITS)]);
    fs::write(folder.data().join("Skyrim.esm"), world.bytes()).unwrap();
    let get = |names: &[&str]| {
        let plan = run(&folder, "plan", Some(combined(names))).unwrap();
        (told(&plan).0, told(&plan).1)
    };
    let why = "Eve: has no outfit, and SPID gives one only in place of another";
    // Everybody gets it if there is nothing else. What was in the same place goes, and the sword stays.
    let all = |bob: &str, gus: &str, tom: &str, zoe: &str| {
        let all = [
            format!("Bob: {bob}"),
            format!("Gus: {gus}"),
            format!("Tom: {tom}"),
            format!("Zoe: {zoe}"),
        ];
        (all.to_vec(), vec![why.to_string()])
    };
    let cloaks = all(
        "Coat, Cloak",
        "Coat, Cloak",
        "Boots, Coat, Sword, Cloak",
        "Overall, Cloak",
    );
    assert_eq!(get(&["Cloak"]), cloaks);
    let mut shoes = all("Coat, Shoes", "Coat, Shoes", "Coat, Sword, Shoes", "");
    shoes.0.pop();
    // The overall has its own shoes, and nobody should lose it for others.
    shoes
        .1
        .push("Zoe: none of these pieces fits their race, sex and clothes".into());
    let sorted = |(gets, mut not): (Vec<String>, Vec<String>)| {
        not.sort();
        (gets, not)
    };
    assert_eq!(sorted(get(&["Shoes"])), shoes);
    // What Tom wears already is nothing new.
    let mut boots = all("Boots, Coat", "Boots, Coat", "", "");
    boots.0.truncate(2);
    let why = |who| format!("{who}: none of these pieces fits their race, sex and clothes");
    boots.1.extend(["Tom", "Zoe"].map(why));
    assert_eq!(sorted(get(&["0x801~Skyrim.esm"])), boots);
    let tom = |names: &[&str]| {
        get(names)
            .0
            .into_iter()
            .find(|line| line.starts_with("Tom"))
    };
    let both = tom(&["0x801~Skyrim.esm", "Cloak"]);
    assert_eq!(both.unwrap(), "Tom: Boots, Coat, Sword, Cloak");
}

/// Tom has boots, a sword and something for wolves too, and Zoe something in one piece, picked from a list.
fn with_boots(world: Made) -> Made {
    let items = |all: &[u32]| {
        let all = all.iter().flat_map(|id| id.to_le_bytes());
        field("INAM", &all.collect::<Vec<_>>())
    };
    let overall = [link("BOD2", 0x4 | 0x80), link("MODL", 0x830)];
    let entry = field(
        "LVLO",
        &[&[1, 0, 0, 0][..], &0x836_u32.to_le_bytes(), &[1, 0, 0, 0]].concat(),
    );
    world
        .record("ARMO", 0x836, "Overall", &overall)
        .record("LVLI", 0x837, "Overalls", &[entry])
        .record("WEAP", 0x838, "Sword", &[])
        .record(
            "OTFT",
            0x839,
            "TomsOutfit",
            &[items(&[0x832, BOOTS, 0x838, 0x834])],
        )
        .record("OTFT", 0x83A, "ZoesOutfit", &[items(&[0x837])])
        .npc(0x901 + 0x10, "Tom", NORD, &[link("DOFT", 0x839)])
        .npc(0x902 + 0x10, "Zoe", NORD, &[link("DOFT", 0x83A)])
}

/// SPID refuses a whole outfit for one piece that is not made for the race.
#[test]
fn own_clothes_of_two_races_go_without_what_only_fits_one() {
    let race = [race_data(false, 1.0), link("KWDA", PEOPLE)];
    let mut world = town().record("RACE", 0x851, "OrcRace", &race);
    for (id, name, slots, races) in [
        (0x9C0, "Shirt", 0x4, &[NORD, 0x851][..]),
        (0x9C1, "Cloak", 1 << 16, &[NORD, 0x851]),
        (0x9C2, "NordBoots", 0x80, &[NORD]),
    ] {
        let mut mesh = vec![link("RNAM", races[0]), text("MOD2", "a.nif")];
        mesh.extend(races[1..].iter().map(|race| link("MODL", *race)));
        world = world.record("ARMA", id + 0x10, "", &mesh);
        let piece = [link("BOD2", slots), link("MODL", id + 0x10)];
        world = world.record("ARMO", id, name, &piece);
    }
    world = outfit(world, 0x9E0, "Work", &[0x9C0, 0x9C2]);
    for (id, name, race) in [(0x9F0, "Olaf", NORD), (0x9F1, "Ulf", 0x851)] {
        world = world.npc(id, name, race, &[link("DOFT", 0x9E0)]);
    }
    // The game picks one of them for the guard.
    let world = world.list(0x930, "OlafOrUlf", &[0x9F0, 0x9F1]);
    let guard = picked("Guard", TRAITS | INVENTORY, GUARDS);
    let folder = folder("two-races", world.flagged("NPC_", 0x931, 0, &guard));
    let gets = |who: Value| {
        let rules = json!([{"name": "Cloak", "who": who, "combine": ["Cloak"]}]);
        told(&run(&folder, "plan", Some(rules)).unwrap()).0
    };
    let two = gets(json!({"npcs": ["Olaf", "Ulf"]}));
    assert_eq!(two, ["Olaf: Shirt, Cloak, NordBoots", "Ulf: Shirt, Cloak"]);
    let guards = gets(json!({"factions": ["GuardFaction"]}));
    assert_eq!(guards, ["Gus: Coat, Cloak", "Guard: Shirt, Cloak"]);
}

#[test]
fn says_what_cannot_be_combined() {
    let pieces = [
        ("Coat1", 0x4, BOTH),
        ("ChildCoat", 0x4, BOTH),
        ("Nowhere", 0, BOTH),
    ];
    let folder = with_wardrobe("combine-wrong", &pieces);
    let names = [
        "Gone.esp",
        "Gone",
        "ChildCoat",
        "Nowhere",
        "Skyrim.esm",
        "Coat1",
        "Iron",
    ];
    let plan = run(&folder, "plan", Some(combined(&names))).unwrap();
    assert_eq!(plan["gone"][0]["needs"], json!(["Gone.esp"]));
    let expected = [
        "The piece Gone is not there.",
        "The piece ChildCoat is for children.",
        "The piece Nowhere is for no place of the body.",
        "The piece Iron is not there.",
    ];
    assert_eq!(
        problems(&plan),
        expected.map(|text| format!("Rule \"Mix\": {text}"))
    );
    let all = run(&folder, "plan", Some(combined(&[WARDROBE]))).unwrap();
    for look in looks(&plan).into_iter().chain(looks(&all)) {
        assert_eq!(look.2, ["Coat1"]);
    }

    // Of two that look the same only one counts, best without magic.
    let magic = Made::new(0, &["Skyrim.esm"])
        .record(
            "ARMA",
            0x0100_0801,
            "",
            &[link("RNAM", NORD), text("MOD2", "a.nif")],
        )
        .record("ARMO", 0x0100_0802, "Magic", &coat(true))
        .record("ARMO", 0x0100_0803, "Plain", &coat(false))
        .record("ARMO", 0x0100_0804, "Magic2", &coat(true));
    folder.plugins(&[("Skyrim.esm", town().bytes()), ("Magic.esp", magic.bytes())]);
    let plan = run(&folder, "plan", Some(combined(&["Magic.esp"]))).unwrap();
    assert_eq!(told(&plan).0, ["Bob: Plain", "Gus: Plain"]);
}

fn coat(magic: bool) -> Vec<Vec<u8>> {
    let mut coat = vec![link("BOD2", 0x4), link("MODL", 0x0100_0801)];
    if magic {
        coat.push(link("EITM", 0x123));
    }
    coat
}

#[test]
fn says_if_there_is_no_room_for_all_outfits() {
    let mut world = town();
    // Each has a coat of its own.
    for id in 0..2100_u32 {
        let coat = [link("BOD2", 0x4), link("MODL", 0x830)];
        world = world
            .record("ARMO", 0x2000 + id, "", &coat)
            .record("OTFT", 0x3000 + id, "", &[link("INAM", 0x2000 + id)])
            .npc(0x4000 + id, "Man", NORD, &[link("DOFT", 0x3000 + id)]);
    }
    let folder = Folder::new("clothing-full");
    let cloak = wardrobe(&[("Cloak", 1 << 16, BOTH)]).bytes();
    folder.plugins(&[("Skyrim.esm", world.bytes()), (WARDROBE, cloak)]);
    let plan = run(&folder, "plan", Some(combined(&[WARDROBE]))).unwrap();
    // Bob and Gus have the same.
    let why = "There is no room for 53 of the outfits made of single pieces.";
    assert!(
        problems(&plan)[0].starts_with(why),
        "{}",
        problems(&plan)[0]
    );
    assert_eq!(plan["plugin"]["outfits"], 2048);
}

/// With all ten looks for each it would be too many.
#[test]
fn makes_fewer_different_outfits_if_there_is_little_room() {
    let mut world = town();
    for id in 0..700_u32 {
        let coat = [link("BOD2", 0x4), link("MODL", 0x830)];
        world = world.record("ARMO", 0x2000 + id, "", &coat).record(
            "OTFT",
            0x3000 + id,
            "",
            &[link("INAM", 0x2000 + id)],
        );
        for man in 0..5 {
            let own = link("DOFT", 0x3000 + id);
            world = world.npc(0x4000 + id * 5 + man, "Man", NORD, &[own]);
        }
    }
    let folder = Folder::new("clothing-little-room");
    let pieces = [0x20, 0x40, 0x1000, 1 << 15, 1 << 16].map(|slots| ("Thing", slots, BOTH));
    let mod_ = wardrobe(&pieces).bytes();
    folder.plugins(&[("Skyrim.esm", world.bytes()), (WARDROBE, mod_)]);
    let plan = run(&folder, "plan", Some(combined(&[WARDROBE]))).unwrap();
    assert_eq!(problems(&plan), [""; 0]);
    assert_eq!(looks(&plan).len(), 3502);
    let count = plan["plugin"]["outfits"].as_u64().unwrap();
    assert!((1000..=2048).contains(&count), "{count}");
}

#[test]
fn leaves_out_mods_whose_name_cannot_stand_in_our_plugin() {
    let folder = with_wardrobe("combine-letters", &PIECES);
    let name = "Kläder.esp";
    fs::rename(folder.data().join(WARDROBE), folder.data().join(name)).unwrap();
    let list = fs::read_to_string(folder.list()).unwrap();
    fs::write(folder.list(), list.replace(WARDROBE, name)).unwrap();
    let plan = run(&folder, "plan", Some(combined(&[name]))).unwrap();
    let why = "cannot be combined, because its name has special letters.";
    assert!(problems(&plan)[0].contains(why));
    assert_eq!(looks(&plan).len(), 0);
    let one = json!([{"name": "One", "outfits": ["RedCoat"]}]);
    assert_eq!(looks(&run(&folder, "plan", Some(one)).unwrap()).len(), 0);

    // Nor can what somebody has on from such a mod, and that should not get lost.
    let cloak = wardrobe(&[("Cloak", 1 << 16, BOTH)]).bytes();
    fs::write(folder.data().join(WARDROBE), cloak).unwrap();
    let theirs = Made::new(LIGHT, &["Skyrim.esm", name])
        .record("OTFT", 0x0200_0800, "", &[link("INAM", 0x0100_0810)])
        .npc(0x0200_0801, "Kim", NORD, &[link("DOFT", 0x0200_0800)]);
    fs::write(folder.data().join("Kim.esp"), theirs.bytes()).unwrap();
    let list = fs::read_to_string(folder.list()).unwrap();
    fs::write(folder.list(), format!("{list}*{WARDROBE}\r\n*Kim.esp\r\n")).unwrap();
    let plan = run(&folder, "plan", Some(combined(&["Cloak"]))).unwrap();
    assert_eq!(looks(&plan).len(), 63);
    let why = "Kim: none of these pieces fits their race, sex and clothes";
    assert_eq!(told(&plan).1, [why]);
}

#[test]
fn the_body_comes_first() {
    // Gloves would leave no room for the only dress.
    let pieces = [
        ("Gloves", 0x8, BOTH),
        ("Dress", 0x4 | 0x8, BOTH),
        ("Mittens", 0x8, BOTH),
    ];
    let folder = with_wardrobe("combine-body", &pieces);
    let plan = run(&folder, "plan", Some(combined(&[WARDROBE]))).unwrap();
    assert_eq!(looks(&plan).len(), 63);
    for look in looks(&plan) {
        assert_eq!(look.2, ["Dress"]);
    }
}

#[test]
fn combines_only_for_those_who_have_no_rule_before() {
    let folder = with_wardrobe("combine-order", &PIECES);
    let guards = json!({"factions": ["GuardFaction"]});
    let rules = json!([
        {"name": "Ring", "pieces": ["Boots"]},
        rule("Guards", guards, &["Iron"]),
        {"name": "Mix", "combine": [WARDROBE]},
    ]);
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    let ours = |look: &&(String, String, _)| look.1.contains(PLUGIN);
    let looks = looks(&plan);
    assert_eq!(looks.iter().filter(ours).count(), 62);
    let gus = looks.iter().find(|look| look.0 == "Gus").unwrap();
    assert_eq!(gus.2, ["Iron"]);
}

#[test]
fn those_who_keep_their_clothes_have_fewer_looks() {
    let places = [0x20, 0x40, 0x1000, 1 << 15, 1 << 16];
    let names = ["Amulet", "Ring", "Circlet", "Scarf", "Cloak"];
    let pieces: Vec<_> = names
        .iter()
        .zip(places)
        .map(|(name, slots)| (*name, slots, BOTH))
        .collect();
    let folder = with_wardrobe("combine-few", &pieces);
    let plan = run(&folder, "plan", Some(combined(&[WARDROBE]))).unwrap();
    assert_eq!(looks(&plan).len(), 63);
    let count = plan["plugin"]["outfits"].as_u64().unwrap();
    // There is only room for 2048, and many have an outfit of their own.
    assert!((4..=10).contains(&count), "{count}");
}

/// The game picks a man or a woman, or somebody with other clothes.
#[test]
fn a_look_fits_all_that_the_game_may_pick() {
    let ann = [base(1, 0), link("RNAM", NORD), link("DOFT", IRON)];
    let own = [link("DOFT", RAGS)];
    let from = |parts, more: &[Vec<u8>]| {
        [
            &[base(0, parts), link("RNAM", NORD), link("TPLT", 0x910)][..],
            more,
        ]
        .concat()
    };
    let world = town()
        .record("NPC_", 0x902, "Ann", &ann)
        .list(0x910, "List", &[0x900, 0x902])
        .record("NPC_", 0x911, "AnySex", &from(TRAITS, &own))
        .record("NPC_", 0x912, "AnyClothes", &from(INVENTORY, &own));
    let folder = Folder::new("clothing-combine-picks");
    let pieces = [
        ("Top", 0x4, WOMEN),
        ("Robe", 0x4, BOTH),
        ("Cloak", 1 << 16, BOTH),
    ];
    folder.plugins(&[
        ("Skyrim.esm", world.bytes()),
        (WARDROBE, wardrobe(&pieces).bytes()),
    ]);
    let get = |npc: &str, names: &[&str]| {
        let rules = json!([{"name": "A", "who": {"npcs": [npc]}, "combine": names}]);
        told(&run(&folder, "plan", Some(rules)).unwrap()).0
    };
    assert_eq!(get("Ann", &["Top"]), ["Ann: Top"]);
    assert_eq!(get("AnySex", &["Top"]), [""; 0]);
    assert_eq!(get("AnySex", &["Robe", "Top"]), ["AnySex: Robe"]);
    assert_eq!(get("AnyClothes", &["Robe"]), ["AnyClothes: Robe"]);
    // What it would keep is not known.
    assert_eq!(get("AnyClothes", &["Cloak"]), [""; 0]);
}

/// Older versions of SPID left people naked then.
#[test]
fn gives_nobody_what_they_wear_already_because_of_their_template() {
    let own = [
        base(0, FACTIONS),
        link("RNAM", NORD),
        link("TPLT", 0x900),
        link("DOFT", IRON),
    ];
    let folder = folder("already", town().record("NPC_", 0x902, "Tim", &own));
    let (plan, _, last) = write(&folder, iron());
    assert_eq!(told(&plan).0, ["Bob: Iron", "Gus: Iron"]);
    assert_eq!(told(&plan).1, ["Tim: wears it already"]);
    assert!(last.contains("-0x902~Skyrim.esm"), "{last}");
}

/// Rolf lives in a town, Tom is in its prison, and Bob is a bandit.
fn groups_of(world: Made) -> Made {
    let both = [link("DOFT", RAGS), member(BANDITS), member(0x950)];
    world
        .record("FACT", 0x950, "TownNewPlaceFaction", &[])
        .record("FACT", 0x951, "TownNewPlacePrisonerFaction", &[])
        .record("FACT", 0x952, "JobJarlFaction", &[])
        .record("FACT", 0x953, "NewTownFaction", &[])
        .man(0x960, "Rolf", 0x950)
        .man(0x961, "Tom", 0x951)
        .man(0x962, "Jarl", 0x952)
        .man(0x963, "Kim", 0x953)
        .npc(0x964, "Max", NORD, &both)
}

#[test]
fn a_rule_can_name_a_group() {
    let folder = folder("groups", groups_of(town()));
    let who = |names: &[&str]| {
        let rules = json!([rule("A", json!({"groups": names}), &["Iron"])]);
        run(&folder, "plan", Some(rules)).unwrap()
    };
    assert_eq!(told(&who(&["Bandits"])).0, ["Bob: Iron", "Max: Iron"]);
    // Also the towns of mods.
    assert_eq!(told(&who(&["townspeople"])).0, ["Rolf: Iron", "Max: Iron"]);
    let two = ["Jarls and stewards", "Bandits"];
    assert_eq!(told(&who(&two)).0, ["Bob: Iron", "Jarl: Iron", "Max: Iron"]);
    // Like the other lists, it has to fit as well.
    let both = json!([rule(
        "A",
        json!({"groups": ["Bandits"], "factions": ["TownNewPlaceFaction"]}),
        &["Iron"]
    )]);
    let both = run(&folder, "plan", Some(both)).unwrap();
    assert_eq!(told(&both).0, ["Max: Iron"]);
    // A group that is not in this game is for nobody, and not for everybody.
    for name in ["Vampires", "Nobody knows"] {
        assert_eq!(told(&who(&[name])).0, [""; 0]);
    }
    let missing = "Rule \"A\": There is no group with the name Nobody knows.";
    assert_eq!(problems(&who(&["Nobody knows"]))[0], missing);
    assert_eq!(
        problems(&who(&["Vampires"])),
        ["Rule \"A\": Nobody fits it, so it does nothing."]
    );
    let rules = json!([{"name": "A", "outfits": ["Iron"], "except": {"groups": ["Bandits", "Townspeople"]}}]);
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    assert_eq!(
        told(&plan).0,
        ["Gus: Iron", "Tom: Iron", "Jarl: Iron", "Kim: Iron"]
    );
}

/// Three mods beside the game: one with outfits, one with pieces, one with nothing for men.
fn shop_of_mods(test: &str) -> Folder {
    let folder = folder(test, groups_of(town()));
    let own = |id: u32| 0x0100_0000 | id;
    let items = |all: &[u32]| {
        let all = all.iter().flat_map(|id| id.to_le_bytes());
        [field("INAM", &all.collect::<Vec<_>>())]
    };
    let mut outfits = Made::new(LIGHT, &["Skyrim.esm"])
        .record("OTFT", own(0x800), "Barefoot", &items(&[0x832]))
        .record("OTFT", own(0x801), "WithBoots", &items(&[0x832, BOOTS]))
        .record("OTFT", own(0x802), "BootsAlone", &items(&[BOOTS]))
        .record("OTFT", own(0x803), "ForAChild", &items(&[0x832]));
    for id in 0..30 {
        outfits = outfits.record(
            "OTFT",
            own(0x810 + id),
            &format!("More{id}"),
            &items(&[0x832]),
        );
    }
    let women = wardrobe(&[("Dress", 0x4, WOMEN), ("Shoes", 0x80, BOTH)]);
    let one =
        Made::new(LIGHT, &["Skyrim.esm"]).record("OTFT", own(0x800), "Single", &items(&[0x832]));
    // She has no outfit, and carries what she wears.
    let carries = |id: u32| field("CNTO", &[id.to_le_bytes(), [1, 0, 0, 0]].concat());
    let coat = [link("BOD2", 0x4), link("MODL", 0x830)];
    let follower = Made::new(LIGHT, &["Skyrim.esm"])
        .record("ARMO", own(0x800), "HerCoat", &coat)
        .npc(own(0x801), "Follower", NORD, &[carries(own(0x800))])
        // His sword is nothing that he wears.
        .record("WEAP", own(0x802), "Sword", &[])
        .npc(own(0x803), "Fighter", NORD, &[carries(own(0x802))]);
    folder.plugins(&[
        ("Skyrim.esm", groups_of(town()).bytes()),
        ("Outfits.esp", outfits.bytes()),
        (WARDROBE, wardrobe(&PIECES).bytes()),
        ("Women.esp", women.bytes()),
        ("One.esp", one.bytes()),
        ("Follower.esp", follower.bytes()),
        ("Nothing.esp", Made::new(LIGHT, &["Skyrim.esm"]).bytes()),
    ]);
    folder
}

#[test]
fn a_rule_can_name_all_outfits_of_a_mod() {
    let folder = shop_of_mods("whole-mods");
    let plan =
        |names: &[&str]| run(&folder, "plan", Some(json!([rule("A", json!({}), names)]))).unwrap();
    let all = told(&plan(&["Outfits.esp"])).0;
    assert_eq!(all.len(), 7);
    let known = |line: &String| {
        ["Barefoot", "WithBoots", "More"]
            .iter()
            .any(|name| line.contains(name))
    };
    assert!(all.iter().all(known), "{all:?}");
    let wrong = plan(&["Gone.esp", WARDROBE, "One.esp"]);
    assert_eq!(wrong["gone"][0]["needs"], json!(["Gone.esp"]));
    let expected = ["Wardrobe.esp brings no outfits."];
    assert_eq!(
        problems(&wrong),
        expected.map(|text| format!("Rule \"A\": {text}"))
    );

    // The mod with one outfit is worn as often as the one with 32.
    let mut world = groups_of(town());
    for id in 0..200 {
        world = world.man(0x1000 + id, "Man", BANDITS);
    }
    fs::write(folder.data().join("Skyrim.esm"), world.bytes()).unwrap();
    let all = told(&plan(&["Outfits.esp", "One.esp"])).0;
    let one = all.iter().filter(|line| line.ends_with(": Single")).count();
    assert!((80..=127).contains(&one), "{one}");
    // Nothing that leaves people half naked or is for children.
    let wrong = |line: &String| line.contains("BootsAlone") || line.contains("ForAChild");
    assert!(!all.iter().any(wrong));
    // One thing of a mod is not the mod.
    assert_eq!(told(&plan(&["0x800~One.esp"])).0[0], "Bob: Single");
    // But single outfits count alike, wherever they come from.
    let all = told(&plan(&["Iron", "Steel", "Barefoot", "Single"])).0;
    for name in ["Iron", "Steel", "Barefoot", "Single"] {
        let got = all
            .iter()
            .filter(|line| line.ends_with(&format!(": {name}")));
        let got = got.count();
        assert!((40..=64).contains(&got), "{name} {got}");
    }
}

#[test]
fn choices_name_groups_and_mods() {
    let folder = shop_of_mods("groups-and-mods");
    other_mod(
        &folder,
        "A_DISTR.ini",
        "Outfit = Single|Bob|||||5\nItem = 0x810~Women.esp|Kim,Bob",
    );
    let choices = run(&folder, "choices", None).unwrap();
    let group = |name, npcs| json!({"name": name, "npcs": npcs, "wears": "simple"});
    let expected = [
        json!({"name": "Jarls and stewards", "npcs": 1, "own": ["Jarls"], "wears": "simple"}),
        group("Bandits", 2),
        // One of the bandits is from there too.
        group("Townspeople", 1),
    ];
    assert_eq!(choices["groups"], json!(expected));
    // Each person says it too, also with a rule for them alone and with nothing.
    let bob = rule("B", json!({"npcs": ["Bob"]}), &["Iron"]);
    let rules =
        json!({"rules": [bob, rule("A", json!({}), &["Steel"])], "people": {"never": ["Kim"]}});
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    let mut found = BTreeMap::new();
    for one in ["npcs", "not"].map(|key| plan[key].as_array().unwrap()) {
        for npc in one {
            found.insert(npc["name"].to_string(), npc.get("group").cloned());
        }
    }
    let of = |name: &str| found[&json!(name).to_string()].clone();
    assert_eq!(of("Bob"), Some(json!("Bandits")));
    for group in &expected {
        let npcs = found
            .values()
            .flatten()
            .filter(|one| **one == group["name"]);
        assert_eq!(json!(npcs.count()), group["npcs"], "{found:?}");
    }
    assert!(found.values().any(Option::is_none), "{found:?}");
    let one = |name, outfits, pieces, has_body, only_women, worn| {
        json!({"name": name, "outfits": outfits, "pieces": pieces, "has_body": has_body,
            "only_women": only_women, "worn": worn})
    };
    let expected = json!([
        // All seven wear its rags. What only wolves can wear does not count.
        one("Skyrim.esm", 3, 2, true, false, 7),
        one("Outfits.esp", 32, 0, false, false, 0),
        one(WARDROBE, 0, 8, true, false, 0),
        one("Women.esp", 0, 2, true, true, 2),
        one("One.esp", 1, 0, false, false, 1),
        one("Follower.esp", 0, 1, true, false, 1),
    ]);
    let mut mods = choices["mods"].clone();
    for one in mods.as_array_mut().unwrap() {
        let one = one.as_object_mut().unwrap();
        let of_game = one["name"] == "Skyrim.esm";
        assert_eq!(one.remove("game"), Some(json!(of_game)));
        assert_eq!(one.remove("creatures").is_some(), of_game);
        assert_eq!(one.remove("common").is_some(), of_game);
        for own_test in ["clothes", "unsorted", "left_out"] {
            assert!(one.remove(own_test).is_some());
        }
    }
    assert_eq!(mods, expected);
}

#[test]
fn heavy_shoes_go_with_heavy_armour() {
    let weights = [
        ("HeavyArmour", 0x4, 1_u32),
        ("Robe", 0x4, 2),
        ("HeavyBoots", 0x80, 1),
        ("Slippers", 0x80, 2),
        ("LightGloves", 0x8, 0),
    ];
    let own = |id: u32| 0x0100_0000 | id;
    let mut world = Made::new(LIGHT, &["Skyrim.esm"]);
    for ((name, slots, weight), id) in weights.into_iter().zip(0x800..) {
        // The old kind of field and the new one.
        let slots = match id % 4 {
            0 | 1 => field("BOD2", &[slots, weight].map(u32::to_le_bytes).concat()),
            _ => field("BODT", &[slots, 0, weight].map(u32::to_le_bytes).concat()),
        };
        world = world
            .record(
                "ARMA",
                own(id + 0x100),
                "",
                &[link("RNAM", NORD), text("MOD2", "a.nif")],
            )
            .record(
                "ARMO",
                own(id),
                name,
                &[slots, link("MODL", own(id + 0x100))],
            );
    }
    let folder = with_wardrobe("combine-weight", &[]);
    fs::write(folder.data().join(WARDROBE), world.bytes()).unwrap();
    let mut gloves = 0;
    for look in looks(&run(&folder, "plan", Some(combined(&[WARDROBE]))).unwrap()) {
        let has = |name: &str| look.2.contains(&name.to_string());
        assert_eq!(has("HeavyArmour"), has("HeavyBoots"), "{look:?}");
        assert_eq!(has("Robe"), has("Slippers"), "{look:?}");
        // There are no others.
        gloves += usize::from(has("LightGloves"));
    }
    assert!((10..53).contains(&gloves), "{gloves}");
    // To their own clothes, which say nothing about it.
    let shoes = combined(&["HeavyBoots", "Slippers"]);
    let all = looks(&run(&folder, "plan", Some(shoes)).unwrap());
    assert!(all.len() > 50);
    for look in all {
        assert_eq!(look.2, ["Coat", "Slippers"]);
    }
}

/// Each has a mesh and a texture, and the first word of its name is its colour.
fn with_colours(test: &str, pieces: &[(&str, u32)]) -> Folder {
    let own = |id: u32| 0x0100_0000 | id;
    let folder = with_wardrobe(test, &[]);
    let write = |path: &str, bytes: &[u8]| {
        let path = folder.data().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    };
    let mut world = Made::new(LIGHT, &["Skyrim.esm"]);
    for (colour, [red, green, blue]) in [("Red", [150, 30, 20]), ("Green", [20, 90, 30])]
        .into_iter()
        .chain([("Brown", [90, 60, 35]), ("Grey", [80, 80, 80])])
    {
        let texture = format!("textures\\{colour}.dds");
        let pixel = [blue, green, red, 255];
        write(
            &texture.replace('\\', "/"),
            &made_nif::dds(b"BGRA", [1, 1], 1, &pixel),
        );
        let plate = made_nif::Plate {
            textures: &[&texture],
            ..made_nif::COAT
        };
        write(&format!("meshes/{colour}.nif"), &made_nif::nif(&[plate]));
    }
    // The coat that everybody has, and one where only the plugin makes a red one of the green.
    let red = [
        &[1, 0, 0, 0, 4, 0, 0, 0][..],
        b"Coat",
        &own(0x800).to_le_bytes(),
        &[0; 4],
    ];
    world = world
        .record("TXST", own(0x800), "", &[text("TX00", "Red.dds")])
        .record(
            "ARMA",
            0x830,
            "",
            &[link("RNAM", NORD), text("MOD2", "Red.nif")],
        )
        .record(
            "ARMA",
            0x833,
            "",
            &[link("RNAM", NORD), text("MOD2", "Grey.nif")],
        );
    for ((name, slots), id) in pieces.iter().zip(0x810..) {
        let mut colours = ["Red", "Green", "Brown", "Grey"].into_iter();
        let colour = colours.find(|colour| name.starts_with(colour)).unwrap();
        let kind = if name.ends_with("Gown") {
            "MOD3"
        } else {
            "MOD2"
        };
        let mut mesh = vec![link("RNAM", NORD), text(kind, &format!("{colour}.nif"))];
        if name.ends_with("Belt") {
            mesh = vec![
                link("RNAM", NORD),
                text("MOD2", "Green.nif"),
                field("MO2S", &red.concat()),
            ];
        }
        world = world.record("ARMA", own(id + 0x100), "", &mesh);
        let fields = [link("BOD2", *slots), link("MODL", own(id + 0x100))];
        world = world.record("ARMO", own(id), name, &fields);
    }
    fs::write(folder.data().join(WARDROBE), world.bytes()).unwrap();
    folder
}

/// What this one gets of all the pieces.
fn looks_of(folder: &Folder, name: &str) -> Vec<String> {
    let looks = looks(&run(folder, "plan", Some(combined(&[WARDROBE]))).unwrap());
    looks.into_iter().find(|look| look.0 == name).unwrap().2
}

#[test]
fn strong_colours_do_not_clash() {
    let all = [
        ("RedCoat", 0x4),
        ("GreenCoat", 0x4),
        ("GreyCoat", 0x4),
        ("RedShoes", 0x80),
        ("GreenShoes", 0x80),
        ("RedHat", 0x2),
        ("GreenHat", 0x2),
        ("BrownGloves", 0x8),
        ("RedBelt", 1 << 15),
    ];
    let folder = with_colours("colours", &all);
    let plan = |names: &[&str]| {
        let looks = looks(&run(&folder, "plan", Some(combined(names))).unwrap());
        assert!(looks.len() > 50);
        looks.into_iter().map(|look| look.2).collect::<Vec<_>>()
    };
    let mut seen = BTreeSet::new();
    for look in plan(&[WARDROBE]) {
        let has = |word: &str| look.iter().any(|piece| piece.contains(word));
        assert!(has("Shoes") && has("Coat"), "{look:?}");
        // Grey and brown go with all, and with grey no hat goes that clashes with the belt.
        if !has("GreyCoat") {
            assert!(!has("Red") || !has("Green"), "{look:?}");
        }
        assert!(!has("Belt") || !has("GreenHat"), "{look:?}");
        seen.extend(look);
    }
    assert_eq!(seen, all.map(|(name, _)| name.to_string()).into());
    // Better shoes that clash than none, but not a hat.
    for look in plan(&["RedCoat", "GreenShoes", "GreenHat"]) {
        assert_eq!(look, ["RedCoat", "GreenShoes"]);
    }
    // Also with the clothes that people keep on, which are red.
    for look in plan(&["RedHat", "GreenHat"]) {
        assert_eq!(look, ["Coat", "RedHat"]);
    }
    for look in plan(&["GreenHat"]) {
        assert_eq!(look, ["Coat", "GreenHat"]);
    }
    // What is picked by hand goes with the clothes below it, not with others in the list.
    let rule = json!([{"name": "Mix", "outfits": ["Iron", "GreenCoat", "RedHat", "GreenHat"]}]);
    let looks = looks(&run(&folder, "plan", Some(rule)).unwrap());
    let greens = looks.iter().filter(|look| {
        let has = |word: &str| look.2.iter().any(|piece| piece == word);
        assert!(
            has("GreenCoat") == has("GreenHat") && has("GreenHat") != has("RedHat"),
            "{look:?}"
        );
        has("GreenCoat")
    });
    assert!((1..looks.len()).contains(&greens.count()));
    // Whoever has something new does not get the hat too.
    let looks = plan(&["GreenHat", "BrownGloves"]);
    assert!(
        looks
            .iter()
            .all(|look| look.contains(&"BrownGloves".into()))
    );
    // Something that only women have.
    let names = ["Gown", "Shoes", "Skirt", "Trousers"];
    let names = names.map(|name| [format!("Red{name}"), format!("Green{name}")]);
    let all = names.iter().flatten().zip([2, 2, 7, 7, 19, 19, 22, 22]);
    let all: Vec<_> = all.map(|(name, slot)| (name.as_str(), 1 << slot)).collect();
    let folder = with_colours("colours-women", &all[1..]);
    let look = looks_of(&folder, "Ann");
    assert!(
        look.len() == 4 && look.iter().all(|piece| piece.starts_with("Green")),
        "{look:?}"
    );
}

/// Textures are large, and a window asks for a plan after each change.
#[test]
fn colours_are_only_read_once() {
    let all = [
        ("RedCoat", 0x4),
        ("GreenShoes", 0x80),
        ("RedShoes", 0x80),
        ("GreyHat", 0x2),
    ];
    let folder = with_colours("colours-once", &all);
    let seen = folder.0.join("pictures").join("colours.json");
    fs::write(
        folder.0.join("rules.json"),
        json!({"rules": combined(&[WARDROBE])}).to_string(),
    )
    .unwrap();
    // Without its mesh nothing is known about it.
    fs::remove_file(folder.data().join("meshes/Grey.nif")).unwrap();
    let shoes = || {
        let mut program = program(&folder, "plan");
        // In this order Atrium asks.
        program.arg("--colours").arg(&seen);
        program.arg(folder.0.join("rules.json"));
        let looks = looks(&printed(program).unwrap()).into_iter();
        let shoes = looks.flat_map(|look| look.2.into_iter().find(|name| name.contains("Shoes")));
        shoes
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
    };
    let read = || -> Value { serde_json::from_slice(&fs::read(&seen).unwrap()).unwrap() };
    assert_eq!(shoes(), ["RedShoes"]);
    let first = read();
    assert!(first["strong"].as_object().unwrap().len() >= 2, "{first}");
    // It believes what is in the file, and has no reason to write it again.
    let mut grey = first.clone();
    for one in grey["strong"].as_object_mut().unwrap().values_mut() {
        one["found"] = Value::Null;
    }
    fs::write(&seen, grey.to_string()).unwrap();
    assert_eq!(shoes(), ["GreenShoes", "RedShoes"]);
    assert_eq!(fs::read_to_string(&seen).unwrap(), grey.to_string());
    // Until a mod has another texture there.
    let green = folder.data().join("textures/Green.dds");
    let as_red = made_nif::dds(b"BGRA", [2, 1], 1, &[20, 30, 150, 255].repeat(2));
    let before = fs::read(&green).unwrap();
    fs::write(&green, as_red).unwrap();
    let now = |seen: Value| {
        let all = seen["strong"].as_object().unwrap().values().cloned();
        all.filter(|one| one["found"].is_number()).count()
    };
    shoes();
    assert_eq!((now(grey), now(read())), (0, 1));
    // A damaged file counts as none, and one that cannot be written does not matter.
    fs::write(&green, before).unwrap();
    fs::write(&seen, "{").unwrap();
    assert_eq!(shoes(), ["RedShoes"]);
    assert_eq!(now(read()), now(first));
    fs::remove_file(&seen).unwrap();
    fs::create_dir(&seen).unwrap();
    assert_eq!(shoes(), ["RedShoes"]);
    let mut alone = program(&folder, "plan");
    alone.arg("--colours");
    assert!(printed(alone).unwrap_err().contains("--colours <file>"));
}

#[test]
fn each_race_is_looked_at() {
    let race = [race_data(false, 1.0), link("KWDA", PEOPLE)];
    let world = town().record("RACE", 0x970, "OtherRace", &race);
    let other = [link("DOFT", RAGS), member(BANDITS)];
    let world = world
        .npc(0x971, "Ulf", 0x970, &other)
        .man(0x972, "Zed", BANDITS);
    let rules = json!([rule("A", json!({"groups": ["Bandits"]}), &["Iron"])]);
    let plan = run(&folder("each-race", world), "plan", Some(rules)).unwrap();
    let (gets, not) = told(&plan);
    assert_eq!(gets, ["Bob: Iron", "Zed: Iron"]);
    assert_eq!(
        not,
        ["Ulf: has a race or sex that none of these is made for"]
    );
}

const RICH: u32 = 0xA01;
const POOR: u32 = 0xA02;
const EBONY: u32 = 0xA03;
const CLOTH: u32 = 0xA04;
const ARTIFACT: u32 = 0xA05;
const FOR_QUEST: u32 = 0xA06;
const WARM: u32 = 0xA07;
const COLD: u32 = 0xA08;
const HEAVY: u32 = 1;
const NO_ARMOUR: u32 = 2;

/// Its name, its places, heavy or not, how good it is, its price and a keyword.
type Wear<'a> = (&'a str, u32, u32, u32, u32, u32);

/// Each has a mesh of its own, for both sexes, and only for women if its name says so.
fn clothes(mut world: Made, own: u32, all: &[Wear]) -> Made {
    for ((name, slots, weight, rating, price, keyword), id) in all.iter().zip(own | 0xC00..) {
        let men = format!("{name}\\Men_1.nif");
        let men = (!name.contains("Gown")).then(|| text("MOD2", &men));
        let women = text("MOD3", &format!("Meshes/{name}/women_1.NIF"));
        let mesh = [link("RNAM", NORD), women];
        let mesh: Vec<_> = mesh.into_iter().chain(men).collect();
        let pair = |a: u32, b: u32| [a, b].map(u32::to_le_bytes).concat();
        let mut fields = vec![
            field("BOD2", &pair(*slots, *weight)),
            link("MODL", id + 0x100),
            field("DATA", &pair(*price, 0)),
            link("DNAM", *rating),
        ];
        if *keyword != 0 {
            fields.push(link("KWDA", *keyword));
        }
        world = world.record("ARMA", id + 0x100, "", &mesh);
        world = world.record("ARMO", id, name, &fields);
    }
    world
}

fn outfit(world: Made, id: u32, name: &str, pieces: &[u32]) -> Made {
    let pieces: Vec<_> = pieces.iter().flat_map(|id| id.to_le_bytes()).collect();
    world.record("OTFT", id, name, &[field("INAM", &pieces)])
}

/// Everybody is what their name says, and wears what the game gives to such people.
fn city() -> Made {
    let game: [Wear; 9] = [
        ("Finery", 0x4, NO_ARMOUR, 0, 100, RICH),
        ("Smock", 0x4, NO_ARMOUR, 0, 1, POOR),
        ("PlainRobes", 0x4, NO_ARMOUR, 0, 50, 0),
        ("Iron", 0x4, HEAVY, 2500, 100, 0),
        ("Hide", 0x4, 0, 2000, 50, 0),
        ("Ebony", 0x4, HEAVY, 4300, 1500, EBONY),
        ("Medals", 0x4, 0, 2500, 200, 0),
        ("Tabard", 0x4, NO_ARMOUR, 0, 5, 0),
        ("Padded", 0x4, 0, 500, 5, CLOTH),
    ];
    let mut world = clothes(world(), 0, &game)
        .record("KYWD", RICH, "ClothingRich", &[])
        .record("KYWD", POOR, "ClothingPoor", &[])
        .record("KYWD", EBONY, "ArmorMaterialEbony", &[])
        .record("KYWD", CLOTH, "ArmorClothing", &[])
        .record("KYWD", ARTIFACT, "DaedricArtifact", &[])
        .record("KYWD", FOR_QUEST, "VendorNoSale", &[])
        .record("KYWD", WARM, "Survival_ArmorWarm", &[])
        .record("KYWD", COLD, "Survival_ArmorCold", &[]);
    for (piece, id) in (0xC00..0xC09).zip(0xE00..) {
        world = outfit(world, id, "", &[piece]);
    }
    for (name, id) in [
        ("JobJarlFaction", 0x9A0),
        ("GuardDialogueFaction", 0x9A1),
        ("JobCourtWizardFaction", 0x9A2),
        ("JobFarmerFaction", 0x9A3),
        ("TownHereFaction", 0x9A4),
        ("CWSonsFaction", 0x9A5),
        ("JobHousecarlFaction", 0x9A6),
    ] {
        world = world.record("FACT", id, name, &[]);
    }
    const UNIQUE: u32 = 0x20;
    let people = [
        ("Jarl", 0x9A0, 0xE00, UNIQUE),
        ("Guard", 0x9A1, 0xE04, 0),
        ("Wizard", 0x9A2, 0xE02, 0),
        ("Farmer", 0x9A3, 0xE01, 0),
        ("Merchant", 0x9A4, 0xE00, 0),
        ("Cook", 0x9A4, 0xE07, 0),
        ("Porter", 0x9A4, 0xE08, 0),
        ("Chief", BANDITS, 0xE05, 0),
        ("Bandit", BANDITS, 0xE04, 0),
        ("Housecarl", 0x9A6, 0xE03, 0),
        ("Soldier", 0x9A5, 0xE04, 0),
        // Nobody else has his clothes.
        ("General", 0x9A5, 0xE06, UNIQUE),
        ("Naked", 0x9A1, 0, UNIQUE),
        ("Stranger", 0x811, 0xE01, 0),
    ];
    for ((name, faction, outfit, flags), id) in people.into_iter().zip(0xB80..) {
        let fields = [
            base(flags, 0),
            link("RNAM", NORD),
            link("DOFT", outfit),
            member(faction),
        ];
        world = world.record("NPC_", id, name, &fields);
    }
    let of_town = [link("DOFT", 0xE01), member(0x9A4)];
    world.npc(0xBF0, "Kid", CHILD, &of_town)
}

fn of_mod() -> Made {
    Made::new(LIGHT, &["Skyrim.esm"])
}

const ARMOURY: [Wear; 5] = [
    ("Plate", 0x4, HEAVY, 3000, 300, 0),
    ("PlateBoots", 0x80, HEAVY, 800, 30, 0),
    ("Vest", 0x4, 0, 2200, 30, 0),
    ("SuperPlate", 0x4, HEAVY, 4400, 30, 0),
    ("Cap", 0x2, 0, 900, 30, 0),
];
const TAILOR: [Wear; 10] = [
    ("NobleGown", 0x4, NO_ARMOUR, 0, 5, 0),
    // Only its price says it.
    ("SilkSuit", 0x4, NO_ARMOUR, 0, 150, 0),
    // Many mods leave this as it is for armour.
    ("WorkerShirt", 0x4, 0, 0, 5, 0),
    ("WhiteRobe", 0x4, NO_ARMOUR, 0, 500, 0),
    ("OddDress", 0x4, NO_ARMOUR, 0, 5, 0),
    ("LaceNightgown", 0x4, NO_ARMOUR, 0, 500, RICH),
    ("PoorKing", 0x4, NO_ARMOUR, 0, 5, 0),
    ("Shoes", 0x80, NO_ARMOUR, 0, 5, 0),
    ("BeggarSandals", 0x80, NO_ARMOUR, 0, 5, 0),
    ("Bikini", 0x100, NO_ARMOUR, 0, 5, 0),
];

/// The city with mods that bring clothes, of which only one is worn.
fn city_with(test: &str, more: &[(&str, Vec<u8>)]) -> Folder {
    let folder = Folder::new(&format!("clothing-{test}"));
    let own = 0x0100_0000;
    let used = clothes(of_mod(), own, &[("PoorTunic", 0x4, NO_ARMOUR, 0, 5, 0)]);
    let used = outfit(used, own | 0xE00, "Set", &[own | 0xC00]);
    let used = used.npc(own | 0xB80, "Traveller", NORD, &[link("DOFT", own | 0xE00)]);
    let mut all = vec![
        ("Skyrim.esm", city().bytes()),
        ("Used.esp", used.bytes()),
        ("Armoury.esp", clothes(of_mod(), own, &ARMOURY).bytes()),
        ("Tailor.esp", clothes(of_mod(), own, &TAILOR).bytes()),
    ];
    all.extend(more.iter().cloned());
    folder.plugins(&all);
    folder
}

fn everyone(folder: &Folder) -> Value {
    run(folder, "choices", None).unwrap()["everyone"].clone()
}

#[test]
fn merchants_sell_what_people_wear() {
    const ARMOR: u32 = 0xD60;
    const CLOTHES: u32 = 0xD61;
    const TOMES: u32 = 0xD62;
    let own = 0x0100_0000;
    let vendor = |chest: u32, list: u32| {
        let flags = field("DATA", &0x4000_u32.to_le_bytes());
        [flags, link("VEND", list), link("VENC", chest)]
    };
    let words = |all: &[u32]| all.iter().map(|id| link("LNAM", *id)).collect::<Vec<_>>();
    let game = city()
        .record("KYWD", ARMOR, "VendorItemArmor", &[])
        .record("KYWD", CLOTHES, "VendorItemClothing", &[])
        .record("KYWD", TOMES, "VendorItemSpellTome", &[])
        .record("FLST", 0xD70, "Smith", &words(&[ARMOR]))
        .record("FLST", 0xD71, "Tailor", &words(&[CLOTHES, ARMOR]))
        .record("FLST", 0xD72, "Mage", &words(&[CLOTHES, TOMES]))
        .record("FACT", 0xD80, "SmithShop", &vendor(0xD90, 0xD70))
        .record("FACT", 0xD81, "TailorShop", &vendor(0xD91, 0xD71))
        .record("FACT", 0xD82, "MageShop", &vendor(0xD92, 0xD72));
    let chests = placed(0xDA0, &[(0xD90, 0xDB0), (0xD91, 0xDB1), (0xD92, 0xDB2)]);
    let new: [Wear; 6] = [
        ("Mail", 0x4, HEAVY, 3000, 300, ARMOR),
        ("Suit", 0x4, NO_ARMOUR, 0, 150, CLOTHES),
        ("GrandRobe", 0x4, NO_ARMOUR, 0, 500, CLOTHES),
        ("Shirt", 0x4, NO_ARMOUR, 0, 5, CLOTHES),
        // Nothing says that somebody buys it, so the game would not show it.
        ("Tunic", 0x4, NO_ARMOUR, 0, 5, 0),
        // Somebody wears it, and nobody sells it.
        ("Guard Armor", 0x4, HEAVY, 3000, 300, ARMOR),
    ];
    let folder = Folder::new("clothing-sold");
    folder.plugins(&[
        ("Skyrim.esm", [game.bytes(), chests].concat()),
        ("New.esp", clothes(of_mod(), own, &new).bytes()),
    ]);
    let file = folder
        .0
        .join("out/SKSE/Plugins/SkyPatcher/container/Atrium clothing.ini");
    let mut rules = json!({"rules": everyone(&folder), "sold": true});
    let plan = run(&folder, "write", Some(rules.clone())).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    let lines: Vec<_> = text.lines().skip(1).collect();
    let sells = |chest: &str| -> BTreeSet<&str> {
        let start = format!("filterByContainers=Skyrim.esm|{chest}:addOnceToContainers=");
        let goods = lines.iter().find_map(|line| line.strip_prefix(&*start));
        goods
            .map(|goods| goods.split(',').collect())
            .unwrap_or_default()
    };
    let mut worn = looks(&plan).into_iter().flat_map(|look| look.2);
    assert!(worn.any(|piece| piece == "Guard Armor"));
    assert_eq!(plan["shops"], 3);
    assert_eq!(lines.len(), 3);
    assert_eq!(sells("DB0"), BTreeSet::from(["New.esp|C00~1"]));
    assert_eq!(sells("DB2"), BTreeSet::from(["New.esp|C02~1"]));
    let all = [
        "New.esp|C00~1",
        "New.esp|C01~1",
        "New.esp|C02~1",
        "New.esp|C03~1",
    ];
    assert_eq!(sells("DB1"), BTreeSet::from(all));
    // Each time the same, and gone with the switch.
    run(&folder, "write", Some(rules.clone())).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
    rules["sold"] = json!(false);
    let plan = run(&folder, "write", Some(rules)).unwrap();
    assert_eq!((plan.get("shops"), file.exists()), (None, false));
}

#[test]
fn everyone_gets_clothes_that_fit_what_they_are() {
    let folder = city_with("everyone", &[]);
    let plan = run(&folder, "plan", Some(everyone(&folder))).unwrap();
    let all = looks(&plan);
    let of = |name: &str| {
        let look = all.iter().find(|look| look.0 == name);
        look.map(|look| look.2.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let is = |name: &str, body: &str, others: &[&str]| {
        let look = of(name).unwrap_or_else(|| panic!("{name} gets nothing"));
        assert!(look.contains(&body), "{name}: {look:?}");
        let known = |piece: &&str| *piece == body || others.contains(piece);
        assert!(look.iter().all(known), "{name}: {look:?}");
    };
    // A man, so not the gown.
    is("Jarl", "SilkSuit", &["Shoes"]);
    is("Merchant", "SilkSuit", &["Shoes"]);
    is("Guard", "Plate", &["PlateBoots"]);
    is("Soldier", "Plate", &["PlateBoots"]);
    is("Housecarl", "SuperPlate", &["PlateBoots"]);
    is("Wizard", "WhiteRobe", &["Shoes"]);
    is("Farmer", "WorkerShirt", &["Shoes"]);
    // What beggars wear is not for them.
    is("Cook", "OddDress", &["Shoes"]);
    // And what workers wear is not for somebody without work.
    is("Porter", "OddDress", &["Shoes"]);
    // Both are bandits, but one wears heavy armour. It is not strong, although his is.
    is("Chief", "Plate", &["PlateBoots"]);
    is("Bandit", "Vest", &["Cap"]);
    for name in ["General", "Naked", "Stranger", "Traveller", "Kid"] {
        assert_eq!(of(name), None);
    }
    assert_eq!(all.len(), 11);
    let not = [
        "General: has special clothes that nobody else wears",
        "Naked: has no outfit, and SPID gives one only in place of another",
    ];
    assert_eq!(told(&plan).1, not);
    assert_eq!(problems(&plan), [""; 0]);
    let text = plan.to_string();
    for never in ["Kid", "Beggar", "Nightgown", "PoorKing", "Bikini", "Tunic"] {
        assert!(!text.contains(never), "{never}");
    }
}

/// So a window can say how many of a group change, and why the others do not.
#[test]
fn whoever_is_made_from_others_is_counted_with_the_group() {
    let own = 0x0100_0000;
    let person = |name: &str, list: u32| {
        [
            text("EDID", name),
            base(0, TRAITS | INVENTORY),
            link("RNAM", NORD),
            link("TPLT", own | list),
            member(BANDITS),
        ]
    };
    // The chief wears heavy armour and the bandit light one, so no rule for one kind is about both.
    let crowd = of_mod()
        .list(own | 0x930, "Both", &[0xB87, 0xB88])
        .list(own | 0x931, "OnlyGeneral", &[0xB8B])
        .flagged("NPC_", own | 0x932, 0, &person("Either", 0x930))
        .flagged("NPC_", own | 0x933, 0, &person("AsGeneral", 0x931));
    let folder = city_with("as-picked", &[("Crowd.esp", crowd.bytes())]);
    let plan = |rules: Value| run(&folder, "plan", Some(rules)).unwrap();
    let all = plan(everyone(&folder));
    let (gets, not) = told(&all);
    let named = |name: &str| gets.iter().chain(&not).any(|one| one.starts_with(name));
    assert!(named("Chief") && named("Bandit") && !named("Either") && !named("Kid"));
    // Nobody dresses the general, so whoever is made from him does not change.
    assert_eq!(all["as_picked"], json!({"Bandits": 1}));
    // The reason of the user comes before that of the clothes.
    let never = json!({"rules": everyone(&folder), "people": {"never": ["General"]}});
    let why = "General: you chose that this person never changes";
    assert_eq!(told(&plan(never)).1[0], why);
    // Somebody whom another rule is about, or none at all, is not spared by one.
    let rules = json!([{"name": "A", "mods": ["*"], "who": {"groups": ["Guards"]}, "except": {"own_look": true}}]);
    let not = told(&plan(rules)).1;
    assert!(!not.iter().any(|one| one.starts_with("General")), "{not:?}");
}

#[test]
fn says_what_kind_the_clothes_of_a_mod_are() {
    let own = 0x0100_0000;
    let sets = clothes(of_mod(), own, &TAILOR[..5]);
    let sets = outfit(sets, own | 0xE00, "Fancy", &[own | 0xC01]);
    let sets = outfit(sets, own | 0xE01, "Both", &[own | 0xC01, own | 0xC02]);
    let sets = outfit(sets, own | 0xE02, "ChildFinery", &[own | 0xC01]);
    // Only keywords say something about these. That mods have cheap ones changes nothing.
    let mut labels: Vec<Wear> = vec![
        ("Dark", 0x4, HEAVY, 100, 30, EBONY),
        ("Costly", 0x4, NO_ARMOUR, 0, 5, POOR),
    ];
    labels.extend(["A", "B", "C", "D", "E", "F"].map(|name| (name, 0x4, NO_ARMOUR, 0, 1, RICH)));
    let labels = clothes(of_mod(), own, &labels).bytes();
    let more = [("Sets.esp", sets.bytes()), ("Labels.esp", labels)];
    let folder = city_with("kinds", &more);
    let choices = run(&folder, "choices", None).unwrap();
    let count = |all: &Value| -> BTreeMap<String, usize> {
        let all = all.as_object().unwrap().iter();
        all.map(|(kind, all)| (kind.clone(), all.as_array().unwrap().len()))
            .collect()
    };
    let mods = choices["mods"].as_array().unwrap();
    let of = |name: &str| {
        let one = mods.iter().find(|one| one["name"] == name).unwrap();
        (count(&one["clothes"]), count(&one["unsorted"]))
    };
    let all = |kinds: &[(&str, usize)]| -> BTreeMap<String, usize> {
        let kinds = kinds.iter();
        kinds.map(|(kind, n)| (kind.to_string(), *n)).collect()
    };
    let armoury = all(&[
        ("strong/steel", 1),
        ("heavy/steel", 2),
        ("light", 1),
        ("hats/hat", 1),
    ]);
    assert_eq!(of("Armoury.esp"), (armoury, all(&[])));
    let kinds = all(&[
        ("robes", 1),
        ("fine", 1),
        ("fine/noble", 1),
        ("simple", 2),
        ("simple/beggar", 1),
        ("simple/dress", 1),
        ("simple/worker", 1),
        ("under/night", 1),
        ("under/swim", 1),
    ]);
    assert_eq!(of("Tailor.esp"), (kinds, all(&[])));
    let kinds = all(&[
        ("robes", 1),
        ("fine", 2),
        ("fine/noble", 1),
        ("simple/dress", 1),
        ("simple/worker", 1),
    ]);
    let unsure = all(&[("it has pieces of several types", 1)]);
    assert_eq!(of("Sets.esp"), (kinds, unsure));
    let kinds = all(&[("strong", 1), ("fine", 6), ("simple", 1)]);
    assert_eq!(of("Labels.esp"), (kinds, all(&[])));
    let sets = mods.iter().find(|one| one["name"] == "Sets.esp").unwrap();
    let names = |all: &Value| -> Vec<_> {
        let all = all.as_array().unwrap().iter();
        all.map(|one| one["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(names(&sets["clothes"]["fine"]), ["Fancy", "SilkSuit"]);
    assert_eq!(sets["clothes"]["fine"][0]["id"], "0xE00~Sets.esp");
    assert_eq!(
        names(&sets["unsorted"]["it has pieces of several types"]),
        ["Both"]
    );
}

#[test]
fn the_user_can_say_what_a_mod_is() {
    let folder = city_with("decided", &[]);
    let rules = everyone(&folder);
    let gets = |clothes: Value| {
        let path = folder.0.join("rules.json");
        fs::write(
            &path,
            json!({"rules": rules, "clothes": clothes}).to_string(),
        )
        .unwrap();
        let mut program = program(&folder, "plan");
        program.arg(path);
        let plan = printed(program).unwrap();
        let of = |name: &str| {
            let all = looks(&plan);
            let look = all.into_iter().find(|look| look.0 == name);
            look.map_or(String::new(), |look| look.2.join(", "))
        };
        let problems = plan["problems"].to_string();
        (of("Farmer"), of("Jarl"), of("Guard"), problems)
    };
    // All of it is simple now, also what the tool was not sure about.
    let (farmer, jarl, guard, problems) = gets(json!({"tailor.esp": "simple"}));
    assert!(!farmer.is_empty());
    assert_eq!(jarl, "");
    assert!(guard.starts_with("Plate"));
    let none = "The mods have no robes. People who keep their clothes because of that: 1.";
    let fine = "The mods have no fine clothes. People who keep their clothes because of that: 2.";
    assert_eq!(problems, json!([none, fine]).to_string());
    // Only one thing.
    let one = json!({"0xC02~Tailor.esp": null, "0xC04~Tailor.esp": "simple",
        "0xC06~Tailor.esp": null});
    assert!(gets(one).0.starts_with("OddDress"));
    // Only the shoes, and not with armour any more.
    assert!(gets(json!({})).2.contains("PlateBoots"));
    let boots = gets(json!({"0xC01~Armoury.esp": "simple"}));
    assert!(!boots.2.contains("Boots"));
    // One mod for nobody. What is gone does not matter.
    let (farmer, _, guard, _) =
        gets(json!({"Armoury.esp": null, "Gone.esp": "fine", "0x1~Gone.esp": null}));
    assert_eq!((farmer.is_empty(), &*guard), (false, ""));
    // Nor does what was said about one of its things.
    let both = json!({"Armoury.esp": null, "Tailor.esp": null, "0xC04~Tailor.esp": "simple"});
    assert_eq!(gets(both).0, "");
    // What was picked for somebody can be left out later, and so can its mod.
    let picked = |clothes: Value| {
        let rule =
            json!({"name": "A", "who": {"npcs": ["Farmer"]}, "outfits": ["0xC02~Tailor.esp"]});
        let path = folder.0.join("rules.json");
        let rules = json!({"rules": [rule], "clothes": clothes});
        fs::write(&path, rules.to_string()).unwrap();
        let mut program = program(&folder, "plan");
        program.arg(path);
        let plan = printed(program).unwrap();
        (looks(&plan).len(), plan["problems"][0].clone())
    };
    let problem = "Rule \"A\": WorkerShirt is turned off, so nobody gets it.";
    for clothes in [
        json!({"0xC02~Tailor.esp": null}),
        json!({"Tailor.esp": null}),
    ] {
        assert_eq!(picked(clothes), (0, json!(problem)));
    }
}

#[test]
fn a_kind_for_a_whole_mod_is_not_for_its_underwear() {
    let set: [Wear; 3] = [
        ("Coat", 0x4, NO_ARMOUR, 0, 5, 0),
        ("Lingerie", 0x4, NO_ARMOUR, 0, 5, 0),
        ("CurlyWig", 0x2, NO_ARMOUR, 0, 5, 0),
    ];
    let own = 0x0100_0000;
    let mut night = clothes(of_mod(), own, &set);
    for (number, piece) in [(0xE00, 0xC00), (0xE01, 0xC01)] {
        let name = if number == 0xE00 { "Day" } else { "Bed" };
        night = outfit(night, own | number, name, &[own | piece]);
    }
    let folder = city_with("mod-with-underwear", &[("Night.esp", night.bytes())]);
    let path = folder.0.join("rules.json");
    let rule = json!({"name": "A", "who": {}, "mods": ["Night.esp"]});
    let gets = |clothes: Value| {
        let rules = json!({"rules": [rule], "clothes": clothes});
        fs::write(&path, rules.to_string()).unwrap();
        let mut program = program(&folder, "plan");
        program.arg(&path);
        let all = looks(&printed(program).unwrap()).into_iter();
        all.flat_map(|look| look.2).collect::<BTreeSet<_>>()
    };
    let all = gets(json!({"Night.esp": "simple"}));
    assert!(all.contains("Coat") || all.contains("Day"), "{all:?}");
    for never in ["Lingerie", "Bed", "CurlyWig"] {
        assert!(!all.contains(never), "{all:?}");
    }
    // Somebody can still want exactly this one.
    let others = ["0xC00~Night.esp", "0xE00~Night.esp"];
    let one = gets(json!({others[0]: null, others[1]: null, "0xC01~Night.esp": "simple"}));
    assert!(one.contains("Lingerie"), "{one:?}");
}

#[test]
fn a_rule_can_name_mods_and_kinds() {
    let folder = city_with("mods-and-kinds", &[]);
    let plan = |rule: Value| run(&folder, "plan", Some(json!([rule]))).unwrap();
    let names = |plan: &Value| -> Vec<String> { looks(plan).into_iter().map(|l| l.0).collect() };
    // The one that is worn already, because the rule names it.
    let used = plan(json!({"name": "A", "mods": ["used.esp"], "who": {"groups": ["Townspeople"]}}));
    assert_eq!(names(&used), ["Cook", "Porter"]);
    let one = |line: &String| line.ends_with(": Set") || line.ends_with(": PoorTunic");
    assert!(told(&used).0.iter().all(one));
    assert_eq!(
        problems(&used),
        ["The mods have no fine clothes. People who keep their clothes because of that: 1."]
    );
    // Its outfit, without the piece.
    let clothes = json!({"0xC00~Used.esp": null, "0xE00~Used.esp": "simple"});
    let rule = json!({"name": "A", "mods": ["Used.esp"], "who": {"npcs": ["Cook"]}});
    let path = folder.0.join("rules.json");
    fs::write(
        &path,
        json!({"rules": [rule], "clothes": clothes}).to_string(),
    )
    .unwrap();
    let mut program = program(&folder, "plan");
    program.arg(path);
    assert_eq!(told(&printed(program).unwrap()).0, ["Cook: Set"]);
    // Whatever they wear now.
    let light = json!({"name": "A", "mods": ["Armoury.esp"], "kinds": ["light"], "who": {"npcs": ["Jarl"]}});
    assert!(told(&plan(light)).0[0].starts_with("Jarl: Vest"));
    let first = json!({"name": "A", "mods": ["Tailor.esp"], "kinds": ["heavy", "robes", "fine"], "who": {"npcs": ["Jarl"]}});
    assert!(told(&plan(first)).0[0].starts_with("Jarl: WhiteRobe"));
    let wears = json!({"name": "A", "mods": ["*"], "who": {"wears": ["heavy"]}});
    assert_eq!(names(&plan(wears)), ["Chief", "Housecarl"]);
    let gone = plan(json!({"name": "A", "mods": ["Gone.esp"]}));
    assert_eq!(gone["gone"][0]["needs"], json!(["Gone.esp"]));
    assert_eq!(names(&gone), [""; 0]);
    // Who has a look of their own can still be asked for.
    let general = plan(json!({"name": "A", "mods": ["*"], "who": {"npcs": ["General"]}}));
    assert_eq!(names(&general), ["General"]);
    let only = json!({"name": "A", "mods": ["*"], "who": {"own_look": true}});
    assert_eq!(names(&plan(only)), ["General"]);
}

#[test]
fn mods_that_others_give_out_are_not_for_everyone() {
    let folder = city_with("given-by-others", &[]);
    other_mod(&folder, "A_DISTR.ini", "Item = 0xC00~Armoury.esp|Stranger");
    let plan = run(&folder, "plan", Some(everyone(&folder))).unwrap();
    let all = looks(&plan);
    assert!(all.iter().any(|look| look.0 == "Farmer"));
    assert!(!all.iter().any(|look| look.0 == "Guard"));
    // Our own files are not from others, so the next time it is the same.
    let folder = city_with("everyone-again", &[]);
    let mut before = write(&folder, everyone(&folder));
    assert!(before.2.contains("Outfit"));
    install_ours(&folder);
    before.0["changes"] = json!({});
    assert_eq!(write(&folder, everyone(&folder)), before);
}

#[test]
fn a_rule_of_ones_own_beside_everyone_changes_nobody_else() {
    let folder = city_with("own-and-everyone", &[]);
    let mut rules = everyone(&folder);
    let get = |rules: &Value| looks(&run(&folder, "plan", Some(rules.clone())).unwrap());
    let before = get(&rules);
    let own = json!({"name": "Cook", "who": {"npcs": ["Cook"]}, "outfits": ["0xE02~Skyrim.esm"]});
    rules.as_array_mut().unwrap().insert(0, own);
    let after = get(&rules);
    assert_eq!(after.len(), before.len());
    for (before, after) in before.iter().zip(&after) {
        assert_eq!(before.0, after.0);
        match &*after.0 {
            "Cook" => assert_eq!(after.1, "0xE02~Skyrim.esm"),
            _ => assert_eq!(before.2, after.2, "{}", after.0),
        }
    }
}

#[test]
fn a_mod_that_somebody_wears_can_be_for_all_others_too() {
    let folder = city_with("also", &[]);
    let rules = everyone(&folder);
    let wearers = |folder: &Folder, also: Value| {
        let rules = json!({"rules": rules, "also": also});
        let all = looks(&run(folder, "plan", Some(rules)).unwrap());
        let all = all.into_iter().filter(|look| look.2 == ["Set"]);
        all.map(|look| look.0).collect::<Vec<_>>()
    };
    assert_eq!(wearers(&folder, json!([])), [""; 0]);
    // One that is gone does no harm.
    let both = json!(["used.esp", "Gone.esp"]);
    assert_eq!(wearers(&folder, both.clone()), ["Farmer", "Porter"]);

    // Never if a child has something of it.
    let own = 0x0200_0000;
    let kid = Made::new(LIGHT, &["Skyrim.esm", "Used.esp"]);
    let kid = kid.npc(own | 0xB90, "Kid", CHILD, &[link("DOFT", 0x0100_0E00)]);
    let folder = city_with("also-child", &[("Kid.esp", kid.bytes())]);
    assert_eq!(wearers(&folder, both), [""; 0]);
    let choices = run(&folder, "choices", None).unwrap();
    let mods = choices["mods"].as_array().unwrap();
    let used = mods.iter().find(|one| one["name"] == "Used.esp").unwrap();
    assert_eq!(
        (&used["worn"], &used["not_for_adults"]),
        (&json!(1), &json!(true))
    );
    assert_eq!(mods[0]["not_for_adults"], Value::Null);
}

#[test]
fn the_clothes_of_a_follower_stay_theirs() {
    const UNIQUE: u32 = 0x20;
    let own = 0x0100_0000;
    let robes = [
        ("NightRobe", 0x4, NO_ARMOUR, 0, 50, 0),
        ("SpareRobe", 0x4, NO_ARMOUR, 0, 50, 0),
    ];
    let mira = clothes(of_mod(), own, &robes);
    let mira = outfit(mira, own | 0xE00, "MiraOutfit", &[own | 0xC00]);
    let has = [
        base(UNIQUE, 0),
        link("RNAM", NORD),
        link("DOFT", own | 0xE00),
    ];
    let mira = mira.record("NPC_", own | 0xB80, "Mira", &has).bytes();
    let folder = city_with("follower", &[("Mira.esp", mira)]);
    let given = |rules: Value| {
        let plan = run(&folder, "plan", Some(rules)).unwrap();
        let all = looks(&plan);
        let of_mira = all.iter().any(|look| look.0 == "Mira");
        let all: Vec<_> = all.into_iter().flat_map(|look| look.2).collect();
        let has = |name: &str| all.iter().any(|one| one == name);
        (
            of_mira,
            has("NightRobe") || has("MiraOutfit"),
            has("SpareRobe"),
        )
    };
    let all = json!({"men": {"robes": 100}, "women": {"robes": 100}, "others": true});
    let mut rules = json!({"rules": [], "general": all});
    assert_eq!(given(rules.clone()), (false, false, false));
    rules["also"] = json!(["Mira.esp"]);
    assert_eq!(given(rules), (false, false, true));
    // Whoever names the mod wants all of it.
    let named = json!([{"name": "All", "who": {}, "mods": ["Mira.esp"], "kinds": ["robes"]}]);
    assert!(given(named).1);
    let choices = run(&folder, "choices", None).unwrap();
    assert!(
        choices["mods"].to_string().contains(r#""for":"Mira""#),
        "{}",
        choices["mods"]
    );
}

#[test]
fn whoever_only_sells_the_clothes_of_a_mod_does_not_keep_them_from_others() {
    const UNIQUE: u32 = 0x20;
    const FOLLOWER: u32 = 0x5C84D;
    let own = 0x0100_0000;
    let (sells, lives) = (own | 0xB00, own | 0xB01);
    let given = |test: &str, pieces: usize, factions: &[u32]| {
        let all = ["RobeOfTilda", "GreyRobe", "RedRobe", "BlueRobe"];
        let robes: Vec<Wear> = all[..pieces]
            .iter()
            .map(|name| (*name, 0x4, NO_ARMOUR, 0, 50, 0))
            .collect();
        let shop = outfit(
            clothes(of_mod(), own, &robes),
            own | 0xE00,
            "Hers",
            &[own | 0xC00],
        )
        .record("FACT", sells, "JobMerchantFaction", &[])
        .record("FACT", lives, "TownOfTilda", &[]);
        let mut has = vec![
            base(UNIQUE, 0),
            link("RNAM", NORD),
            link("DOFT", own | 0xE00),
        ];
        has.extend(factions.iter().map(|id| member(*id)));
        let shop = shop.record("NPC_", own | 0xB80, "Tilda", &has).bytes();
        let folder = city_with(test, &[("Shop.esp", shop)]);
        let general = json!({"men": {"robes": 100}, "women": {"robes": 100}, "others": true});
        let rules = json!({"rules": [], "general": general});
        let given = looks(&run(&folder, "plan", Some(rules)).unwrap());
        assert!(given.iter().all(|look| look.0 != "Tilda"), "{given:?}");
        let given = given.into_iter().flat_map(|look| look.2);
        let all: BTreeSet<_> = given.filter(|name| all.contains(&&**name)).collect();
        let choices = run(&folder, "choices", None).unwrap();
        let mods = choices["mods"].as_array().unwrap();
        let shop = mods.iter().find(|one| one["name"] == "Shop.esp").unwrap();
        (all, shop["worn"].as_u64().unwrap())
    };
    let (all, worn) = given("seller", 4, &[sells, lives]);
    assert_eq!(
        all,
        ["BlueRobe", "GreyRobe", "RedRobe"].map(String::from).into()
    );
    assert_eq!(worn, 0);
    // Who only lives there, or can follow, or has half of it, is whom the mod was made for.
    for (test, pieces, factions) in [
        ("seller-lives", 4, &[lives][..]),
        ("seller-follows", 4, &[sells, FOLLOWER]),
        ("seller-half", 2, &[sells]),
    ] {
        assert_eq!(
            given(test, pieces, factions),
            (BTreeSet::new(), 1),
            "{test}"
        );
    }
}

#[test]
fn says_that_all_mods_are_worn() {
    let folder = folder("nothing-new", city());
    let plan = run(&folder, "plan", Some(everyone(&folder))).unwrap();
    assert_eq!(told(&plan).0, [""; 0]);
    let first = "There is no mod with clothes that nobody wears yet.";
    assert_eq!(problems(&plan), [first]);
    // One that cannot be read may be the one with clothes.
    fs::write(folder.data().join("New.esp"), "no plugin").unwrap();
    fs::write(folder.list(), "*New.esp\r\n").unwrap();
    let plan = run(&folder, "plan", Some(everyone(&folder))).unwrap();
    let problems = problems(&plan);
    assert!(
        problems.len() == 1 && problems[0].contains("New.esp is damaged"),
        "{problems:?}"
    );
}

#[test]
fn extras_only_go_with_clothes_of_their_own_mod() {
    let own = 0x0100_0000;
    const SKIRT: u32 = 1 << 22;
    const BACK: u32 = 1 << 17;
    let sets: [Wear; 4] = [
        ("WorkerShoes", 0x80, NO_ARMOUR, 0, 5, 0),
        ("WorkerTop", 0x4, NO_ARMOUR, 0, 5, 0),
        ("Skirt", SKIRT, NO_ARMOUR, 0, 5, 0),
        ("CurlyWig", 0x2, NO_ARMOUR, 0, 5, 0),
    ];
    let extras: [Wear; 9] = [
        ("TravelCloak", 1 << 16, NO_ARMOUR, 0, 5, 0),
        ("CloakOfTheKing", 1 << 16, NO_ARMOUR, 0, 5, ARTIFACT),
        ("PrivateScarfBra", 1 << 16, NO_ARMOUR, 0, 5, 0),
        ("Band", 0x40, NO_ARMOUR, 0, 5, 0),
        ("Satchel", BACK, NO_ARMOUR, 0, 5, 0),
        ("Straw", 0x2, NO_ARMOUR, 0, 5, 0),
        ("SteelWings", 0x2, HEAVY, 900, 5, 0),
        ("SteelBack", BACK, HEAVY, 900, 5, 0),
        ("Mittens", 0x8, NO_ARMOUR, 0, 5, 0),
    ];
    // Nobody wears anything of this one, but it is of the game.
    let game = [("WorkerApron", 0x4, NO_ARMOUR, 0, 5, 0)];
    let folder = city_with(
        "extras",
        &[
            ("HearthFires.esm", clothes(of_mod(), own, &game).bytes()),
            ("Sets.esp", clothes(of_mod(), own, &sets).bytes()),
            ("Extras.esp", clothes(of_mod(), own, &extras).bytes()),
        ],
    );
    let path = folder.0.join("rules.json");
    let rules = json!({"rules": everyone(&folder), "clothes": {"Tailor.esp": null}});
    fs::write(&path, rules.to_string()).unwrap();
    let mut without = program(&folder, "plan");
    without.arg(path);
    // Without the tailor, all simple clothes are from this one.
    let mut all = looks(&printed(without).unwrap());
    all.extend(looks(
        &run(&folder, "plan", Some(everyone(&folder))).unwrap(),
    ));
    let mut tops = 0;
    for (name, _, look) in &all {
        let has = |piece: &str| look.iter().any(|one| one == piece);
        assert_eq!(has("WorkerTop"), has("Skirt"), "{name}: {look:?}");
        assert_eq!(has("WorkerTop"), has("WorkerShoes"), "{name}: {look:?}");
        tops += usize::from(has("WorkerTop"));
        for never in [
            "WorkerApron",
            "CurlyWig",
            "Satchel",
            "Straw",
            "SteelWings",
            "SteelBack",
            "TravelCloak",
            "Band",
            "Mittens",
        ] {
            assert!(!has(never), "{name}: {look:?}");
        }
    }
    assert!(tops >= 1);
    let some = |all: &[(String, String, Vec<String>)], piece: &str| {
        all.iter().any(|look| look.2.iter().any(|one| one == piece))
    };
    let mods = run(&folder, "choices", None).unwrap()["mods"].clone();
    let extras = mods.as_array().unwrap().last().unwrap().clone();
    let types: Vec<_> = extras["clothes"].as_object().unwrap().iter().collect();
    let types = types
        .iter()
        .map(|(kind, all)| (kind.as_str(), all[0]["name"].as_str().unwrap()));
    let expected = [
        ("cloaks/cloak", "TravelCloak"),
        ("cloaks/scarf", "PrivateScarfBra"),
        ("extras/bag", "Satchel"),
        ("hats/hat", "Straw"),
        ("heavy/steel", "SteelBack"),
        ("jewelry/ring", "Band"),
        ("simple", "Mittens"),
    ];
    assert_eq!(types.collect::<Vec<_>>(), expected);
    // Wings are a part of a body.
    assert_eq!(extras["left_out"], 1);
    // Whoever names the pieces can have all of them together.
    let named = json!([{"name": "A", "who": {}, "combine": ["SilkSuit", "Satchel"]}]);
    let named = looks(&run(&folder, "plan", Some(named)).unwrap());
    assert!(some(&named, "Satchel"));
}

#[test]
fn whoever_leads_others_wears_the_best_of_it() {
    let own = 0x0100_0000;
    let plates = [
        "PlateA", "PlateB", "PlateC", "PlateD", "PlateE", "PlateF", "PlateG", "PlateH", "PlateI",
    ];
    let wears: Vec<Wear> = (1..)
        .zip(plates)
        .map(|(n, name)| (name, 0x4, HEAVY, 2000 + 10 * n, 50, 0))
        .collect();
    let mut new = clothes(of_mod(), own, &wears);
    // One name is only a longer word, and one is only in the ID.
    for (id, name) in (own | 0xB00..).zip((0..60).map(|n| {
        let names = ["Bandit Chief", "Thug", "Stablemaster", "Mischief"];
        format!("{} {n}", names[n % 4])
    })) {
        new = new.npc(id, &name, NORD, &[link("DOFT", 0xE00), member(BANDITS)]);
    }
    let folder = Folder::new("clothing-leaders");
    folder.plugins(&[("Skyrim.esm", city().bytes()), ("A.esp", new.bytes())]);
    // From this version on, some of a crowd wear something else.
    spid(&folder, [7, 3, 0]);
    let rules = json!([{"name": "Bandits", "who": {"groups": ["Bandits"]}, "mods": ["*"], "kinds": ["heavy"]}]);
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    // Also what only some of them wear.
    let worn = |of: &str| -> BTreeSet<String> {
        let all = plan["npcs"].as_array().unwrap().iter();
        let all = all.filter(|one| one["name"].as_str().unwrap().starts_with(of));
        let all = all.flat_map(|one| {
            let or = one["or"].as_array().into_iter().flatten();
            or.chain([&one["gets"]])
        });
        all.map(|thing| thing["name"].as_str().unwrap().into())
            .collect()
    };
    let mut all = plan["npcs"].as_array().unwrap().iter();
    assert!(all.any(|one| one["or"].is_array()));
    let best = ["PlateG", "PlateH", "PlateI"].map(String::from);
    assert_eq!(worn("Bandit Chief"), best.into());
    for others in ["Thug", "Stablemaster", "Mischief"] {
        assert!(worn(others).len() > 4, "{others}: {:?}", worn(others));
    }
}

/// Who lives in Windhelm rather has something warm, if there is enough for a whole town.
#[test]
fn people_in_the_snow_wear_warm_clothes() {
    let own = 0x0100_0000;
    let simple = |name, keyword| (name, 0x4, NO_ARMOUR, 0, 5, keyword);
    let plate = |name| (name, 0x4, HEAVY, 3000, 300, 0);
    let warm = [
        "PoorFurCoat",
        "PoorWoolShirt",
        "PoorQuiltedTunic",
        "PoorLayers",
    ];
    let wears = [
        simple(warm[0], 0),
        simple(warm[1], 0),
        simple(warm[2], 0),
        // The game says it, whatever the name is.
        simple(warm[3], WARM),
        simple("PoorScarf", COLD),
        simple("PoorShirt", 0),
        simple("PoorTunic", 0),
        simple("PoorSmock", 0),
        plate("PlateA"),
        plate("PlateB"),
        plate("PlateC"),
        plate("PlateOfFur"),
        plate("PaddedPlate"),
        plate("WinterPlate"),
        plate("SkaalPlate"),
    ];
    let people = |outfits: &dyn Fn(&&str) -> bool| {
        let mut new = clothes(of_mod(), own, &wears);
        let homes = ["TownWindhelmFaction", "TownFarAwayFaction"];
        let holds = [
            "CrimeFactionEastmarch",
            "CrimeFactionPale",
            "CrimeFactionFarAway",
        ];
        for (id, name) in (own | 0x9F0..).zip(homes.iter().chain(&holds)) {
            new = new.record("FACT", id, name, &[]);
        }
        for (id, (name, ..)) in (0xC00..).zip(wears).filter(|(_, wear)| outfits(&wear.0)) {
            new = outfit(new, own | (id + 0x200), &format!("{name}Set"), &[own | id]);
        }
        if outfits(&warm[0]) {
            // The game picks a warm or a cold one.
            let entry = |id: u32| {
                let id = (own | id).to_le_bytes();
                field("LVLO", &[&[1, 0, 0, 0][..], &id, &[1, 0, 0, 0]].concat())
            };
            let either = [entry(0xC00), entry(0xC04)];
            new = new.record("LVLI", own | 0xEA0, "", &either);
            new = outfit(new, own | 0xEA1, "PoorMixSet", &[own | 0xEA0]);
        }
        for number in 0..48 {
            let home = own | (0x9F0 + number % 2);
            let name = format!("{}{number}", ["Cold", "Far"][number as usize % 2]);
            let fields = [link("DOFT", 0xE01), member(home)];
            new = new.npc(own | (0xB00 + number), &name, NORD, &fields);
        }
        for number in 0..12 {
            let hold = number % 3;
            let name = format!("{}{number}", ["East", "Pale", "West"][hold as usize]);
            // One of each does not belong to the hold, and wears the same.
            let of_hold = [0x9F4, 0x9F4, 0x9F2][hold as usize];
            let of_hold = own | if number < 9 { 0x9F2 + hold } else { of_hold };
            let fields = [
                link("DOFT", own | (0xE80 + hold)),
                member(0x9A1),
                member(of_hold),
            ];
            new = new.npc(own | (0xB40 + number), &name, NORD, &fields);
        }
        let coats = ["EastMail", "PaleMail", "WestMail"].map(|name| (name, 0x4, HEAVY, 9, 5, 0));
        new = clothes(new, own | 0x20, &coats);
        for hold in 0..3 {
            new = outfit(new, own | (0xE80 + hold), "", &[own | (0xC20 + hold)]);
        }
        new
    };
    // Only pieces, all of them also as outfits, and only the others as outfits.
    let as_outfits: [&dyn Fn(&&str) -> bool; 3] =
        [&|_| false, &|_| true, &|one| !warm.contains(one)];
    for (test, outfits) in as_outfits.into_iter().enumerate() {
        let new = people(outfits);
        let folder = city_with(&format!("warm-{test}"), &[("New.esp", new.bytes())]);
        let town = |what: &str, who: &str, never: Value| {
            let kinds = if what == "mods" {
                json!(["simple"])
            } else {
                json!([])
            };
            let rule = json!({"name": "Town", "who": {"groups": ["Townspeople"]},
                what: ["New.esp"], "kinds": kinds});
            let rules = json!({"clothes": never, "rules": [rule]});
            let all = looks(&run(&folder, "plan", Some(rules)).unwrap()).into_iter();
            let all = all.filter(|look| look.0.starts_with(who));
            let all: Vec<_> = all
                .map(|look| look.2.join(" ").replace("Set", ""))
                .collect();
            assert_eq!(all.len(), 24, "{who}");
            all.into_iter().collect::<BTreeSet<_>>()
        };
        let is_warm = |look: &String| warm.contains(&&**look);
        let cold = town("mods", "Cold", json!({}));
        assert!(cold.len() == 4 && cold.iter().all(is_warm), "{cold:?}");
        let far = town("mods", "Far", json!({}));
        assert!(
            !far.iter().all(is_warm) && far.iter().any(is_warm),
            "{far:?}"
        );
        // With three of them, half the town would look the same.
        let few = town(
            "mods",
            "Cold",
            json!({"PoorFurCoat": null, "PoorFurCoatSet": null}),
        );
        assert!(!few.iter().all(is_warm), "{few:?}");
        assert!(!few.contains("PoorScarf"), "{few:?}");
        // Whoever names the clothes means all of them.
        let named = town(["combine", "outfits", "outfits"][test], "Cold", json!({}));
        let is_thin = |look: &String| ["PoorSmock", "PoorShirt", "PoorTunic"].contains(&&**look);
        assert!(named.iter().any(is_thin), "{named:?}");

        let guards = json!([{"name": "Guards", "who": {"groups": ["Guards"]},
            "mods": ["New.esp"], "kinds": ["heavy"], "uniform": true}]);
        let names = [
            "WinterPlate",
            "SkaalPlate",
            "WinterPlateSet",
            "SkaalPlateSet",
        ];
        let never: BTreeMap<_, _> = names.into_iter().map(|name| (name, None::<&str>)).collect();
        let two = json!({"rules": guards, "clothes": never});
        let two = looks(&run(&folder, "plan", Some(two)).unwrap());
        let east = two.iter().find(|look| look.0 == "East0").unwrap();
        // One is enough if all of them look the same anyway.
        let is_warm = |name: &str| east.2[0].starts_with(name);
        assert!(is_warm("PlateOfFur") || is_warm("PaddedPlate"), "{two:?}");
        let guards = looks(&run(&folder, "plan", Some(guards)).unwrap());
        let of = |who: &str| -> BTreeSet<String> {
            let all = guards.iter().filter(|look| look.0.starts_with(who));
            all.map(|look| look.2.join(" ").replace("Set", ""))
                .collect()
        };
        let (east, pale, west) = (of("East"), of("Pale"), of("West"));
        assert!(
            [&east, &pale, &west].iter().all(|all| all.len() == 1),
            "{guards:?}"
        );
        assert!(pale != east && west != east && pale != west, "{guards:?}");
        let is_thin = |look: &String| ["PlateA", "PlateB", "PlateC"].contains(&&**look);
        assert!(!east.iter().chain(&pale).any(is_thin), "{guards:?}");
        assert!(west.iter().all(is_thin), "{guards:?}");
    }
}

/// A mod may only have boots for the Thieves Guild, and nothing for anybody else.
#[test]
fn boots_of_others_are_for_nobody_else() {
    let own = 0x0100_0000;
    let wears = [
        ("JesterBoots", 0x80, NO_ARMOUR, 0, 5, 0),
        ("ThievesGuildBoots", 0x80, 0, 900, 5, 0),
        ("PlainBoots", 0x80, NO_ARMOUR, 0, 5, 0),
    ];
    let new = clothes(of_mod(), own, &wears);
    let folder = city_with("boots-of-others", &[("New.esp", new.bytes())]);
    let gets = |mods: &str| {
        let kinds = ["light", "simple", "fine"];
        let rules = json!({
            "clothes": {"Armoury.esp": null, "Tailor.esp": null},
            "rules": [{"name": "New", "who": {}, "mods": [mods], "kinds": kinds}],
        });
        let plan = run(&folder, "plan", Some(rules)).unwrap();
        let looks = looks(&plan).into_iter().flat_map(|look| look.2);
        let is_new = |name: &String| wears.iter().any(|one| one.0 == name);
        looks.filter(is_new).collect::<BTreeSet<_>>()
    };
    assert_eq!(gets("*"), BTreeSet::from(["PlainBoots".to_owned()]));
    // Whoever names the mod wants it for these people.
    assert!(gets("New.esp").contains("ThievesGuildBoots"));
}

/// Or a whole town has the same gloves, because one mod brings one pair.
#[test]
fn few_people_wear_the_only_gloves() {
    let gets = |name: &str, slots: u32, mods: &str| {
        let wears = [(name, slots, NO_ARMOUR, 0, 5, 0)];
        let new = clothes(of_mod(), 0x0100_0000, &wears);
        let folder = city_with(&format!("few-{name}"), &[("New.esp", new.bytes())]);
        let rules = json!({
            "clothes": {"Armoury.esp": null, "Tailor.esp": null},
            "rules": [{"name": "New", "who": {}, "mods": [mods], "kinds": ["simple"]}],
        });
        let plan = run(&folder, "plan", Some(rules)).unwrap();
        let why = "only single pieces such as gloves are there for them";
        let not = plan["not"].as_array().unwrap().iter();
        let keeps = not.filter(|one| one["why"].as_str().unwrap().starts_with(why));
        (looks(&plan).len(), keeps.count())
    };
    let (some, others) = gets("PlainGloves", 0x8, "*");
    let all = some + others;
    assert!(all > 10 && (1..=all / 4).contains(&some), "{some} of {all}");
    // Nobody in this town has shoes.
    assert_eq!(gets("PlainBoots", 0x80, "*"), (all, 0));
    // Whoever chooses the mod for them means all of them.
    assert_eq!(gets("PlainGloves", 0x8, "New.esp"), (all, 0));
}

#[test]
fn it_says_for_whom_the_clothes_are_instead() {
    let own = 0x0100_0000;
    let robes = ["ThalmorRobe", "MonkRobe", "NecromancerRobe", "ArchmageRobe"];
    let plan = |count: usize, kinds: &[&str]| {
        let wears = robes.map(|name| (name, 0x4, NO_ARMOUR, 0, 50, 0));
        let new = clothes(of_mod(), own, &wears[..count]);
        let folder = city_with(&format!("instead{count}"), &[("New.esp", new.bytes())]);
        let who = match kinds {
            [] => json!({"npcs": ["Wizard"]}),
            _ => json!({}),
        };
        let rules = json!({
            "clothes": {"Tailor.esp": null},
            "rules": [{"name": "New", "who": who, "mods": ["*"], "kinds": kinds}],
        });
        run(&folder, "plan", Some(rules)).unwrap()
    };
    let says = |count| {
        let plan = plan(count, &[]);
        problems(&plan)[0].split('.').next().unwrap().to_owned()
    };
    assert_eq!(says(1), "The mods have robes only for the Thalmor");
    assert_eq!(
        says(2),
        "The mods have robes only for priests and the Thalmor"
    );
    let all = "The mods have robes only for necromancers and cultists, priests and others";
    assert_eq!(says(3), all);
    // Also for those who should wear robes, but not for whoever chooses exactly these.
    let chosen = plan(1, &["robes"]);
    assert_eq!(looks(&chosen).len(), 0);
    assert!(problems(&chosen)[0].starts_with(&says(1)));
    let chosen = plan(1, &["robes/thalmor"]);
    assert_eq!(problems(&chosen), [""; 0]);
    assert!(chosen["npcs"].to_string().contains("ThalmorRobe"));
}

#[test]
fn a_crown_goes_with_armor_only_in_one_set() {
    let own = 0x0100_0000;
    const CIRCLET: u32 = 1 << 12;
    let wears = [
        ("Harness", 0x4, HEAVY, 3000, 300, 0),
        ("KingPlate", 0x4, HEAVY, 3000, 300, 0),
        ("SilkRobe", 0x4, NO_ARMOUR, 0, 500, 0),
        ("GoldenCrown", CIRCLET, NO_ARMOUR, 0, 500, 0),
        ("KingCrown", CIRCLET, HEAVY, 900, 500, 0),
    ];
    let new = clothes(of_mod(), own, &wears);
    let folder = city_with("crown", &[("New.esp", new.bytes())]);
    let mut all = Vec::new();
    for kind in ["heavy", "heavy/knight", "strong", "robes"] {
        let rule = json!([{"name": "New", "who": {}, "mods": ["New.esp"], "kinds": [kind]}]);
        all.extend(looks(&run(&folder, "plan", Some(rule)).unwrap()));
    }
    let both = |a: &str, b: &str| {
        let has = |look: &[String], name| look.iter().any(|one| one == name);
        all.iter().any(|look| has(&look.2, a) && has(&look.2, b))
    };
    assert!(both("KingPlate", "KingCrown") && both("SilkRobe", "GoldenCrown"));
    for (body, crown) in [("Harness", "GoldenCrown"), ("Harness", "KingCrown")] {
        assert!(!both(body, crown), "{body} {crown}");
    }
}

/// Thirty bandits in the same artifact would be odd. Whoever names it can have it.
#[test]
fn nobody_gets_what_is_one_of_a_kind() {
    let own = 0x0100_0000;
    let wears = [
        ("Common", 0x4, HEAVY, 3000, 300, 0),
        ("Artifact", 0x4, HEAVY, 3000, 300, ARTIFACT),
        ("Trophy", 0x4, HEAVY, 3000, 300, FOR_QUEST),
        ("Crown", 0x2, HEAVY, 3000, 300, ARTIFACT),
        ("QuestRobe", 0x4, NO_ARMOUR, 0, 5, FOR_QUEST),
    ];
    let new = clothes(of_mod(), own, &wears);
    let new = outfit(new, own | 0xE00, "Hero", &[own | 0xC01]);
    // What somebody has on now still says what goes with it.
    let new = outfit(new, own | 0xE01, "Hermit", &[own | 0xC04]);
    let hermit = [link("DOFT", own | 0xE01), member(0x9A4)];
    let new = new.npc(own | 0xB80, "Hermit", NORD, &hermit);
    let folder = city_with("treasure", &[("New.esp", new.bytes())]);
    let new = json!({"name": "New", "who": {}, "mods": ["New.esp"], "kinds": ["heavy", "strong"]});
    let gets = |clothes: Value| {
        let rules = json!({"clothes": clothes, "rules": [new]});
        let plan = run(&folder, "plan", Some(rules)).unwrap();
        let looks = looks(&plan).into_iter().flat_map(|look| look.2);
        looks
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(gets(json!({})), "Common");
    // The mod has an outfit of just this piece, so we make no second one.
    assert_eq!(gets(json!({"Artifact": "heavy"})), "Common Hero");
    let all = gets(json!({"New.esp": "heavy"}));
    assert!(all.contains("Trophy") && all.contains("Crown"), "{all}");
    let mods = run(&folder, "choices", None).unwrap()["mods"].clone();
    let one = mods
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == "New.esp");
    let why = "it is one of a kind, such as an artifact or something for a quest";
    let unsorted = one.unwrap()["unsorted"][why].as_array().unwrap();
    assert_eq!(unsorted.len(), 6);
    let robes = json!({"name": "R", "who": {"wears": ["robes"]}, "outfits": ["Hero"]});
    let plan = run(&folder, "plan", Some(json!([robes]))).unwrap();
    assert!(looks(&plan).iter().any(|look| look.0 == "Hermit"), "{plan}");
}

/// Only its file says so of the Creation Club, whose sets for everybody are as good as those of mods.
#[test]
fn nobody_gets_the_relics_of_the_creation_club() {
    let own = 0x0100_0000;
    let one = |name| clothes(of_mod(), own, &[(name, 0x4, HEAVY, 3000, 300, 0)]).bytes();
    let files = [
        ("ccBGSSSE021-LordsMail.esl", one("Mail")),
        ("ccbgssse052-ba_iron.esl", one("IronPlate")),
    ];
    let folder = city_with("creations", &files);
    let rules = json!([{"name": "All", "who": {}, "mods": ["*"], "kinds": ["heavy"]}]);
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    let worn: BTreeSet<_> = looks(&plan).into_iter().flat_map(|look| look.2).collect();
    assert!(
        worn.contains("IronPlate") && !worn.contains("Mail"),
        "{worn:?}"
    );
}

#[test]
fn a_mod_with_many_outfits_of_a_kind_does_not_win_more_often() {
    let folder = shop_of_mods("mods-by-kind");
    let clothes = json!({"Outfits.esp": "simple", "One.esp": "simple"});
    let path = folder.0.join("rules.json");
    let (mut single, mut all) = (0, 0);
    for number in 0..40 {
        let rule = json!({"name": format!("{number}"), "who": {},
            "mods": ["Outfits.esp", "One.esp"], "over_others": true});
        let rules = json!({"rules": [rule], "clothes": clothes});
        fs::write(&path, rules.to_string()).unwrap();
        let mut program = program(&folder, "plan");
        program.arg(&path);
        let who = told(&printed(program).unwrap()).0;
        single += who.iter().filter(|line| line.ends_with(": Single")).count();
        all += who.len();
    }
    // Half of them, and not one of 33.
    assert!(
        (all / 3..all * 2 / 3).contains(&single),
        "{single} of {all}"
    );
}

/// SPID puts its outfit on again at each start of the game, over what the player gave them.
#[test]
fn followers_keep_what_they_have() {
    let follower = |faction| [link("DOFT", RAGS), member(BANDITS), member(faction)];
    let mut later = follower(0x5C84D);
    let rank = later[2].len() - 4;
    later[2][rank] = 0xFF;
    let made_from = [base(0, 0), link("RNAM", NORD), link("TPLT", 0x900)];
    let copy = [&made_from[..], &later].concat();
    let world = town()
        .record("FACT", 0x5C84D, "PotentialFollowerFaction", &[])
        .record("FACT", 0x5C84E, "CurrentFollowerFaction", &[])
        .npc(0x920, "Lydia", NORD, &follower(0x5C84D))
        .npc(0x921, "Faendal", NORD, &follower(0x5C84E))
        // So the game marks those who only become one later, with a rank of -1.
        .npc(0x923, "Later", NORD, &later)
        // Bob is no follower, but this one is made from him, and SPID gives it what he gets.
        .record("NPC_", 0x924, "Copy", &copy)
        .npc(0x925, "Tim", CHILD, &follower(0x5C84D))
        // The game picks who this is. As Bob it is none, and gets what Bob gets.
        .list(0x9F0, "Both", &[0x900, 0x920])
        .from(0x926, "Either", NORD, 0x9F0, FACTIONS | INVENTORY);
    let folder = folder("followers", world);
    let bob = line("Outfit", IRON, "900,-924");
    let (plan, first, last) = write(&folder, bandits());
    let why = "can follow you, and keeps the gear that you give";
    let (dressed, not) = told(&plan);
    assert_eq!(dressed, ["Bob: Iron"]);
    assert_eq!(
        not,
        ["Lydia", "Faendal", "Later", "Copy", "Either"].map(|name| format!("{name}: {why}"))
    );
    assert_eq!((&*first, last), ("", bob));

    // Only if the user says so the rules are about them, and need no filter. That is never about
    // a child.
    let people = json!({"followers": true});
    let (plan, _, last) = write(&folder, json!({"rules": bandits(), "people": people}));
    assert_eq!(told(&plan).0.len(), 5);
    assert!(last.contains("0x920~") && last.ends_with("|-C\n") && !last.contains("-T"));
    assert!(!last.contains("0x925~"));

    // Pieces go into what they carry, so the same is true for these.
    let rules = json!([pieces(json!({"npcs": ["Lydia"]}), &["Coat"])]);
    assert_eq!(told(&write(&folder, rules).0).1, [format!("Lydia: {why}")]);
}

/// Whoever the user names stays as they are, whatever else is set.
#[test]
fn some_people_never_change() {
    let copy = |of| {
        let made_from = [base(0, 0), link("RNAM", NORD), link("TPLT", of)];
        [&made_from[..], &[link("DOFT", RAGS)]].concat()
    };
    // SPID gives a copy what the one gets that it is made from. Either is Bob or Gus.
    let world = town()
        .record("NPC_", 0x920, "Second Bob", &copy(0x900))
        .record("NPC_", 0x921, "Second Gus", &copy(0x901))
        .list(0x9F0, "Both", &[0x900, 0x901])
        .from(0x922, "Either", NORD, 0x9F0, TRAITS | INVENTORY);
    let folder = folder("never", world);
    let write = |never: Value| {
        let mut rules = iron();
        rules[0]["over_others"] = json!(true);
        let people = json!({"never": never, "followers": true});
        let (plan, first, _) = write(&folder, json!({"rules": rules, "people": people}));
        (told(&plan), first)
    };
    let ((dressed, not), _) = write(json!([]));
    assert_eq!((dressed.len(), not.len()), (4, 0));
    // In any case, as in the game. One of a mod that is gone does nothing.
    let never = json!(["0x900~skyrim.ESM", "0x921~Skyrim.esm", "0x1~Gone.esp"]);
    let ((dressed, not), first) = write(never);
    assert_eq!(dressed, ["Gus: Iron", "Second Bob: Iron", "Either: Iron"]);
    let why = "you chose that this person never changes";
    assert_eq!(
        not,
        ["Bob", "Second Gus"].map(|name| format!("{name}: {why}"))
    );
    // Either only gets it when it is not Bob.
    let lines = ["920", "922,-900", "901,-921"].map(|npcs| line("Outfit", IRON, npcs));
    assert_eq!(first, lines.concat().replace("-C/-T", "-C"));

    // What Bob and Gus get does not reach it either.
    let ((dressed, _), first) = write(json!(["0x922~Skyrim.esm"]));
    assert_eq!(dressed.len(), 4);
    let lines = ["920,921", "900,901,-922"].map(|npcs| line("Outfit", IRON, npcs));
    assert_eq!(first, lines.concat().replace("-C/-T", "-C"));
}

/// Somebody can have a record for the city and one for a battle. Whoever is left alone in one of
/// them would change in the other, so a window has to know all of them.
#[test]
fn all_records_of_one_person_are_named() {
    let one = |flags, race, name: &str| {
        let who = [base(flags, 0), link("RNAM", race), text("FULL", name)];
        [&who[..], &[link("DOFT", RAGS), member(BANDITS)]].concat()
    };
    const UNIQUE: u32 = 0x20;
    let mut world = town()
        .record("NPC_", 0x920, "UlfCity", &one(UNIQUE, NORD, "Ulf Stone"))
        .record("NPC_", 0x921, "UlfBattle", &one(0, NORD, "ulf stone"))
        .record("NPC_", 0x922, "YoungUlf", &one(0, CHILD, "Ulf Stone"))
        .record("NPC_", 0x923, "Ulfa", &one(1, NORD, "Ulf Stone"));
    // Six with one name are different people, and so are two that are not unique.
    for id in 0x930..0x936 {
        let flags = if id == 0x930 { UNIQUE } else { 0 };
        world = world.record("NPC_", id, "Many", &one(flags, NORD, "Many"));
    }
    for id in 0x940..0x942 {
        world = world.record("NPC_", id, "Two", &one(0, NORD, "Two"));
    }
    let folder = folder("records", world);
    let named = |people: Value| {
        let (plan, _, _) = write(&folder, json!({"rules": bandits(), "people": people}));
        let npcs = ["npcs", "not"].map(|key| plan[key].as_array().unwrap().clone());
        let npcs = npcs.concat().into_iter();
        let mut npcs: Vec<_> = npcs
            .filter(|npc| npc.get("other_records").is_some())
            .map(|npc| (npc["id"].clone(), npc["other_records"].clone()))
            .collect();
        npcs.sort_by_key(|(id, _)| id.to_string());
        npcs
    };
    let [city, battle] = ["0x920~Skyrim.esm", "0x921~Skyrim.esm"];
    let both = [
        (json!(city), json!([battle])),
        (json!(battle), json!([city])),
    ];
    assert_eq!(named(json!({})), both);
    // Also of those who keep what they have.
    assert_eq!(named(json!({ "never": [city] })), both);
}

/// Two holds and two armies, five people of each. Helmets differ in a hold, ranks in an army.
fn war() -> Made {
    let now: [Wear; 5] = [
        ("Yellow", 0x4, 0, 2000, 50, 0),
        ("Red", 0x4, 0, 2000, 50, 0),
        ("Empire", 0x4, 0, 2000, 50, 0),
        ("Officer", 0x4, HEAVY, 3000, 90, 0),
        ("Bear", 0x4, 0, 2000, 50, 0),
    ];
    let mut world = clothes(world(), 0, &now);
    for (name, id) in [
        ("GuardDialogueFaction", 0x9A1),
        ("CWImperialFaction", 0x9A2),
        ("CWSonsFaction", 0x9A3),
    ] {
        world = world.record("FACT", id, name, &[]);
    }
    let sets: [&[u32]; 6] = [
        &[0xC00],
        &[0xC00, BOOTS],
        &[0xC01],
        &[0xC02],
        &[0xC03],
        &[0xC04],
    ];
    for (pieces, id) in sets.into_iter().zip(0xE00..) {
        world = outfit(world, id, &format!("Now{id:X}"), pieces);
    }
    let people = [
        ("Whiterun", 0x9A1, [0xE00, 0xE01]),
        ("Riften", 0x9A1, [0xE02, 0xE02]),
        ("Imperial", 0x9A2, [0xE03, 0xE04]),
        ("Rebel", 0x9A3, [0xE05, 0xE05]),
    ];
    for ((name, faction, wears), start) in people.into_iter().zip((0xB00..).step_by(16)) {
        for n in 0..5 {
            let of = [link("DOFT", wears[n as usize % 2]), member(faction)];
            world = world.npc(start + n, name, NORD, &of);
        }
    }
    world
}

/// What all people with this name get, each only once.
fn uniforms(plan: &Value, name: &str) -> HashSet<String> {
    let npcs = plan["npcs"].as_array().unwrap().iter();
    let those = npcs.filter(|npc| npc["name"] == *name);
    those.map(|npc| npc["gets"]["id"].to_string()).collect()
}

const SIDES: [&str; 4] = ["Whiterun", "Riften", "Imperial", "Rebel"];

#[test]
fn a_hold_and_an_army_have_one_uniform() {
    let armour = |n: usize| -> Vec<Wear> {
        let names = ["Lion", "Tiger", "Eagle", "Boar", "Stag", "Owl"];
        let all = names.iter().map(|name| (*name, 0x4, HEAVY, 3000, 300, 0));
        all.take(n).collect()
    };
    let own = 0x0100_0000;
    // Whole outfits of a mod, and single pieces that the tool combines.
    for (as_sets, n) in [(true, 6), (true, 4), (false, 6)] {
        let mut mod_of = clothes(of_mod(), own, &armour(n));
        for i in 0..if as_sets { n as u32 } else { 0 } {
            let pieces = [own | (0xC00 + i)];
            mod_of = outfit(mod_of, own | (0xE00 + i), &format!("Set{i}"), &pieces);
        }
        let folder = Folder::new(&format!("clothing-uniforms-{as_sets}-{n}"));
        folder.plugins(&[("Skyrim.esm", war().bytes()), ("New.esp", mod_of.bytes())]);
        let plan = write(&folder, everyone(&folder)).0;
        assert_eq!(told(&plan).0.len(), 20, "{plan}");
        let all: Vec<_> = SIDES.map(|name| uniforms(&plan, name)).into();
        assert!(all.iter().all(|one| one.len() == 1), "{all:?}");
        let different: HashSet<_> = all.iter().flatten().collect();
        assert_eq!(different.len(), 4, "{all:?}");
    }
}

#[test]
fn the_armies_never_look_alike() {
    let own = 0x0100_0000;
    let one = clothes(of_mod(), own, &[("Lion", 0x4, HEAVY, 3000, 300, 0)]);
    // The same armour as a piece and as an outfit is no second one.
    let set = clothes(of_mod(), own, &[("Lion", 0x4, HEAVY, 3000, 300, 0)]);
    let set = outfit(set, own | 0xE00, "LionSet", &[own | 0xC00]);
    let folder = Folder::new("clothing-one-uniform");
    for one in [set.bytes(), one.bytes()] {
        folder.plugins(&[("Skyrim.esm", war().bytes()), ("New.esp", one)]);
        let plan = write(&folder, everyone(&folder)).0;
        let [whiterun, riften, imperial, rebel] = SIDES.map(|name| uniforms(&plan, name));
        // Two holds may share one, but only one army gets it.
        assert_eq!((whiterun.len(), riften.len()), (1, 1));
        assert_eq!(imperial.len() + rebel.len(), 1);
        let not = told(&plan).1;
        assert_eq!(not.len(), 5);
        assert!(
            not[0].ends_with(": would look like the other army"),
            "{not:?}"
        );
    }

    // Also with a cloak over it, which may be the same for both.
    let names = ["Lion", "Tiger", "Eagle", "Boar"];
    let armour = names.map(|name| (name, 0x4, HEAVY, 3000, 300, 0));
    let mut new = clothes(of_mod(), own, &armour);
    new = clothes(new, own | 0x40, &[("Cloak", 1 << 16, NO_ARMOUR, 0, 5, 0)]);
    for (name, id) in names.iter().zip(0xC00..) {
        new = outfit(new, own | (id + 0x200), &format!("{name}Set"), &[own | id]);
    }
    let cloaks = Folder::new("clothing-uniform-cloaks");
    cloaks.plugins(&[("Skyrim.esm", war().bytes()), ("New.esp", new.bytes())]);
    for many in 2..=4 {
        let sets = names[..many].iter().map(|name| format!("{name}Set"));
        let outfits: Vec<_> = sets.chain(["Cloak".into()]).collect();
        let who = json!({"groups": ["Soldiers"]});
        let rule = json!({"name": "War", "who": who, "outfits": outfits, "uniform": true});
        let plan = run(&cloaks, "plan", Some(json!([rule]))).unwrap();
        let [imperial, rebel] = ["Imperial", "Rebel"].map(|name| uniforms(&plan, name));
        assert_eq!((imperial.len(), rebel.len()), (1, 1), "{many}");
        assert!(imperial != rebel, "{many}");
        assert!(
            looks(&plan)
                .iter()
                .all(|look| look.2.contains(&"Cloak".into()))
        );
    }

    // Without a uniform everybody chooses alone, as before.
    let mut rules = everyone(&folder);
    for rule in rules.as_array_mut().unwrap() {
        rule.as_object_mut().unwrap().remove("uniform");
    }
    assert_eq!(told(&write(&folder, rules).0).0.len(), 20);
}

/// Forty bandits and ten guards who wear the same, half of them women, and a mod with three
/// armours, also as `sets` if wanted. `stiff` and `other` are what the outfit builder says about their meshes.
fn fits(test: &str, sets: bool, stiff: &[&str], other: &[&str]) -> Folder {
    let own = 0x0100_0000;
    let names = ["Lion", "Tiger", "Eagle"];
    let armour = names.map(|name| (name, 0x4, HEAVY, 3000, 300, 0));
    let boots = ["TallBoots", "LowBoots"].map(|name| (name, 0x80, HEAVY, 800, 30, 0));
    let mut new = clothes(of_mod(), own, &[&armour[..], &boots].concat());
    for (name, id) in names.iter().zip(0xC00..).filter(|_| sets) {
        new = outfit(new, own | (id + 0x200), &format!("{name}Set"), &[own | id]);
    }
    let mut world = town().record("FACT", 0x9A1, "GuardDialogueFaction", &[]);
    for id in 0..50 {
        let faction = if id < 40 { BANDITS } else { 0x9A1 };
        let sex = base(id % 2, 0);
        let fields = [sex, link("RNAM", NORD), link("DOFT", RAGS), member(faction)];
        let name = if id % 2 == 0 { "Man" } else { "Woman" };
        world = world.record("NPC_", 0xB80 + id, name, &fields);
    }
    let folder = Folder::new(&format!("clothing-fits-{test}"));
    folder.plugins(&[("Skyrim.esm", world.bytes()), ("New.esp", new.bytes())]);
    let other = other
        .iter()
        .map(|mesh| json!({"mesh": mesh, "sets": ["A set"]}));
    let list = json!({"bodies": ["CBBE"], "without": other.collect::<Vec<_>>(), "noFiles": stiff});
    fs::write(folder.data().join("Atrium outfits.json"), list.to_string()).unwrap();
    folder
}

/// The armours that these get, as a set of the mod or as a single piece, each only once.
fn armours(plan: &Value, name: &str) -> Vec<String> {
    let all = looks(plan).into_iter().filter(|look| look.0 == name);
    let all = all.flat_map(|look| look.2);
    let all = all.filter(|name| !name.ends_with("Boots"));
    let all: BTreeSet<_> = all.map(|name| name.replace("Set", "")).collect();
    all.into_iter().collect()
}

#[test]
fn what_fits_the_body_comes_first() {
    let who = json!({"factions": ["BanditFaction"]});
    let by_kind = json!([{"name": "New", "who": who, "mods": ["New.esp"], "kinds": ["heavy"]}]);
    let get = |folder: &Folder, rules: &Value| {
        let plan = run(folder, "plan", Some(rules.clone())).unwrap();
        let of = |name| armours(&plan, name).join(" ");
        (of("Man"), of("Woman"), problems(&plan).join("\n"))
    };
    let all = "Eagle Lion Tiger".to_string();
    let none = String::new();

    // Only the men have some that do not fit.
    let (lion, tiger, eagle) = (r"meshes\lion\men", r"meshes\Tiger\men", r"meshes\Eagle\men");
    for sets in [true, false] {
        let folder = fits("first", sets, &[lion], &[tiger, r"meshes\tallboots\men"]);
        let first = (String::from("Eagle"), all.clone(), none.clone());
        assert_eq!(get(&folder, &by_kind), first);
        let plan = run(&folder, "plan", Some(by_kind.clone())).unwrap();
        let tall = looks(&plan).into_iter();
        let tall = tall.filter(|look| look.2.contains(&"TallBoots".into()));
        let tall: HashSet<_> = tall.map(|look| look.0).collect();
        assert_eq!(tall, HashSet::from(["Woman".into()]));
        // Then what does not follow the body, and then what is for another one.
        let folder = fits("second", sets, &[lion, eagle], &[tiger]);
        let second = (String::from("Eagle Lion"), all.clone(), none.clone());
        assert_eq!(get(&folder, &by_kind), second);
    }
    let folder = fits("last", true, &[], &[lion, tiger, eagle]);
    let (men, women, told) = get(&folder, &by_kind);
    assert_eq!((men, women), (all.clone(), all.clone()));
    let why = "Rule \"New\": Some of the clothes are made for another body than yours, such as ";
    let end = ". They may not fit. People who get them: 21.";
    assert!(told.starts_with(why) && told.ends_with(end), "{told}");

    // What a rule names it gives, and says so.
    let named = json!([rule("Named", who.clone(), &["TigerSet", "EagleSet"])]);
    let folder = fits("named", true, &[eagle], &[tiger]);
    let (men, women, told) = get(&folder, &named);
    assert_eq!((&*men, &*women), ("Eagle Tiger", "Eagle Tiger"));
    assert!(told.contains("are made for another body"), "{told}");

    // Without the list, or with one that is damaged, nobody knows.
    let list = folder.data().join("Atrium outfits.json");
    fs::write(&list, "{").unwrap();
    let (men, _, told) = get(&folder, &by_kind);
    assert_eq!(men, all);
    assert!(
        told.starts_with("Atrium outfits.json cannot be read"),
        "{told}"
    );
    fs::remove_file(list).unwrap();
    assert_eq!(get(&folder, &by_kind), (all.clone(), all.clone(), none));
}

/// From below up to here there is a body, and above it a coat.
fn bare_to(to: f32) -> Vec<u8> {
    let coat = made_nif::Plate {
        z: [to, 110.],
        ..made_nif::COAT
    };
    let skin = made_nif::Plate {
        name: "3BA",
        z: [30., to],
        ..made_nif::COAT
    };
    made_nif::nif(&[coat, skin])
}

/// If the game takes one of several coats, the barest of them counts.
#[test]
fn one_bare_coat_in_a_list_is_enough() {
    let own = 0x0100_0000;
    let coat = |name| (name, 0x4, HEAVY, 3000, 300, 0);
    let mut new = clothes(of_mod(), own, &["Eagle", "Lion", "Tiger"].map(coat));
    for (id, name, coats) in [
        (0xE00, "Good", [0xC00, 0xC01]),
        (0xE01, "Mixed", [0xC01, 0xC02]),
    ] {
        let entry = |id: u32| field("LVLO", &[1, own | id, 1].map(u32::to_le_bytes).concat());
        let list = coats.map(entry);
        new = new.record("LVLI", own | (id + 0x100), "", &list);
        new = outfit(new, own | id, name, &[own | (id + 0x100)]);
    }
    let folder = fits("list", false, &[], &[]);
    fs::write(folder.data().join("New.esp"), new.bytes()).unwrap();
    for (name, to) in [("eagle", 40.), ("lion", 40.), ("tiger", 100.)] {
        for sex in ["men", "women"] {
            let file = format!("meshes/{name}/{sex}_1.nif");
            other_mod(&folder, &file, "");
            fs::write(folder.data().join(file), bare_to(to)).unwrap();
        }
    }
    let who = json!({"factions": ["BanditFaction"]});
    let new = json!({"name": "New", "who": who, "mods": ["New.esp"], "kinds": ["heavy"]});
    for covered in [false, true] {
        let rules = json!({"covered": covered, "rules": [new]});
        let plan = run(&folder, "plan", Some(rules)).unwrap();
        let gets: BTreeSet<_> = looks(&plan)
            .into_iter()
            .map(|look| look.2.join(" "))
            .collect();
        assert!(gets.contains("Good"), "{gets:?}");
        assert_eq!(gets.contains("Mixed"), !covered, "{gets:?}");
        assert_eq!(
            plan["bare"].to_string().contains("Mixed"),
            covered,
            "{plan}"
        );
    }
}

/// Who only wants clothes that cover people gets no others, but only where the tool chooses.
#[test]
fn clothes_that_leave_much_bare_can_stay_away() {
    let who = json!({"factions": ["BanditFaction"]});
    let new = json!({"name": "New", "who": who, "mods": ["New.esp"], "kinds": ["heavy"]});
    let rules = |covered: bool, rule: &Value| json!({"rules": [rule], "covered": covered});
    let made = |test: &str, sets: bool, all: &[(&str, f32, f32)]| {
        let folder = fits(test, sets, &[], &[]);
        let boots = [("TallBoots", 30.1, 30.1), ("LowBoots", 109., 109.)];
        for (name, men, women) in all.iter().chain(&boots) {
            for (sex, to) in [("men", men), ("women", women)] {
                let file = format!("meshes/{}/{sex}_1.nif", name.to_lowercase());
                other_mod(&folder, &file, "");
                fs::write(folder.data().join(file), bare_to(*to)).unwrap();
            }
        }
        folder
    };
    let get = |folder: &Folder, rules: Value| {
        let plan = run(folder, "plan", Some(rules)).unwrap();
        let of = |name| armours(&plan, name).join(" ");
        (of("Man"), of("Woman"))
    };
    let (all, none) = (String::from("Eagle Lion Tiger"), String::new());
    // A little less and a little more than one half, of men and of women.
    let some = [
        ("Eagle", 40., 68.),
        ("Lion", 68., 72.),
        ("Tiger", 72., 100.),
    ];
    for sets in [true, false] {
        let folder = made("covered", sets, &some);
        let both = ("Eagle Lion".into(), "Eagle".into());
        assert_eq!(get(&folder, rules(true, &new)), both, "{sets}");
        assert_eq!(
            get(&folder, rules(false, &new)),
            (all.clone(), all.clone()),
            "{sets}"
        );
        // Shoes do not need to cover anybody.
        let plan = run(&folder, "plan", Some(rules(true, &new))).unwrap();
        assert!(sets || plan.to_string().contains("LowBoots"), "{plan}");
        // The plan says which ones stay away, and on whom.
        let bare = |plan: &Value| -> Vec<String> {
            let all = plan["bare"].as_array().into_iter().flatten();
            all.map(|one| {
                format!("{} {} {}", one["name"], one["men"], one["women"]).replace('"', "")
            })
            .collect()
        };
        let pieces = ["Lion false true", "Tiger true true"];
        let with_sets = [&pieces[..], &["LionSet false true", "TigerSet true true"]].concat();
        assert_eq!(bare(&plan), if sets { &with_sets } else { &pieces[..] });
        assert_eq!(
            bare(&run(&folder, "plan", Some(rules(false, &new))).unwrap()),
            [""; 0]
        );
        // The user knows better, but not with a word about a whole mod.
        let mut known = rules(true, &new);
        known["clothes"] = json!({"New.esp": "heavy"});
        assert_eq!(get(&folder, known.clone()), both, "{sets}");
        known["clothes"] = json!({"0xC01~New.esp": "heavy", "0xE01~New.esp": "heavy"});
        let plan = run(&folder, "plan", Some(known.clone())).unwrap();
        assert!(!bare(&plan).join(" ").contains("Tiger"), "{sets}");
        let more = (all.clone(), "Eagle Tiger".to_string());
        assert_eq!(get(&folder, known), more, "{sets}");
        // What a rule names, it gives.
        let named = rule(
            "Named",
            who.clone(),
            &[if sets { "TigerSet" } else { "Tiger" }],
        );
        let tiger = ("Tiger".to_string(), "Tiger".to_string());
        assert_eq!(get(&folder, rules(true, &named)), tiger, "{sets}");
        // Those who come in crowds have several, and none of them is another.
        spid(&folder, [7, 3, 0]);
        let plan = run(&folder, "plan", Some(rules(true, &new))).unwrap();
        for npc in plan["npcs"].as_array().unwrap() {
            let or = npc.get("or").map_or(String::new(), Value::to_string);
            assert!(!or.contains("Tiger"), "{npc}");
            assert!(npc["woman"] == false || !or.contains("Lion"), "{npc}");
        }
        assert!(plan.to_string().contains("\"or\""), "{plan}");

        // A mesh that nobody can read says nothing, so it stays away too.
        fs::write(folder.data().join("meshes/eagle/women_1.nif"), "?").unwrap();
        let plan = run(&folder, "plan", Some(rules(true, &new))).unwrap();
        assert_eq!(armours(&plan, "Woman"), [""; 0]);
        let not = told(&plan).1;
        assert_eq!(not.len(), 20);
        let why = "Woman: all that would fit leaves more of the body bare than it covers";
        assert!(not.iter().all(|not| not == why), "{not:?}");
    }

    // A hold has one uniform, so it is one that covers men and women.
    let names = ["Lion", "Tiger", "Eagle"];
    for (at, name) in names.iter().enumerate() {
        let mut covers = [(40., 68.), (68., 72.), (72., 68.)];
        covers.rotate_right(at);
        let each = names.iter().zip(covers);
        let each: Vec<_> = each
            .map(|(name, (men, women))| (*name, men, women))
            .collect();
        for sets in [true, false] {
            let folder = made("covered-uniform", sets, &each);
            let rules = json!({"covered": true, "rules": everyone(&folder)});
            let plan = run(&folder, "plan", Some(rules)).unwrap();
            let guards = plan["npcs"].as_array().unwrap().iter();
            let guards = guards.filter(|npc| npc["rule"] == "Guards");
            let all: Vec<_> = guards.map(|npc| npc["gets"]["name"].to_string()).collect();
            assert_eq!(all.len(), 10, "{plan}");
            assert!(all[0].contains(name), "{name}, {sets}: {all:?}");
            assert!(
                all.iter().all(|one| *one == all[0]),
                "{name}, {sets}: {all:?}"
            );
        }
    }

    // If there is none, men and women get different ones, and not only the shoes.
    for sets in [true, false] {
        let each = [("Lion", 68., 72.), ("Tiger", 72., 68.), ("Eagle", 72., 72.)];
        let folder = made("covered-two", sets, &each);
        let rules = json!({"covered": true, "rules": everyone(&folder)});
        let plan = run(&folder, "plan", Some(rules)).unwrap();
        let guards = plan["npcs"].as_array().unwrap().iter();
        for guard in guards.filter(|npc| npc["rule"] == "Guards") {
            let name = if guard["woman"] == true {
                "Tiger"
            } else {
                "Lion"
            };
            assert!(
                guard["gets"]["name"].to_string().contains(name),
                "{sets}: {guard}"
            );
        }
    }

    // The next kind counts if a mod has nothing of the first one that covers anybody.
    let bare = some.map(|(name, ..)| (name, 90., 90.));
    let folder = made("bare", true, &bare);
    let mut kinds = new.clone();
    kinds["kinds"] = json!(["heavy", "light"]);
    let plan = run(&folder, "plan", Some(rules(true, &kinds))).unwrap();
    assert_eq!(told(&plan), (vec![], vec![]));
    assert!(problems(&plan)[0].starts_with("The mods have no heavy armor or light armor."));
    assert_eq!(get(&folder, rules(true, &new)), (none.clone(), none));

    // The file for the colours keeps this too.
    let folder = made("covered-once", true, &some);
    let seen = folder.0.join("pictures").join("colours.json");
    let once = || {
        fs::write(folder.0.join("rules.json"), rules(true, &new).to_string()).unwrap();
        let mut program = program(&folder, "plan");
        program.arg("--colours").arg(&seen);
        program.arg(folder.0.join("rules.json"));
        armours(&printed(program).unwrap(), "Woman")
    };
    assert_eq!(once(), ["Eagle"]);
    let mut kept: Value = serde_json::from_slice(&fs::read(&seen).unwrap()).unwrap();
    for one in kept["bare"].as_object_mut().unwrap().values_mut() {
        assert!(one["found"].is_number());
        one["found"] = json!(0.1);
    }
    fs::write(&seen, kept.to_string()).unwrap();
    assert_eq!(once(), ["Eagle", "Lion", "Tiger"]);
    let now: Value = serde_json::from_slice(&fs::read(&seen).unwrap()).unwrap();
    assert_eq!(now["bare"], kept["bare"]);
}

/// Many mods have armour only for women. If the men of a hold cannot have it, the women get what
/// all of them can wear, also if somebody is there whom nothing fits.
#[test]
fn a_uniform_is_one_that_all_can_wear() {
    let own = 0x0100_0000;
    let names = ["GownA", "GownB", "GownC", "GownD", "Lion"];
    for (sets, stranger) in [(true, false), (false, false), (true, true), (false, true)] {
        let armour = names.map(|name| (name, 0x4, HEAVY, 3000, 300, 0));
        let mut new = clothes(of_mod(), own, &armour);
        for (name, id) in names.iter().zip(0xC00..).filter(|_| sets) {
            new = outfit(new, own | (id + 0x200), &format!("{name}Set"), &[own | id]);
        }
        let mut world = town().record("FACT", 0x9A1, "GuardDialogueFaction", &[]);
        let elf = [race_data(false, 1.0), link("KWDA", PEOPLE)];
        world = world.record("RACE", 0x9B0, "ElfRace", &elf);
        for id in 0..12 {
            let race = if stranger && id == 11 { 0x9B0 } else { NORD };
            // The first ones are women.
            let sex = base(u32::from(id < 6), 0);
            let fields = [sex, link("RNAM", race), link("DOFT", RAGS), member(0x9A1)];
            world = world.record("NPC_", 0xB80 + id, "Guard", &fields);
        }
        let folder = Folder::new("clothing-all-can-wear");
        folder.plugins(&[("Skyrim.esm", world.bytes()), ("New.esp", new.bytes())]);
        let mut rules = vec![everyone(&folder)];
        if sets {
            let outfits = names.map(|name| format!("{name}Set"));
            let named = json!({"name": "G", "who": {"groups": ["Guards"]}, "outfits": outfits, "uniform": true});
            rules.push(json!([named]));
        }
        for rules in rules {
            let plan = run(&folder, "plan", Some(rules)).unwrap();
            let guards = looks(&plan).into_iter().filter(|look| look.0 == "Guard");
            let guards: Vec<_> = guards.map(|look| look.2.join(" ")).collect();
            assert_eq!(guards.len(), if stranger { 11 } else { 12 }, "{plan}");
            assert!(
                guards.iter().all(|one| one.contains("Lion")),
                "{sets}: {guards:?}"
            );
        }
    }
}

/// Shoes that all can wear are no reason to leave them in their old clothes.
#[test]
fn a_uniform_is_more_than_shoes() {
    let (own, elf) = (0x0100_0000, 0x9B0);
    let mut new = of_mod();
    let all = [
        ("Lion", 0x4, NORD, NORD),
        ("Fox", 0x4, elf, elf),
        ("Shoes", 0x80, NORD, elf),
    ];
    for ((name, slots, race, other), id) in all.into_iter().zip(own | 0xC00..) {
        let mesh = [
            link("RNAM", race),
            text("MOD2", "a.nif"),
            link("MODL", other),
        ];
        new = new.record("ARMA", id + 0x100, "", &mesh);
        let place = field("BOD2", &[slots, HEAVY].map(u32::to_le_bytes).concat());
        let fields = [place, link("MODL", id + 0x100), link("DNAM", 3000)];
        new = new.record("ARMO", id, name, &fields);
    }
    let mut world = town().record("FACT", 0x9A1, "GuardDialogueFaction", &[]);
    let of_elf = [race_data(false, 1.0), link("KWDA", PEOPLE)];
    world = world.record("RACE", elf, "ElfRace", &of_elf);
    let addon = [link("RNAM", NORD), link("MODL", elf)];
    world = world.record("ARMA", 0x9B1, "ForBoth", &addon);
    let coat = [link("BOD2", 0x4), link("MODL", 0x9B1)];
    world = outfit(
        world.record("ARMO", 0x9B2, "OldCoat", &coat),
        0x9B3,
        "Old",
        &[0x9B2],
    );
    for (id, race) in [NORD, elf, NORD, elf].into_iter().enumerate() {
        let fields = [
            base(0, 0),
            link("RNAM", race),
            link("DOFT", 0x9B3),
            member(0x9A1),
        ];
        let name = if race == elf { "Elf" } else { "Nord" };
        world = world.record("NPC_", 0xB80 + id as u32, name, &fields);
    }
    let folder = Folder::new("clothing-more-than-shoes");
    folder.plugins(&[("Skyrim.esm", world.bytes()), ("New.esp", new.bytes())]);
    let plan = run(&folder, "plan", Some(everyone(&folder))).unwrap();
    for (name, body) in [("Nord", "Lion"), ("Elf", "Fox")] {
        let all = looks(&plan).into_iter().filter(|look| look.0 == name);
        let all: Vec<_> = all.map(|look| look.2).collect();
        assert_eq!(all, [[body, "Shoes"]; 2], "{plan}");
    }
}

/// How much clothes cover is only looked at for adults, and never on what is for children.
#[test]
fn nothing_for_children_is_measured() {
    let own = 0x0100_0000;
    let coat = |name| (name, 0x4, HEAVY, 3000, 300, 0);
    let mut new = clothes(of_mod(), own, &[coat("Lion")]);
    let mesh = [
        link("RNAM", CHILD),
        text("MOD2", "tiny.nif"),
        text("MOD3", "tiny.nif"),
    ];
    new = new.record("ARMA", own | 0xD80, "", &mesh);
    let place = field("BOD2", &[4_u32, HEAVY].map(u32::to_le_bytes).concat());
    let fields = [place, link("MODL", own | 0xD80), link("DNAM", 3000)];
    new = new.record("ARMO", own | 0xC80, "Tiny", &fields);
    new = outfit(new, own | 0xE80, "TinySet", &[own | 0xC80]);
    let folder = folder(
        "measured",
        town().npc(0x930, "Kid", CHILD, &[link("DOFT", RAGS)]),
    );
    let game = fs::read(folder.data().join("Skyrim.esm")).unwrap();
    folder.plugins(&[("Skyrim.esm", game), ("New.esp", new.bytes())]);
    for file in ["lion/men_1.nif", "lion/women_1.nif", "tiny.nif"] {
        let file = format!("meshes/{file}");
        other_mod(&folder, &file, "");
        fs::write(folder.data().join(file), made_nif::nif(&[made_nif::COAT])).unwrap();
    }
    let rules = json!({"covered": true, "clothes": {"Tiny": "heavy", "TinySet": "heavy"},
        "rules": [{"name": "All", "mods": ["New.esp"], "kinds": ["heavy"]}]});
    fs::write(folder.0.join("rules.json"), rules.to_string()).unwrap();
    let seen = folder.0.join("seen").join("colours.json");
    let mut program = program(&folder, "plan");
    program.arg("--colours").arg(&seen);
    program.arg(folder.0.join("rules.json"));
    let plan = printed(program).unwrap();
    assert!(plan["npcs"].to_string().contains("Lion"), "{plan}");
    assert!(!plan["npcs"].to_string().contains("Tiny"), "{plan}");
    let seen: Value = serde_json::from_slice(&fs::read(&seen).unwrap()).unwrap();
    // The coat for men, and the one for women.
    assert_eq!(seen["bare"].as_object().unwrap().len(), 2, "{seen}");
}

/// Men and women of one hold look the same, also if there is nothing that fits both of them.
#[test]
fn a_uniform_stays_one_if_it_fits_only_some() {
    let lion = [r"meshes\lion\men"];
    let tiger_and_eagle = [r"meshes\tiger\women", r"meshes\eagle\women"];
    let folder = fits(
        "uniform",
        true,
        &[],
        &[&lion[..], &tiger_and_eagle].concat(),
    );
    let plan = run(&folder, "plan", Some(everyone(&folder))).unwrap();
    let guards = plan["npcs"].as_array().unwrap().iter();
    let guards = guards.filter(|npc| npc["rule"] == "Guards");
    let all: Vec<_> = guards.map(|npc| npc["gets"]["id"].to_string()).collect();
    assert_eq!(all.len(), 10, "{plan}");
    assert_eq!(all.iter().collect::<HashSet<_>>().len(), 1, "{all:?}");
}

/// Without its mesh a piece is not to be seen, and neither is what it hides.
#[test]
fn nobody_gets_what_has_no_mesh() {
    let own = 0x0100_0000;
    let mut new = of_mod();
    for (id, name, men, women) in [
        (own | 0xC00, "Lion", "there.nif", "gone.nif"),
        (own | 0xC01, "Wolf", "gone.nif", "gone.nif"),
    ] {
        let mesh = [link("RNAM", NORD), text("MOD2", men), text("MOD3", women)];
        let place = field("BOD2", &[4_u32, 0].map(u32::to_le_bytes).concat());
        let fields = [place, link("MODL", id + 0x100)];
        new = new.record("ARMA", id + 0x100, "", &mesh);
        new = new.record("ARMO", id, name, &fields);
        new = outfit(new, id + 0x200, &format!("{name}Set"), &[id]);
    }
    let of = [link("DOFT", RAGS), member(BANDITS)];
    let ann = [&[base(1, 0), link("RNAM", NORD)][..], &of].concat();
    let world = town().record("NPC_", 0x930, "Ann", &ann);
    let folder = Folder::new("clothing-meshes");
    folder.plugins(&[("Skyrim.esm", world.bytes()), ("New.esp", new.bytes())]);
    let who = json!({"factions": ["BanditFaction"]});
    let sets = json!([rule("Sets", who.clone(), &["LionSet", "WolfSet"])]);
    let single = json!([{"name": "Pieces", "who": who, "combine": ["Lion", "Wolf"]}]);
    let get = |rules: &Value| run(&folder, "plan", Some(rules.clone())).unwrap();
    for rules in [&sets, &single] {
        // Nobody knows as long as the archives of the game are not there.
        let plan = get(rules);
        assert_eq!((told(&plan).0.len(), problems(&plan).len()), (2, 0));
    }

    let files: &[Packed] = &[("there.nif", 0, b"")];
    let of_game = archive(105, 0x3, &[("meshes", files)]);
    fs::write(folder.data().join("Skyrim - Meshes0.bsa"), of_game).unwrap();
    let why = "Meshes are missing for 2 of the pieces of New.esp, such as Lion. Nobody gets what \
               would be invisible. Is the mod installed completely?";
    for (rules, lion) in [(&sets, "LionSet"), (&single, "Lion")] {
        let plan = get(rules);
        assert_eq!(told(&plan).0, [format!("Bob: {lion}")]);
        let ann = "Ann: would be invisible, because meshes are missing";
        assert_eq!(told(&plan).1, [ann]);
        assert_eq!(problems(&plan), [why]);
    }
    // What nobody would get is not worth a word.
    assert_eq!(problems(&get(&bandits())), [""; 0]);

    // Nor does anybody get it by dice.
    spid(&folder, [7, 3, 0]);
    let more = ["LionSet", "WolfSet", "Iron", "Steel"];
    let who = json!({"factions": ["BanditFaction"]});
    let plan = get(&json!([rule("Sets", who, &more)]));
    assert_eq!(
        (by_luck(&plan, "Bob").len(), by_luck(&plan, "Ann").len()),
        (2, 1)
    );
}

const SPID: &str = "SKSE/Plugins/po3_SpellPerkItemDistributor.dll";

/// The program file of this version, as far as anybody looks at it.
fn spid(folder: &Folder, [major, minor, patch]: [u16; 3]) {
    // The signature, the version of this part, and that of the file.
    let mut bytes = b"MZ..".to_vec();
    bytes.extend(0xFEEF_04BD_u32.to_le_bytes());
    bytes.extend([0, 0, 1, 0]);
    let numbers = [minor, major, 0, patch, 9, 9];
    bytes.extend(numbers.iter().flat_map(|n| n.to_le_bytes()));
    let path = folder.data().join(SPID);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// The things in the lines of our file that only some of 100 get, and in the others.
fn by_dice(text: &str) -> [Vec<&str>; 2] {
    let dice = text.lines().take_while(|line| line.ends_with("|NONE|15!"));
    let (dice, rest) = text.split_at(dice.map(|line| line.len() + 1).sum());
    assert!(!rest.contains('!'), "{text}");
    [dice, rest].map(|text| {
        let things = text.lines().map(|line| line.split([' ', '~']).nth(2));
        things.map(Option::unwrap).collect()
    })
}

/// The game makes many people of Bob, but there is only one boss.
#[test]
fn bandits_do_not_all_look_the_same() {
    let made = |id, name: &str, race, unique, more: &[Vec<u8>]| {
        let mut fields = vec![text("EDID", name), base(unique, TRAITS), link("RNAM", race)];
        fields.extend([link("DOFT", RAGS), text("FULL", name)]);
        fields.extend_from_slice(more);
        (id, fields)
    };
    // Ned is a bandit who is made from that guard.
    let ned = [member(BANDITS), link("TPLT", 0x911)];
    let mut world = town();
    for (id, fields) in [
        made(0x910, "Boss", NORD, 0x20, &[member(BANDITS)]),
        made(0x913, "Ned", NORD, 0, &ned),
        made(
            0x911,
            "Tom",
            NORD,
            0,
            &[member(GUARDS), link("TPLT", 0x900)],
        ),
        made(
            0x912,
            "Tim",
            CHILD,
            0,
            &[member(BANDITS), link("TPLT", 0x900)],
        ),
    ] {
        world = world.flagged("NPC_", id, 0, &fields);
    }
    // As Ned, but over a list.
    let nia = picked("Nia", TRAITS | INVENTORY, BANDITS);
    world = world.list(0x930, "OnlyTom", &[0x911]);
    world = world.flagged("NPC_", 0x915, 0, &nia);
    for (id, name) in [(0x840, "Gold"), (0x841, "Silk")] {
        let pieces = 0x832_u32.to_le_bytes();
        world = world.record("OTFT", id, name, &[field("INAM", &pieces)]);
    }
    let folder = folder("crowd", world);
    let who = json!({"factions": ["BanditFaction"]});
    // A wolf's clothes suit nobody here.
    let four = ["Iron", "Steel", "Gold", "Silk", "ForAWolf"];
    let rules = json!([rule("Bandits", who.clone(), &four)]);
    let (old, _, same) = write(&folder, rules.clone());
    assert_eq!(by_dice(&same)[0], [""; 0]);
    spid(&folder, [7, 2, 1]);
    assert_eq!(write(&folder, rules.clone()).2, same);

    spid(&folder, [7, 3, 0]);
    let (plan, first, last) = write(&folder, rules.clone());
    assert_eq!(first, "");
    assert_eq!(told(&plan), told(&old));
    let name = |thing: &Value| thing["name"].as_str().unwrap().to_string();
    let [bob, boss, ned] = ["Bob", "Boss", "Ned"].map(|name| {
        let npcs = plan["npcs"].as_array().unwrap();
        npcs.iter().find(|npc| npc["name"] == name).unwrap()
    });
    // All four, one of them for those who have no luck.
    let or = bob["or"].as_array().unwrap();
    let all: BTreeSet<_> = or.iter().chain([&bob["gets"]]).map(name).collect();
    assert_eq!(
        all,
        BTreeSet::from(["Iron", "Steel", "Gold", "Silk"].map(String::from))
    );
    assert_eq!((or.len(), boss.get("or")), (3, None));
    // The lines for Bob leave out the guard, and with him all who are made from him. So Ned has
    // lines of his own.
    let of_ned = ned["or"].as_array().unwrap().len();
    assert_eq!((of_ned, by_luck(&plan, "Nia").len()), (3, 3));
    let [dice, rest] = by_dice(&last);
    let id = |thing: &Value| thing["id"].as_str().unwrap().to_string();
    let short = |thing| id(thing).split('~').next().unwrap().to_string();
    let four: BTreeSet<_> = or.iter().chain([&bob["gets"]]).map(short).collect();
    assert_eq!(
        (dice.len(), rest.contains(&&*short(&bob["gets"]))),
        (7, true)
    );
    assert_eq!(
        BTreeSet::from_iter(dice.iter().map(ToString::to_string)),
        four
    );
    for line in last.lines() {
        // Only who is made from Bob, and neither a guard nor a child.
        let of_bob = line.contains("|0x900~") || line.contains(",0x900~");
        assert_eq!(
            line.contains(",-0x911~") && line.contains(",-0x912~"),
            of_bob,
            "{line}"
        );
        let is_dice = line.ends_with('!');
        assert!(!is_dice || !line.contains("0x910~"), "{line}");
        let of_tom = line.contains("0x913~") || line.contains("0x915~");
        assert!(!is_dice || of_bob != of_tom, "{line}");
    }
    // The other file has its own.
    let mut over = rules.clone();
    over[0]["over_others"] = json!(true);
    let (_, first, rest) = write(&folder, over);
    assert_eq!((&*first, &*rest), (&*last, ""));

    // Soldiers look the same, and with one outfit there is nothing to choose from.
    let mut uniform = rules.clone();
    uniform[0]["uniform"] = json!(true);
    for rules in [uniform, bandits()] {
        let (plan, _, last) = write(&folder, rules);
        assert_eq!(by_dice(&last)[0], [""; 0]);
        assert!(!plan.to_string().contains("\"or\""));
    }
}

/// Who gets shoes may have some already then.
#[test]
fn pieces_go_with_all_outfits_of_a_crowd() {
    let folder = folder("crowd-pieces", town());
    let who = json!({"factions": ["BanditFaction"]});
    // Only one of them has boots.
    let rules = json!([
        rule("Bandits", who.clone(), &["Iron", "Steel"]),
        {"name": "Boots", "who": who, "pieces": ["Boots"]},
    ]);
    let boots = |folder: &Folder| {
        let plan = run(folder, "plan", Some(rules.clone())).unwrap();
        let (gets, _) = told(&plan);
        let unless = plan["npcs"].as_array().unwrap().iter();
        let unless = unless.filter(|npc| npc["what"] == "piece");
        (
            gets,
            unless.map(|npc| npc["unless"].clone()).collect::<Vec<_>>(),
        )
    };
    let (gets, unless) = boots(&folder);
    assert_eq!(gets, ["Bob: Steel", "Bob: Boots"]);
    assert_eq!(unless, [Value::Null]);
    spid(&folder, [7, 3, 4]);
    let (gets, unless) = boots(&folder);
    assert_eq!(gets, ["Bob: Steel", "Bob: Boots"]);
    assert_eq!(
        unless,
        [json!(["it has something else for the same place"])]
    );
}

/// Others only get whole outfits, and only what suits them.
#[test]
fn a_crowd_shares_no_clothes_of_its_own() {
    let pieces = [
        ("Robe", 0x4, BOTH),
        ("Tunic", 0x4, BOTH),
        ("Veil", 0x1000, WOMEN),
        ("Cloak", 0x1_0000, BOTH),
    ];
    let folder = with_wardrobe("crowd-combine", &pieces);
    spid(&folder, [7, 3, 0]);
    // All keep what they wear below it. Tom has something else there, and Kim nothing.
    let more = with_boots(town()).npc(0x914, "Kim", NORD, &[link("DOFT", 0x807)]);
    let plugin = folder.data().join("Skyrim.esm");
    let before = fs::read(&plugin).unwrap();
    fs::write(&plugin, more.bytes()).unwrap();
    let (plan, _, last) = write(&folder, combined(&["Cloak"]));
    let kim = ["Tom: Boots, Coat, Sword, Cloak", "Kim: Cloak"].map(String::from);
    assert!(kim.iter().all(|one| told(&plan).0.contains(one)), "{plan}");
    assert_eq!(by_dice(&last)[0], [""; 0]);
    fs::write(&plugin, before).unwrap();

    let (plan, _, last) = write(&folder, combined(&["Robe", "Tunic", "Veil", "Cloak"]));
    assert!(!by_dice(&last)[0].is_empty());
    let npcs = plan["npcs"].as_array().unwrap();
    // Ann is the only woman.
    let veils = |npc: &&Value| npc["gets"]["name"].as_str().unwrap().contains("Veil");
    let veils: Vec<_> = npcs.iter().filter(veils).map(|npc| &npc["name"]).collect();
    assert_eq!((npcs.len(), veils), (63, vec![&json!("Ann")]));
    for npc in npcs.iter().filter(|npc| npc["name"] != "Ann") {
        for thing in npc["or"].as_array().unwrap() {
            let name = thing["name"].as_str().unwrap();
            assert!(name.contains("Robe") || name.contains("Tunic"), "{npc}");
            assert!(!name.contains("Veil"), "{npc}");
            assert!(!thing["pieces"].as_array().unwrap().is_empty());
        }
    }
}

/// What some of those with this name wear instead, each only once.
fn by_luck(plan: &Value, name: &str) -> BTreeSet<String> {
    let npcs = plan["npcs"].as_array().unwrap().iter();
    let or = npcs.filter(|npc| npc["name"] == name && npc["what"] == "outfit");
    let or = or.flat_map(|npc| npc["or"].as_array().into_iter().flatten());
    or.map(|thing| thing["name"].as_str().unwrap().into())
        .collect()
}

/// 40 bandits in rags, half of them women, and outfits of three mods.
#[test]
fn dice_only_give_what_suits_each() {
    let all =
        |names: &[&str]| -> BTreeSet<String> { names.iter().map(|n| n.to_string()).collect() };
    let who = json!({"factions": ["BanditFaction"]});
    // What is built for the body comes first here too.
    let by_kind = json!([{"name": "New", "who": who, "mods": ["New.esp"], "kinds": ["heavy"]}]);
    let folder = fits("crowd", true, &[], &[r"meshes\Wolf\men"]);
    spid(&folder, [7, 3, 0]);
    let plan = run(&folder, "plan", Some(by_kind)).unwrap();
    let man = by_luck(&plan, "Man");
    assert!(
        !man.is_empty() && !man.iter().any(|name| name.contains("Wolf")),
        "{man:?}"
    );

    // They wear the rags already.
    let named = json!([rule("Named", who.clone(), &["Rags", "Iron", "Steel"])]);
    let (plan, _, last) = write(&folder, named);
    assert_eq!(by_luck(&plan, "Man"), all(&["Iron", "Steel"]));
    assert!(!last.contains("0x803~"), "{last}");

    // A man would be invisible in what has no mesh for him.
    let dress = Made::new(LIGHT, &["Skyrim.esm"])
        .record(
            "ARMA",
            0x0100_0802,
            "",
            &[link("RNAM", NORD), text("MOD3", "a.nif")],
        )
        .record(
            "ARMO",
            0x0100_0803,
            "Gown",
            &[link("BOD2", 0x4), link("MODL", 0x0100_0802)],
        );
    let dress = outfit(dress, 0x0100_0804, "GownSet", &[0x0100_0803]);
    // SPID cannot read this name.
    let broken = outfit(
        Made::new(LIGHT, &["Skyrim.esm"]),
        0x0100_0800,
        "Broken",
        &[0x832],
    );
    let mut list = fs::read_to_string(folder.list()).unwrap();
    for (name, plugin) in [("Dress.esp", dress), ("A+B.esp", broken)] {
        fs::write(folder.data().join(name), plugin.bytes()).unwrap();
        list += &format!("*{name}\r\n");
    }
    fs::write(folder.list(), list).unwrap();
    let named = json!([rule("Named", who.clone(), &["GownSet", "Iron", "Steel"])]);
    let plan = run(&folder, "plan", Some(named)).unwrap();
    assert_eq!(by_luck(&plan, "Man"), all(&["Iron", "Steel"]));
    assert_eq!(by_luck(&plan, "Woman"), all(&["GownSet", "Iron", "Steel"]));

    // The same with single pieces, and women share these among themselves.
    let mut pieces = rule("Pieces", who.clone(), &[]);
    pieces["combine"] = json!(["Gown", "Lion", "LowBoots"]);
    let plan = run(&folder, "plan", Some(json!([pieces]))).unwrap();
    let gown = |name| by_luck(&plan, name).iter().any(|one| one.contains("Gown"));
    assert_eq!([gown("Man"), gown("Woman")], [false, true], "{plan}");

    // Who gets nothing gets nothing by luck either.
    let named = json!([rule("Named", who, &["Broken", "Iron", "Steel"])]);
    let (plan, _, last) = write(&folder, named);
    let not = plan["not"].as_array().unwrap();
    assert!(!not.is_empty() && not.len() < 40, "{}", not.len());
    for npc in not {
        assert!(!last.contains(npc["id"].as_str().unwrap()), "{npc}");
    }
    assert_eq!(by_luck(&plan, "Man"), all(&["Iron", "Steel"]));
}

/// There are only six for each rule, and one mod or one race should not take them all.
#[test]
fn dice_are_shared_fairly() {
    let who = json!({"factions": ["BanditFaction"]});
    let of_mod = |names: &[String]| {
        let mut plugin = Made::new(LIGHT, &["Skyrim.esm"]);
        for (name, id) in names.iter().zip(0x0100_0800..) {
            plugin = outfit(plugin, id, name, &[0x832]);
        }
        plugin.bytes()
    };
    let many: Vec<_> = (0..30).map(|id| format!("Many{id}")).collect();
    let plugins = [
        ("Skyrim.esm", town().bytes()),
        ("Many.esp", of_mod(&many)),
        ("One.esp", of_mod(&["One".into()])),
        ("Two.esp", of_mod(&["Two".into()])),
    ];
    let folder = Folder::new("clothing-fair-mods");
    folder.plugins(&plugins);
    spid(&folder, [7, 3, 0]);
    for number in 0..5 {
        let mods = rule(
            &number.to_string(),
            who.clone(),
            &["Many.esp", "One.esp", "Two.esp"],
        );
        let plan = run(&folder, "plan", Some(json!([mods]))).unwrap();
        let mut bob = by_luck(&plan, "Bob");
        assert_eq!(bob.len(), 6);
        bob.insert(plan["npcs"][0]["gets"]["name"].as_str().unwrap().into());
        assert!(bob.contains("One") && bob.contains("Two"), "{bob:?}");
    }

    // More Nords than orcs, and each has clothes that do not suit the others.
    let orc = [race_data(false, 1.0), link("KWDA", PEOPLE)];
    let mut world = town()
        .record("RACE", 0x851, "OrcRace", &orc)
        .record("ARMA", 0x852, "ForOrcs", &[link("RNAM", 0x851)])
        .record(
            "ARMO",
            0x853,
            "Hide",
            &[link("BOD2", 0x4), link("MODL", 0x852)],
        );
    let mut names = Vec::new();
    for id in 0..10 {
        world = world.man(0xA00 + id, "Nord", BANDITS);
        if id < 8 {
            let orc = [link("DOFT", 0x809), member(BANDITS)];
            world = world.npc(0xA20 + id, "Orc", 0x851, &orc);
        }
        for (id, name, piece) in [
            (0x860 + id, "ForNords", 0x832),
            (0x870 + id, "ForOrcs", 0x853),
        ] {
            names.push(format!("{name}{id}"));
            world = outfit(world, id, &names[names.len() - 1], &[piece]);
        }
    }
    let folder = self::folder("fair-races", world);
    spid(&folder, [7, 3, 0]);
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let plan = run(&folder, "plan", Some(json!([rule("Both", who, &names)]))).unwrap();
    assert_eq!(
        ["Nord", "Orc"].map(|name| by_luck(&plan, name).len()),
        [3, 3]
    );
}

/// Also for those that the game only puts together later.
#[test]
fn pieces_leave_room_for_what_dice_give() {
    let world = town()
        .list(0x930, "OnlyBob", &[0x900])
        // Wears what Bob wears.
        .flagged(
            "NPC_",
            0x931,
            0,
            &picked("Guard", TRAITS | INVENTORY, GUARDS),
        )
        // Is as Bob in everything, and has a rule of its own.
        .flagged(
            "NPC_",
            0x932,
            0,
            &picked("Either", TRAITS | FACTIONS | INVENTORY, GUARDS),
        );
    let folder = folder("dice-room", world);
    // Only one of them has boots.
    let two = ["Iron", "Steel"];
    let rules = json!([
        rule("Bandits", json!({"factions": ["BanditFaction"]}), &two),
        rule("One", json!({"npcs": ["Either"]}), &two),
        pieces(json!({"npcs": ["Guard"]}), &["Boots"]),
        pieces(json!({"factions": ["BanditFaction"]}), &["Boots"]),
    ]);
    spid(&folder, [7, 3, 0]);
    let (plan, _, last) = write(&folder, rules);
    let guard = plan["npcs"].as_array().unwrap().iter();
    let guard: Vec<_> = guard.filter(|npc| npc["name"] == "Guard").collect();
    assert_eq!(guard.len(), 1);
    assert_eq!(
        guard[0]["unless"],
        json!(["it has something else for the same place"])
    );
    let boots = last.lines().filter(|line| line.contains("Item = 0x801~"));
    let boots: Vec<_> = boots.filter(|line| line.contains("0x900~")).collect();
    assert!(boots[0].contains(",-0x932~"), "{last}");
}

/// SPID looks at each of these lines for everybody whom the game loads.
#[test]
fn there_is_an_end_to_dice() {
    let mut world = town();
    for id in 0..1100 {
        world = world.man(0x2000 + id, &format!("Bandit{id}"), BANDITS);
    }
    for id in 0..9 {
        let pieces = 0x832_u32.to_le_bytes();
        world = world.record(
            "OTFT",
            0x840 + id,
            &format!("New{id}"),
            &[field("INAM", &pieces)],
        );
    }
    let folder = folder("many-dice", world);
    spid(&folder, [7, 3, 0]);
    let new: Vec<_> = (0..9).map(|id| format!("New{id}")).collect();
    let new: Vec<_> = new.iter().map(String::as_str).collect();
    let who = json!({"factions": ["BanditFaction"]});
    let few = json!({"npcs": ["Gus"]});
    let rules = json!([rule("Many", who, &new), rule("Few", few, &new)]);
    let (plan, _, last) = write(&folder, rules);
    let things = by_dice(&last)[0].clone();
    // Six for Gus. A line has at most 100 names, and nobody wears what they have anyway.
    assert!((50..=60).contains(&things.len()), "{}", things.len());
    let npcs = plan["npcs"].as_array().unwrap();
    for npc in npcs {
        let or = npc["or"].as_array().unwrap();
        let most = if npc["name"] == "Gus" { 6..=6 } else { 3..=6 };
        assert!(most.contains(&or.len()), "{npc}");
        assert!(!or.contains(&npc["gets"]), "{npc}");
    }
}

/// SPID rolls its dice by the text of a line, so one that changes gives everybody in it other
/// clothes.
#[test]
fn a_crowd_keeps_its_clothes_after_the_next_save() {
    let who = json!({"factions": ["BanditFaction"]});
    let of_mod = |start: u32, count: u32| {
        let mut plugin = Made::new(LIGHT, &["Skyrim.esm"]);
        for id in 0..count {
            plugin = outfit(
                plugin,
                0x0100_0800 + id,
                &format!("New{}", start + id),
                &[0x832],
            );
        }
        plugin.bytes()
    };
    let mut world = town();
    for id in 0..150 {
        world = world.man(0x2000 + id, &format!("Bandit{id}"), BANDITS);
    }
    let folder = Folder::new("clothing-kept-dice");
    let with = |world: &Made, more: &[(&str, Vec<u8>)]| {
        let own = [("Skyrim.esm", world.bytes()), ("New.esp", of_mod(0, 8))];
        folder.plugins(&[&own[..], more].concat());
    };
    with(&world, &[]);
    spid(&folder, [7, 3, 0]);
    let rules = |more: Value| {
        let mut all = json!({"rules": [rule("Many", who.clone(), &["New.esp"])]});
        all.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        all
    };
    let dice = |text: &str| -> Vec<String> {
        let lines = text.lines().filter(|line| line.ends_with('!'));
        lines.map(String::from).collect()
    };
    let deployed = |rules: Value| {
        let (plan, first, last) = write(&folder, rules);
        for (name, text) in [(FIRST, first), (LAST, last.clone())] {
            fs::write(folder.data().join(name), format!("; Ours\n{text}")).unwrap();
        }
        (plan, last)
    };
    let (plan, before) = deployed(rules(json!({})));
    assert_eq!(dice(&before).len(), 12);
    // The window compares the files, so what is saved must not count as new.
    assert_eq!(write(&folder, rules(json!({}))).2, before);
    assert_eq!(write(&folder, rules(json!({}))).0["npcs"], plan["npcs"]);

    // One more bandit gets lines of his own, before those without dice.
    let mut more = world.man(0x2FFF, "Late", BANDITS);
    with(&more, &[]);
    let (plan, late) = deployed(rules(json!({})));
    let (old, new) = (dice(&before), dice(&late));
    assert_eq!(new[..12], old[..]);
    assert_eq!((new.len(), by_luck(&plan, "Late").len()), (18, 6));
    assert!(
        new[12..]
            .iter()
            .all(|line| line.contains("|0x2FFF~Skyrim.esm|"))
    );
    assert_eq!(write(&folder, rules(json!({}))).2, late);

    // Only the lines with somebody who has to be left out change.
    let never = json!({"people": {"never": ["0x2003~Skyrim.esm"]}});
    let (_, _, now) = write(&folder, rules(never));
    let (his, others): (Vec<_>, Vec<_>) = new
        .iter()
        .cloned()
        .partition(|line| line.contains("0x2003~"));
    assert!((5..=6).contains(&his.len()), "{}", his.len());
    assert_eq!(dice(&now)[..others.len()], others[..]);
    assert!(!now.contains("0x2003~"));

    // And those with an outfit that nobody shall wear any more. The others are enough.
    let gone = plan["npcs"][0]["or"][0].clone();
    let mut fewer = rules(json!({}));
    let names = (0..8)
        .map(|id| format!("New{id}"))
        .filter(|name| gone["name"] != **name);
    fewer["rules"][0]["outfits"] = names.collect();
    let gone = format!("Outfit = {}|", gone["id"].as_str().unwrap());
    let others: Vec<_> = new
        .iter()
        .filter(|line| !line.starts_with(&gone))
        .cloned()
        .collect();
    assert_eq!((others.len(), dice(&write(&folder, fewer).2)), (15, others));

    // A mod with other clothes changes nothing for those who have enough to choose from.
    with(&more, &[("Other.esp", of_mod(50, 5))]);
    let mut both = rules(json!({}));
    both["rules"][0]["outfits"] = json!(["New.esp", "Other.esp"]);
    let (_, _, now) = write(&folder, both);
    assert_eq!(dice(&now), dice(&late));

    // With far more people than before, it is better to deal anew.
    for id in 0..900 {
        more = more.man(0x3000 + id, &format!("Horde{id}"), BANDITS);
    }
    with(&more, &[]);
    let (plan, now) = deployed(rules(json!({})));
    assert!(dice(&now).len() <= 60);
    assert!(by_luck(&plan, "Horde899").len() >= 3);
    assert_eq!(write(&folder, rules(json!({}))).2, now);
}

#[test]
fn it_says_who_changes_and_gives_one_person_something_else() {
    let new = ["New0", "New1", "New2", "New3", "New4"];
    let coats = ["Coat0", "Coat1", "Coat2", "Coat3", "Coat4"];
    let mut world = clothes(
        town(),
        0,
        &coats.map(|name| (name, 0x4, NO_ARMOUR, 0, 5, 0)),
    );
    for (id, name) in (0..).zip(new) {
        world = world.man(0x2000 + id, &format!("Smith{id}"), BANDITS);
        world = outfit(world, 0x840 + id, name, &[0xC00 + id]);
    }
    let folder = folder("turns", world);
    let outfits = json!({"rules": [rule("All", json!({"factions": ["BanditFaction"]}), &new)]});
    let with = |turns: Value| {
        let mut rules = outfits.clone();
        rules["turns"] = turns;
        rules
    };
    let (plan, first, last) = write(&folder, outfits.clone());
    assert_eq!(plan.get("changes"), None);
    let one = |plan: &Value, id: &str| {
        let mut all = plan["npcs"].as_array().unwrap().iter();
        all.find(|npc| npc["id"] == id).unwrap().clone()
    };
    let id = "0x2001~Skyrim.esm";
    let old = one(&plan, id);
    assert_eq!(old["more"], true);
    for (name, text) in [(FIRST, first), (LAST, last)] {
        fs::write(folder.data().join(name), format!("; Ours\n{text}")).unwrap();
    }
    assert_eq!(write(&folder, outfits.clone()).0["changes"], json!({}));

    // Who picks the piece that somebody has on already changes nothing.
    let mut picked = outfits.clone();
    let piece = old["gets"]["name"].as_str().unwrap().replace("New", "0xC0") + "~Skyrim.esm";
    let who = json!({"name": "Smith1", "who": {"npcs": [id]}, "outfits": [piece]});
    picked["rules"].as_array_mut().unwrap().insert(0, who);
    let plan = write(&folder, picked).0;
    assert_ne!(one(&plan, id)["gets"]["id"], old["gets"]["id"]);
    assert_eq!(plan["changes"], json!({}));

    // Each turn is another one, and nobody else changes.
    let mut seen = vec![old["gets"]["name"].clone()];
    for turn in 1..new.len() {
        let (plan, ..) = write(&folder, with(json!({ id: turn, "0x1~Gone.esp": 1 })));
        assert_eq!(plan["changes"], json!({ id: old["gets"]["name"] }));
        let now = one(&plan, id)["gets"]["name"].clone();
        assert!(!seen.contains(&now), "{now}");
        seen.push(now);
    }
    // After the last one it starts again.
    let (plan, ..) = write(&folder, with(json!({ id: new.len() })));
    assert_eq!(plan["changes"], json!({}));
    // Whoever keeps their own clothes from now on changes too.
    let mut never = outfits.clone();
    never["people"] = json!({"never": [id]});
    let (plan, ..) = write(&folder, never);
    assert_eq!(plan["changes"], json!({ id: old["gets"]["name"] }));
    // With only one there is nothing else.
    let single = rule("All", json!({"factions": ["BanditFaction"]}), &new[..1]);
    let (plan, ..) = write(&folder, json!({ "rules": [single] }));
    assert_eq!(one(&plan, id).get("more"), None);
}

/// What stands in our file is only a proposal. It is checked as if it were new.
#[test]
fn an_old_line_reaches_nobody_that_it_must_not() {
    let world = town().man(0x910, "Rob", BANDITS).npc(
        0x911,
        "Tim",
        CHILD,
        &[link("DOFT", RAGS), member(BANDITS)],
    );
    let ann = [
        text("EDID", "Ann"),
        base(0, TRAITS),
        link("RNAM", CHILD),
        link("DOFT", RAGS),
        member(BANDITS),
        link("TPLT", 0x910),
    ];
    let folder = folder("old-dice", world.flagged("NPC_", 0x912, 0, &ann));
    spid(&folder, [7, 3, 0]);
    let rules = || {
        json!([rule(
            "Bandits",
            json!({"factions": ["BanditFaction"]}),
            &["Iron", "Steel"]
        )])
    };
    let write_with = |lines: &str| {
        fs::write(folder.data().join(LAST), lines).unwrap();
        write(&folder, rules()).2
    };
    let right = write_with("");
    let good = "Outfit = 0x804~Skyrim.esm|NONE|0x900~Skyrim.esm|NONE|-C/-T|NONE|15!";
    assert!(write_with(good).starts_with(good));
    for bad in [
        // A child, one who is made from a man, a guard, somebody who is not there, and nobody.
        good.replace("0x900~", "0x911~"),
        good.replace("0x900~", "0x910~"),
        good.replace("0x900~Skyrim.esm", "0x900~Skyrim.esm,0x911~Skyrim.esm"),
        good.replace("0x900~", "0x901~"),
        good.replace("0x900~Skyrim.esm", "0x900~Gone.esp"),
        good.replace("0x900~Skyrim.esm", "NONE"),
        // Another outfit, other dice, and somebody who can follow.
        good.replace("0x804~", "0x809~"),
        good.replace("0x804~", "0x99~"),
        good.replace("15!", "90!"),
        good.replace("-C/-T", "-C"),
        good.replace("-C/-T", "NONE"),
        good.replace("|15!", "|15! ; hello"),
    ] {
        assert_eq!(write_with(&bad), right, "{bad}");
    }
}

#[test]
fn names_faulty_versions_of_spid() {
    let folder = folder("versions", town());
    let problems_with = |version: [u16; 3], rules: Value| {
        spid(&folder, version);
        let plan = run(&folder, "plan", Some(rules)).unwrap();
        problems(&plan).join("; ")
    };
    for (version, what) in [
        ([5, 9, 9], "SPID 5.9.9 does not always put the clothes on"),
        ([6, 4, 9], "SPID 6.4.9 does not"),
        ([6, 5, 0], "SPID 6.5.0 can leave people naked"),
        ([6, 8, 2], "SPID 6.8.2 can leave"),
        ([6, 8, 3], "SPID 6.8.3 does not"),
        ([7, 2, 1], "SPID 7.2.1 does not"),
        ([7, 3, 1], "SPID 7.3.1 sometimes leaves people"),
        ([7, 3, 3], "SPID 7.3.3 sometimes"),
    ] {
        let told = problems_with(version, bandits());
        assert!(told.starts_with(what), "{told}");
    }
    for good in [[7, 3, 0], [7, 3, 4], [7, 4, 1], [8, 0, 0]] {
        assert_eq!(problems_with(good, bandits()), "");
    }
    // One that is not deployed yet counts.
    problems_with([7, 3, 3], bandits());
    let list = folder.0.join("over.txt");
    fs::write(&list, "skse/plugins/PO3_SpellPerkItemDistributor.dll\t").unwrap();
    let mut program = program(&folder, "plan");
    program.arg(folder.0.join("rules.json"));
    program.arg("--over").arg(list);
    assert_eq!(problems(&printed(program).unwrap()), [""; 0]);
    // Without anybody to dress it does not matter.
    assert_eq!(problems_with([6, 5, 0], json!([])), "");
    fs::write(folder.data().join(SPID), 0xFEEF_04BD_u32.to_le_bytes()).unwrap();
    assert_eq!(
        problems(&run(&folder, "plan", Some(bandits())).unwrap()),
        [""; 0]
    );
}

#[test]
fn names_empty_outfits_of_other_mods() {
    let folder = folder("empty", town());
    install(&folder, NEW[0], NEW[1]);
    other_mod(
        &folder,
        "Other_DISTR.ini",
        "Outfit = Nothing|NONE|Bob\nSleepOutfit = 0x807~Skyrim.esm\nOutfit = Iron|NONE|Bob\n",
    );
    let faults = check(&folder);
    let wrong = faults[0]["wrong"].as_array().unwrap();
    let lines: Vec<_> = wrong.iter().map(|one| one["line"].as_u64()).collect();
    assert_eq!((faults.len(), lines), (1, vec![Some(1), Some(2)]));
    let why = "The outfit Nothing is empty. Who gets it has no clothes on.";
    assert_eq!(wrong[0]["why"], why);
}

/// The new results of other tools, before they are deployed.
#[test]
fn sees_what_is_not_deployed_yet() {
    let own = 0x0100_0000;
    let mesh = |men: &str| [link("RNAM", NORD), text("MOD2", men)];
    let place = field("BOD2", &[4_u32, 0].map(u32::to_le_bytes).concat());
    let of_mod = of_mod()
        .record("ARMA", own | 0xD00, "", &mesh("new.nif"))
        .record(
            "ARMO",
            own | 0xC00,
            "Lion",
            &[place, link("MODL", own | 0xD00)],
        );
    let of_mod = outfit(of_mod, own | 0xE00, "LionSet", &[own | 0xC00]);
    let folder = Folder::new("clothing-over");
    folder.plugins(&[("Skyrim.esm", town().bytes()), ("New.esp", of_mod.bytes())]);
    let of_game = archive(105, 0x3, &[("meshes", &[("a.nif", 0, b"")])]);
    fs::write(folder.data().join("Skyrim - Meshes0.bsa"), of_game).unwrap();
    other_mod(&folder, "Old_DISTR.ini", "Outfit = Steel|NONE|Bob");
    let put = |name: &str, bytes: &[u8]| {
        let path = folder.0.join(name);
        fs::write(&path, bytes).unwrap();
        path.display().to_string()
    };
    let rules = put(
        "r.json",
        &serde_json::to_vec(&json!({"rules": [
            rule("All", json!({}), &["LionSet"])
        ]}))
        .unwrap(),
    );
    let plan = |lines: &[String]| {
        let list = put("over.txt", lines.join("\n").as_bytes());
        let mut program = program(&folder, "plan");
        // In this order Atrium asks.
        program.args(["--over", &list, &rules]);
        told(&printed(program).unwrap())
    };
    let gone = "Old_DISTR.ini\t".to_string();
    let bob = "Bob: another mod dresses them (Old_DISTR.ini, line 1)";
    let gus = "Gus: would be invisible, because meshes are missing";
    assert_eq!(plan(&[]), (vec![], [bob, gus].map(String::from).into()));

    // The mesh is new, one file for SPID is gone, and another one is new.
    let nif = format!("Meshes\\New.nif\t{}", put("1", b""));
    let new = format!("X_DISTR.ini\t{}", put("2", b"Outfit = Steel|NONE|Gus"));
    let gus = "Gus: another mod dresses them (X_DISTR.ini, line 1)";
    assert_eq!(
        plan(&[gone.clone(), nif.clone(), new]),
        (vec!["Bob: LionSet".into()], vec![gus.into()])
    );

    // A child stays out if its plugin only comes this way.
    let kid = town().npc(0x930, "Kid", CHILD, &[link("DOFT", RAGS), member(BANDITS)]);
    let kid = format!("Skyrim.esm\t{}", put("3", &kid.bytes()));
    let (dressed, not) = plan(&[gone, nif, kid]);
    assert_eq!(dressed, ["Bob: LionSet", "Gus: LionSet"]);
    assert_eq!(not, [""; 0]);

    // The same for the rules of SkyPatcher, and for the version of SPID.
    let of_npcs = "SKSE/Plugins/SkyPatcher/npc";
    let deployed = folder.data().join(of_npcs).join("mod");
    fs::create_dir_all(&deployed).unwrap();
    fs::write(folder.data().join(SKYPATCHER_ITSELF), "").unwrap();
    let steel = "filterByNpcs=Skyrim.esm|900:outfitDefault=Skyrim.esm|805";
    fs::write(deployed.join("old.ini"), steel).unwrap();
    let old = "Old_DISTR.ini\t".to_string();
    let nif = format!("meshes/new.nif\t{}", put("1", b""));
    let (dressed, not) = plan(&[old.clone(), nif.clone()]);
    assert_eq!(dressed, ["Gus: LionSet"]);
    assert_eq!(
        not,
        ["Bob: another mod dresses them (SkyPatcher: mod/old.ini, line 1)"]
    );
    let gone = r"skse\plugins\skypatcher\NPC\Mod\Old.ini".to_string() + "\t";
    let steel = put("4", steel.replace("900", "901").as_bytes());
    let new = format!("SKSE\\Plugins\\SkyPatcher\\npc\\Other\\New.ini\t{steel}");
    let (dressed, not) = plan(&[old, nif, gone, new]);
    assert_eq!(dressed, ["Bob: LionSet"]);
    assert_eq!(
        not,
        ["Gus: another mod dresses them (SkyPatcher: Other/New.ini, line 1)"]
    );

    for wrong in [vec!["plan", "--over"], vec!["check", "--over", "over.txt"]] {
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-clothing"));
        let message = printed({
            program.args(wrong);
            program
        });
        assert!(message.unwrap_err().contains("--over <file>"));
    }
}

const HAT: u32 = 0x2;
const HANDS: u32 = 0x8;
const FEET: u32 = 0x80;

/// 100 women and 100 men with simple clothes, 20 of each with armor, and 10 guards of Whiterun with
/// theirs. The mods have something of many types.
fn county(test: &str) -> Folder {
    let guard: [Wear; 1] = [("WhiterunGuardArmor", 0x4, HEAVY, 2500, 100, 0)];
    let mut world = clothes(city(), 0x100, &guard);
    world = outfit(world, 0xEF0, "GuardSet", &[0xD00]);
    world = world.record("FACT", 0x9B0, "GuardFactionWhiterun", &[]);
    world = world.record("FACT", 0x9B1, "CWSonsFactionOld", &[]);
    for id in 0..250 {
        let sex = base(id % 2, 0);
        let (name, wears, faction) = match id {
            0..200 => ("Folk", 0xE01, 0x9A4),
            200..240 => ("Fighter", 0xE03, BANDITS),
            _ => ("Watch", 0xEF0, 0x9B0),
        };
        let name = format!("{name}{id}");
        let fields = [
            sex,
            link("RNAM", NORD),
            link("DOFT", wears),
            member(faction),
        ];
        world = world.record("NPC_", 0x2000 + id, &name, &fields);
    }
    for id in 0..20 {
        let of_town = [base(id % 2, 0), link("DOFT", 0xE01), member(0x9A4)];
        world = world.npc(0x2200 + id, "Kid", CHILD, &of_town);
    }
    // Twenty who have a record for the town and one for a battle.
    for id in 0..40 {
        let of_both = [
            base((id / 2 % 2) | 0x20, 0),
            link("RNAM", NORD),
            text("FULL", &format!("Hero{}", id / 2)),
            link("DOFT", [0xE01, 0xE03][id as usize % 2]),
            member(0x9A4),
        ];
        world = world.record("NPC_", 0x2300 + id, &format!("HeroRecord{id}"), &of_both);
    }
    let own = 0x0100_0000;
    let new: [Wear; 13] = [
        ("LeatherArmor", 0x4, 0, 2000, 50, 0),
        ("LeatherBoots", FEET, 0, 500, 50, 0),
        ("PlainRobes", 0x4, NO_ARMOUR, 0, 50, 0),
        ("SimpleShirt", 0x4, NO_ARMOUR, 0, 5, 0),
        ("SexyShirt", 0x4, NO_ARMOUR, 0, 5, 0),
        ("SexyIronArmor", 0x4, HEAVY, 2000, 5, 0),
        ("StrawHat", HAT, NO_ARMOUR, 0, 5, 0),
        ("IronHelmet", HAT, HEAVY, 900, 5, 0),
        ("StormcloakArmor", 0x4, HEAVY, 2500, 5, 0),
        ("SoftbodySpecialBody", 0x4, NO_ARMOUR, 0, 5, 0),
        ("LongTongue", 1 << 14, NO_ARMOUR, 0, 5, 0),
        ("HagravenFeathers", 0x4, NO_ARMOUR, 0, 5, 0),
        ("Underwear", 0x4, NO_ARMOUR, 0, 5, 0),
    ];
    let new = clothes(of_mod(), own, &new);
    let new = outfit(new, own | 0xE00, "SpecialOutfit", &[own | 0xC09]);
    let folder = Folder::new(&format!("clothing-{test}"));
    folder.plugins(&[("Skyrim.esm", world.bytes()), ("New.esp", new.bytes())]);
    folder
}

/// Who has this on, women and men.
fn wearers(plan: &Value, piece: &str) -> [BTreeSet<String>; 2] {
    let mut all = [BTreeSet::new(), BTreeSet::new()];
    for npc in plan["npcs"].as_array().unwrap() {
        let name = npc["gets"]["name"].as_str().unwrap();
        if name.split(", ").any(|one| one == piece) {
            let sex = usize::from(npc["woman"] == false);
            all[sex].insert(npc["name"].as_str().unwrap().to_string());
        }
    }
    all
}

fn general(general: Value) -> Value {
    json!({"rules": [], "general": general})
}

#[test]
fn a_town_has_a_rule_of_its_own() {
    let own = 0x0100_0000;
    let mut harbour = of_mod()
        .record("FACT", own | 0x970, "TownSolitudeFaction", &[])
        .record("FACT", own | 0x971, "CrimeFactionHaafingar", &[]);
    for (id, name, job, town) in [
        (0x972, "Sailor", None, 0x970),
        (0x973, "Miller", Some(0x9A3), 0x971),
        // Their work says more than where they live.
        (0x974, "Watchman", Some(0x9A1), 0x971),
        (0x975, "Magician", Some(0x9A2), 0x970),
    ] {
        let mut fields = vec![base(0, 0), link("RNAM", NORD), link("DOFT", 0xE01)];
        fields.extend(job.map(member));
        fields.push(member(own | town));
        harbour = harbour.record("NPC_", own | id, name, &fields);
    }
    let folder = city_with("town", &[("Harbour.esp", harbour.bytes())]);
    let choices = run(&folder, "choices", None).unwrap();
    let towns = choices["towns"].as_array().unwrap();
    assert_eq!(towns.len(), 1);
    let mut town = towns[0]["rule"].clone();
    assert_eq!(
        (&towns[0]["npcs"], &town["name"]),
        (&json!(2), &json!("Solitude"))
    );
    let of = |all: &Value| -> BTreeSet<String> {
        let all = all.as_array().unwrap().iter();
        let all = all.filter(|npc| npc["town"] == "Solitude");
        all.map(|npc| npc["name"].as_str().unwrap().into())
            .collect()
    };
    let both = ["Miller", "Sailor"].map(String::from).into();
    assert_eq!(of(&choices["npcs"]), both);

    town["kinds"] = json!(["fine"]);
    let rules = json!({"rules": [town], "general": {"others": true}});
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    assert_eq!(of(&plan["npcs"]), both);
    let got = |name: &str| {
        let mut all = plan["npcs"].as_array().unwrap().iter();
        let one = all.find(|npc| npc["name"] == name);
        one.map(|npc| (npc["rule"].as_str().unwrap(), npc["gets"]["name"].clone()))
    };
    for name in ["Sailor", "Miller"] {
        assert_eq!(got(name).unwrap().0, "Solitude", "{name}");
    }
    for name in ["Watchman", "Magician", "Farmer"] {
        assert!(
            got(name).is_none_or(|(rule, _)| rule == "General"),
            "{name}"
        );
    }

    // It can also stay as it is.
    let plan = |shares| run(&folder, "plan", Some(general(shares))).unwrap();
    let all = looks(&plan(json!({"others": true})));
    let some = looks(&plan(json!({"others": true, "keeps": ["Solitude"]})));
    let is_new = |look: &&_| !some.contains(*look);
    let names = all.iter().filter(is_new).map(|look| look.0.clone());
    assert_eq!(names.collect::<BTreeSet<_>>(), both);
    assert_eq!(some.len(), all.len() - 2);
    // Also if there is a rule for what its people do.
    let work = |keeps: &[&str]| {
        let who = json!({"groups": ["Townspeople", "Farmers and workers"]});
        let work = json!({
            "name": "Work", "who": who, "except": {"groups": ["Mages"]},
            "mods": ["*"], "kinds": ["fine"],
        });
        let rules = json!({"rules": [work], "general": {"others": false, "keeps": keeps}});
        let plan = run(&folder, "plan", Some(rules)).unwrap();
        let all = looks(&plan).into_iter().map(|look| look.0);
        all.collect::<BTreeSet<_>>()
    };
    let (all, some) = (work(&[]), work(&["Solitude"]));
    assert_eq!(
        all.difference(&some).cloned().collect::<BTreeSet<_>>(),
        both
    );
    assert!(some.contains("Watchman") || !all.contains("Watchman"));
}

#[test]
fn says_what_the_things_of_a_mesh_are_called() {
    let own = 0x0100_0000;
    let mesh = |id: u32, race: u32, file: &str| {
        let fields = [link("RNAM", race), text("MOD2", file)];
        (own + id, fields.to_vec())
    };
    let addons = [
        mesh(0x900, NORD, "Meshes/Armor\\Iron_1.NIF"),
        mesh(0x901, NORD, "clothes\\ring.nif"),
        mesh(0x902, CHILD, "clothes\\small_1.nif"),
        mesh(
            0x903,
            NORD,
            "actors\\character\\character assets\\malebody_1.nif",
        ),
    ];
    let things = [
        (0x800, "Iron Mail of Health", 0x900, true),
        (0x801, "Iron Mail", 0x900, false),
        (0x802, "Iron Mail Again", 0x900, false),
        (0x803, "Ring", 0x901, false),
        (0x804, "Tunic", 0x902, false),
        (0x805, "Skin", 0x903, false),
        (0x806, "", 0x901, false),
    ];
    let mut mod_ = Made::new(0, &["Skyrim.esm"]);
    for (id, fields) in addons {
        mod_ = mod_.record("ARMA", id, "", &fields);
    }
    for (id, name, mesh, magic) in things {
        let mut fields = vec![
            text("FULL", name),
            link("BOD2", 0x4),
            link("MODL", own + mesh),
        ];
        fields.extend(magic.then(|| link("EITM", 0x123)));
        mod_ = mod_.record("ARMO", own + id, "", &fields);
    }
    let folder = Folder::new("clothing-names");
    folder.plugins(&[("Skyrim.esm", world().bytes()), ("Mod.esp", mod_.bytes())]);
    let names = run(&folder, "names", None).unwrap();
    let called = |mesh: &str| names[mesh]["name"].as_str();
    assert_eq!(names.as_object().unwrap().len(), 2);
    assert_eq!(called("meshes\\armor\\iron"), Some("Iron Mail"));
    assert_eq!(called("meshes\\clothes\\ring"), Some("Ring"));
}

#[test]
fn says_what_the_things_of_a_mesh_are_and_how_many_wear_them() {
    let own = 0x0100_0000;
    let mut set = of_mod();
    for (id, name, slots) in [(0, "Blacksmith Apron", 0x4), (1, "Blacksmith Boots", 0x80)] {
        let mesh = |sex: &str| format!("{name}\\{sex}_1.nif");
        let meshes = [text("MOD2", &mesh("men")), text("MOD3", &mesh("women"))];
        let meshes = [vec![link("RNAM", NORD)], meshes.to_vec()].concat();
        set = set.record("ARMA", own | (0xD00 + id), "", &meshes);
        let cloth = field("BOD2", &[slots, NO_ARMOUR].map(u32::to_le_bytes).concat());
        let fields = [text("FULL", name), cloth, link("MODL", own | (0xD00 + id))];
        set = set.record("ARMO", own | (0xC00 + id), "", &fields);
    }
    let set = outfit(set, own | 0xE00, "Apron", &[own | 0xC00]);
    let set = outfit(set, own | 0xE01, "Both", &[own | 0xC00, own | 0xC01]);
    let apron = || [link("DOFT", own | 0xE00)];
    let set = set.npc(own | 0xB80, "Tom", NORD, &apron());
    let set = set.npc(own | 0xB81, "Tim", CHILD, &apron());
    let folder = Folder::new("clothing-worn");
    folder.plugins(&[("Skyrim.esm", town().bytes()), ("Set.esp", set.bytes())]);
    let about = |mesh: &str| {
        let names = run(&folder, "names", None).unwrap();
        names[format!("meshes\\blacksmith {mesh}")].clone()
    };
    let apron = |people: usize| {
        json!({
            "name": "Blacksmith Apron", "kind": ["Simple clothes", "Smith"],
            "for": "Only for smiths", "people": people,
        })
    };
    assert_eq!(about("apron\\men"), apron(1));
    // Nobody is a woman here.
    assert_eq!(about("apron\\women"), apron(0));
    assert_eq!(about("boots\\men")["people"], 0);
    // Tom and Bob. What only the dice decide counts too, and our own file as those of others.
    let line = "Outfit = 0xE01~Set.esp|NONE|0x900~Skyrim.esm,0xB80~Set.esp|NONE|NONE|NONE|50";
    other_mod(&folder, LAST, line);
    assert_eq!(about("boots\\men")["people"], 2);
    assert_eq!(about("apron\\men"), apron(2));
}

#[test]
fn nobody_stays_naked_because_of_an_empty_outfit_from_another_mod() {
    let own = 0x0100_0000;
    let tunic: [Wear; 1] = [("Brown Tunic", 0x4, NO_ARMOUR, 0, 5, 0)];
    let bath = outfit(of_mod(), own + 0x800, "Nothing", &[]);
    let folder = Folder::new("clothing-bath");
    folder.plugins(&[
        ("Skyrim.esm", city().bytes()),
        ("New.esp", clothes(of_mod(), own, &tunic).bytes()),
        ("Bath.esp", bath.bytes()),
    ]);
    let all = |plan: &Value| -> BTreeMap<String, String> {
        let split = |text: String| text.split_once(": ").map(|(a, b)| (a.into(), b.into()));
        told(plan).0.into_iter().filter_map(split).collect()
    };
    let rules = general(json!({"others": true}));
    let without = all(&run(&folder, "plan", Some(rules.clone())).unwrap());
    assert!(!without.contains_key("Jarl"));
    let list = "Outfit = Nothing|NONE|Farmer,Jarl,Guard,Naked";
    other_mod(
        &folder,
        "Bath_DISTR.ini",
        &format!("{list}\nOutfit = 0xE00~Skyrim.esm|NONE|Guard"),
    );
    let (plan, first, last) = write(&folder, rules);
    let mut with = all(&plan);
    // No mod has new clothes for him, so he gets his own ones.
    assert_eq!(with.remove("Jarl").as_deref(), Some("0xE00~Skyrim.esm"));
    assert_eq!(with["Farmer"], without["Farmer"]);
    assert_eq!(with, without);
    // Jarl and farmer, before all other files.
    for id in ["0xB80", "0xB83"] {
        assert!(
            first.contains(id) && !last.contains(id),
            "{id}\n{first}\n{last}"
        );
    }
    // Only who never changes stays as the other mod wants it.
    let never = json!({
        "rules": [], "general": {"others": true}, "people": {"never": ["0xB80~Skyrim.esm"]},
    });
    assert!(!all(&run(&folder, "plan", Some(never)).unwrap()).contains_key("Jarl"));
}

#[test]
fn a_game_in_another_language_is_sorted_by_the_names_that_stay() {
    let own = 0x0100_0000;
    let mut mod_ = Made::new(0, &["Skyrim.esm"]);
    let things = [
        (0x800, "GuardHoldCuirass", "Кираса", 0x4),
        (0x801, "FurWigs01", "Парик", 0x2),
        (0x802, "GuardHoldCuirass02", "Iron Cuirass", 0x4),
    ];
    for (id, editor_id, name, slots) in things {
        let mesh = [link("RNAM", NORD), text("MOD2", &format!("{name}.nif"))];
        // Heavy armor.
        let worn = field("BOD2", &[slots, 1u32].map(u32::to_le_bytes).concat());
        let fields = [text("FULL", name), worn, link("MODL", own + id + 0x100)];
        mod_ = mod_.record("ARMA", own + id + 0x100, "", &mesh);
        mod_ = mod_.record("ARMO", own + id, editor_id, &fields);
    }
    let folder = Folder::new("clothing-languages");
    folder.plugins(&[("Skyrim.esm", city().bytes()), ("Mod.esp", mod_.bytes())]);
    let choices = run(&folder, "choices", None).unwrap();
    let mods = choices["mods"].as_array().unwrap();
    let mod_ = mods.iter().find(|one| one["name"] == "Mod.esp").unwrap();
    let all = mod_["clothes"].as_object().unwrap().values();
    let all = all.flat_map(|all| all.as_array().unwrap());
    let all: BTreeMap<_, _> = all
        .map(|one| (one["name"].as_str().unwrap(), &one["for"]))
        .collect();
    let wanted = [("Iron Cuirass", &Value::Null), ("Кираса", &json!("guards"))];
    assert_eq!(all, BTreeMap::from(wanted));
}

#[test]
fn a_mod_whose_name_others_cannot_read_gives_nothing() {
    let own = 0x0100_0000;
    let things: [Wear; 3] = [
        ("Brown Tunic", 0x4, NO_ARMOUR, 0, 5, 0),
        ("Grey Tunic", 0x4, NO_ARMOUR, 0, 5, 0),
        ("Brown Shoes", 0x80, NO_ARMOUR, 0, 5, 0),
    ];
    let given = |name: &str| {
        let folder = Folder::new("clothing-unreadable");
        let tunics = clothes(of_mod(), own, &things);
        let tunics = outfit(tunics, own + 0xF00, "TunicOutfit", &[own + 0x800]);
        folder.plugins(&[("Skyrim.esm", city().bytes()), (name, tunics.bytes())]);
        let choices = run(&folder, "choices", None).unwrap();
        let mods = choices["mods"].as_array().unwrap();
        let own = mods.iter().find(|one| one["name"] == name).unwrap().clone();
        let rules = general(json!({"others": true}));
        (run(&folder, "plan", Some(rules)).unwrap(), own)
    };
    // Skyrim would look for a plugin with another name, and not start.
    let (plan, own) = given("Kläder.esp");
    assert_eq!(looks(&plan).len(), 0);
    assert_eq!(own["unreadable"], true);
    assert_eq!(own["clothes"], json!({}));
    // Only SPID cannot read this one, so its clothes come through our plugin.
    let (plan, own) = given("A+B.esp");
    assert!(looks(&plan).len() >= 2);
    assert!(
        told(&plan).1.iter().all(|why| !why.contains("SPID")),
        "{:?}",
        told(&plan).1
    );
    assert_eq!(own["unreadable"], Value::Null);
}

#[test]
fn modern_clothes_are_only_for_those_that_they_are_chosen_for() {
    let own = 0x0100_0000;
    let street: [Wear; 5] = [
        ("Blue Jeans", 0x4, NO_ARMOUR, 0, 5, 0),
        ("White T-Shirt", 0x4, NO_ARMOUR, 0, 5, 0),
        ("Hoodie", 0x4, NO_ARMOUR, 0, 5, 0),
        // Only its mod says what these are.
        ("Red Shirt", 0x4, NO_ARMOUR, 0, 5, 0),
        ("Pumps", 0x80, NO_ARMOUR, 0, 5, 0),
    ];
    let folder = Folder::new("clothing-modern");
    folder.plugins(&[
        ("Skyrim.esm", city().bytes()),
        ("Street.esp", clothes(of_mod(), own, &street).bytes()),
    ]);
    let choices = run(&folder, "choices", None).unwrap();
    let mods = choices["mods"].as_array().unwrap();
    let street = mods.iter().find(|one| one["name"] == "Street.esp").unwrap();
    let kinds = street["clothes"].as_object().unwrap();
    assert_eq!(kinds.keys().collect::<Vec<_>>(), ["simple/modern"]);
    let given = |rules: Value| {
        let plan = run(&folder, "plan", Some(rules)).unwrap();
        let lacks = plan["general"]["men"]["lacks"].clone();
        (looks(&plan).len(), lacks)
    };
    let (dressed, lacks) = given(general(json!({"others": true})));
    assert_eq!(dressed, 0);
    // The farmer and the porter, whose old clothes are simple.
    assert!(lacks["simple"].as_u64().unwrap() >= 2, "{lacks}");
    assert!(lacks["heavy"].as_u64().unwrap() >= 1, "{lacks}");
    let plan = run(&folder, "plan", Some(general(json!({"others": true})))).unwrap();
    let why = "Farmer: no mod has new ones of this type";
    assert!(told(&plan).1.contains(&why.into()), "{:?}", told(&plan).1);
    // That is said once, also if a group has a rule.
    let mut both = general(json!({"others": true}));
    both["rules"] = json!([{
        "name": "Farmers and workers", "who": {"groups": ["Farmers and workers"]},
        "mods": ["*"], "kinds": ["simple"],
    }]);
    let plan = run(&folder, "plan", Some(both.clone())).unwrap();
    assert_eq!(problems(&plan), [""; 0]);
    both["general"] = Value::Null;
    let plan = run(&folder, "plan", Some(both)).unwrap();
    assert!(problems(&plan)[0].starts_with("The mods have no simple clothes."));
    let (dressed, _) = given(general(json!({"men": {"simple/modern": 50}})));
    assert!(dressed > 2);
    let farmers = rule("Farmers", json!({"groups": ["Farmers and workers"]}), &[]);
    let chosen = |kind: &str| {
        let mut farmers = farmers.clone();
        farmers["mods"] = json!(["*"]);
        farmers["kinds"] = json!([kind]);
        given(json!({ "rules": [farmers] })).0
    };
    assert_eq!(chosen("simple"), 0);
    assert!(chosen("simple/modern") > 0);
}

#[test]
fn it_says_whom_the_mods_have_nothing_for() {
    let own = 0x0100_0000;
    let race = [
        race_data(false, 1.0),
        text("FULL", "Argonian"),
        link("KWDA", PEOPLE),
    ];
    let mut swamp = of_mod().record("RACE", own | 0x970, "SwampRace", &race);
    for (id, sex) in [(0x971, 0), (0x972, 0), (0x973, 1)] {
        let race = link("RNAM", own | 0x970);
        let fields = [base(sex, 0), race, link("DOFT", 0xE01), member(0x9A4)];
        swamp = swamp.record("NPC_", own | id, &format!("Scale{id}"), &fields);
    }
    let folder = city_with("nothing", &[("Swamp.esp", swamp.bytes())]);
    let ask = |shares| run(&folder, "plan", Some(general(shares))).unwrap();
    let plan = ask(json!({"others": true}));
    let nothing = |who: &str| plan["general"][who]["nothing"].clone();
    assert_eq!(nothing("men"), json!({"Argonian": 2}));
    assert_eq!(nothing("women"), json!({"Argonian": 1}));
    let why = "nothing new is made for their race";
    let mut not = told(&plan).1;
    not.retain(|text| text.contains(why));
    assert_eq!(
        not,
        [0x971, 0x972, 0x973].map(|id| format!("Scale{id}: {why}"))
    );
    // Only if they should have something.
    let some = ask(json!({"men": {"light": 10}}));
    assert_eq!(some["general"]["men"]["nothing"], Value::Null);
}

#[test]
fn sliders_give_exactly_as_many_as_they_say() {
    let folder = county("sliders");
    let plan = |shares: Value| run(&folder, "plan", Some(general(shares))).unwrap();
    let women = json!({"light": 25, "robes": 10, "hats": 50});
    let one = plan(json!({"women": women, "men": {"robes": 20}}));
    // 126 women could change: 120 of the county and some of the city, but not those with a uniform.
    let people = |plan: &Value, who: &str| plan["general"][who]["people"].as_u64().unwrap();
    let of = |count: u64, share: u64| ((count * share + 50) / 100) as usize;
    let count = |plan: &Value, piece| wearers(plan, piece).map(|all| all.len());
    let (women, men) = (people(&one, "women"), people(&one, "men"));
    assert!(women >= 120 && men >= 120, "{women} {men}");
    assert_eq!(count(&one, "LeatherArmor"), [of(women, 25), 0]);
    assert_eq!(count(&one, "PlainRobes"), [of(women, 10), of(men, 20)]);
    let all = one["general"]["women"]["all"].as_u64().unwrap();
    // Somebody can have a helmet for the battle and a hat for the town.
    let [hats, helmets] = ["StrawHat", "IronHelmet"].map(|hat| wearers(&one, hat));
    assert_eq!(hats[0].union(&helmets[0]).count(), of(all, 50));
    let types = json!({"light": of(women, 25), "robes": of(women, 10), "hats": of(all, 50)});
    assert_eq!(one["general"]["women"]["types"], types);
    // What all of them have on in the end, each person once, also those who keep their clothes.
    let wear = |plan: &Value, who: &str| -> BTreeMap<String, u64> {
        let all = plan["general"][who]["wear"].clone();
        serde_json::from_value(all).unwrap()
    };
    for (who, all, robes) in [("women", women, of(women, 10)), ("men", men, of(men, 20))] {
        let wear = wear(&one, who);
        assert_eq!(wear.values().sum::<u64>(), all, "{wear:?}");
        let robes_now = wear.iter().filter(|(kind, _)| kind.starts_with("robes"));
        assert!(
            robes_now.map(|(_, n)| n).sum::<u64>() >= robes as u64,
            "{wear:?}"
        );
    }
    // All others keep their clothes.
    let simple = plan(json!({"women": {"light": 25}, "others": true}));
    let before = plan(json!({"women": {}, "others": false}));
    let all_new = plan(json!({"others": true}));
    // By itself, everybody gets the type that they wear anyway.
    let mains = |plan| {
        let mut all: BTreeMap<String, u64> = BTreeMap::new();
        for (kind, n) in wear(plan, "men") {
            *all.entry(kind.split('/').next().unwrap().into())
                .or_default() += n;
        }
        all
    };
    assert_eq!(mains(&before), mains(&all_new));
    assert_eq!(all_new["general"]["men"]["types"], json!({}));
    assert_eq!(count(&one, "SimpleShirt"), [0, 0]);
    let [shirts, others] = count(&simple, "SimpleShirt");
    assert!(shirts > 50 && others > 90, "{shirts} {others}");
    // Somebody with several records counts once, and has the same in each.
    let plan_of_all = plan(json!({"women": {"light": 60, "hats/hat": 60}}));
    for piece in ["LeatherArmor", "StrawHat"] {
        let npcs = plan_of_all["npcs"].as_array().unwrap().iter();
        let mut records: BTreeMap<&str, usize> = BTreeMap::new();
        for npc in npcs.filter(|npc| npc["gets"]["name"].as_str().unwrap().contains(piece)) {
            let name = npc["name"].as_str().unwrap();
            if name.starts_with("Hero") {
                *records.entry(name).or_default() += 1;
            }
        }
        assert!(!records.is_empty());
        assert!(records.values().all(|n| *n == 2), "{piece} {records:?}");
    }
    let women = people(&plan_of_all, "women");
    let light = count(&plan_of_all, "LeatherArmor")[0];
    assert_eq!(light, of(women, 60));
    assert_eq!(
        plan_of_all["general"]["women"]["types"]["light"],
        json!(light)
    );
    // Who fights gets armor first.
    let fighters = |plan: &Value| {
        let all = &wearers(plan, "LeatherArmor")[0];
        all.iter()
            .filter(|name| name.starts_with("Fighter"))
            .count()
    };
    assert_eq!(fighters(&one), 20);
    // One more changes one or two people, and the same rules nobody.
    let before = wearers(&plan(json!({"women": {"light": 40}})), "LeatherArmor");
    assert_eq!(
        before,
        wearers(&plan(json!({"women": {"light": 40}})), "LeatherArmor")
    );
    let after = wearers(&plan(json!({"women": {"light": 41}})), "LeatherArmor");
    assert!(before[0].is_subset(&after[0]) && after[0].len() - before[0].len() <= 2);
    // A helmet only goes with armor.
    let helmets = plan(json!({"men": {"hats/helmet": 100}}));
    let helmets = &wearers(&helmets, "IronHelmet")[1];
    assert!(helmets.iter().any(|name| name.starts_with("Fighter")));
    assert!(
        !helmets.iter().any(|name| name.starts_with("Folk")),
        "{helmets:?}"
    );
    for wrong in [
        json!({"women": {"light": 60, "robes": 41}}),
        json!({"men": {"hats": 101}}),
        json!({"women": {"nothing": 1}}),
    ] {
        let failed = run(&folder, "plan", Some(general(wrong.clone())));
        assert!(failed.is_err(), "{wrong}");
    }
}

#[test]
fn special_clothes_come_before_the_sliders() {
    let folder = county("special");
    let shares = json!({"women": {"light": 100}, "men": {"light": 100}, "others": true});
    let plan = run(&folder, "plan", Some(general(shares.clone()))).unwrap();
    // The soldier of the city is one of them, and nobody else gets it.
    let has = |plan: &Value, piece| -> Vec<String> {
        wearers(plan, piece).into_iter().flatten().collect()
    };
    assert_eq!(has(&plan, "StormcloakArmor"), ["Soldier"]);
    // A guard keeps the armor of the hold, and the plan says why.
    let changed = plan["npcs"].to_string();
    assert!(!changed.contains("Watch"));
    let why = "keeps the clothes of their own group";
    let not = told(&plan).1;
    assert_eq!(not.iter().filter(|one| one.ends_with(why)).count(), 10);
    // A hat goes on top of it.
    let hats = json!({"women": {"hats/hat": 100}, "men": {"hats/hat": 100}});
    let hats = run(&folder, "plan", Some(general(hats))).unwrap();
    let guards = has(&hats, "StrawHat");
    assert_eq!(
        guards
            .iter()
            .filter(|name| name.starts_with("Watch"))
            .count(),
        10
    );
    // Each piece is there, so that a window can show all of them.
    let named = json!([rule("A", json!({"npcs": ["Folk1"]}), &["GuardSet"])]);
    let named = run(&folder, "plan", Some(named)).unwrap();
    for (plan, name, place) in [
        (&hats, "StrawHat", "head"),
        (&named, "WhiterunGuardArmor", "body"),
    ] {
        let mut all = plan["looks"].as_object().unwrap().values();
        let look = all.find(|look| look[0]["name"] == name).unwrap();
        assert_eq!(
            (&look[0]["name"], &look[0]["place"]),
            (&json!(name), &json!(place))
        );
        assert_eq!(look.as_array().unwrap().len(), 1);
    }
    // Whatever a rule says about somebody counts more than a slider.
    let who = json!({"groups": ["Bandits"]});
    let rules = json!({
        "rules": [{"name": "Bandits", "who": who, "mods": ["*"], "kinds": ["robes"]}],
        "general": shares,
    });
    let plan = run(&folder, "plan", Some(rules)).unwrap();
    let robes = has(&plan, "PlainRobes");
    assert_eq!(
        robes
            .iter()
            .filter(|name| name.starts_with("Fighter"))
            .count(),
        40
    );
    // A group can keep what it has, whatever the sliders say.
    let keeps = json!({"men": {"light": 100}, "women": {"hats": 100}, "keeps": ["Townspeople"]});
    let keeps = run(&folder, "plan", Some(general(keeps))).unwrap();
    assert!(!keeps["npcs"].to_string().contains("Folk"));
    assert!(keeps["npcs"].to_string().contains("Fighter"));
    // An army with a rule of its own has its own armor first too.
    let who = json!({"groups": ["Soldiers"]});
    let rule = json!({"name": "S", "who": who, "mods": ["*"], "kinds": ["light", "heavy"]});
    let plan = run(&folder, "plan", Some(json!([rule]))).unwrap();
    assert!(
        told(&plan).0.contains(&"Soldier: StormcloakArmor".into()),
        "{plan}"
    );
}

#[test]
fn skimpy_clothes_are_only_for_adults_who_are_asked_for() {
    let folder = county("skimpy");
    let plan = |shares: Value| run(&folder, "plan", Some(general(shares))).unwrap();
    let all = json!({"heavy": 30, "simple": 70});
    let plain = plan(json!({"women": all, "men": all, "others": true}));
    assert!(!plain.to_string().contains("Sexy"), "{plain}");
    let some = plan(json!({"women": {"skimpy": 100}}));
    let text = some.to_string();
    for never in ["Kid", "Underwear", "Softbody", "Tongue", "Hagraven"] {
        assert!(!text.contains(never), "{never}");
    }
    // Each gets what is closest to what she wears, and no man gets any.
    let (shirts, armor) = (wearers(&some, "SexyShirt"), wearers(&some, "SexyIronArmor"));
    assert!(shirts[0].iter().any(|name| name.starts_with("Folk")));
    assert!(armor[0].iter().any(|name| name.starts_with("Fighter")));
    assert!(!armor[0].iter().any(|name| name.starts_with("Folk")));
    assert_eq!((shirts[1].len(), armor[1].len()), (0, 0));
}

#[test]
fn what_is_no_clothes_is_in_no_list() {
    let folder = county("no-clothes");
    let choices = run(&folder, "choices", None).unwrap();
    let text = choices.to_string();
    for never in ["Softbody", "SpecialOutfit", "Tongue"] {
        assert!(!text.contains(never), "{never}");
    }
    let mods = choices["mods"].as_array().unwrap();
    let new = mods.iter().find(|one| one["name"] == "New.esp").unwrap();
    // The outfit too.
    assert_eq!(new["left_out"], 3);
    assert_eq!(new["creatures"][0]["name"], "HagravenFeathers");
    assert_eq!(new["clothes"]["heavy/stormcloak"][0]["for"], "Stormcloaks");
    assert_eq!(
        new["clothes"]["heavy/skimpy/iron"][0]["name"],
        "SexyIronArmor"
    );
    assert_eq!(new["clothes"]["under"][0]["name"], "Underwear");
    let types = &choices["types"];
    let light = json!({"id": "light", "name": "Light armor"});
    assert!(
        types["mains"].as_array().unwrap().contains(&light),
        "{types}"
    );
    // Somebody can have it, with a word about it.
    let rule = rule("A", json!({"npcs": ["Folk1"]}), &["HagravenFeathers"]);
    let plan = run(&folder, "plan", Some(json!([rule]))).unwrap();
    assert!(told(&plan).0[0].contains("HagravenFeathers"));
    assert!(problems(&plan)[0].contains("HagravenFeathers is made for creatures"));
}

/// Nobody wears the helmet of one set with the armor of another.
#[test]
fn people_wear_one_set() {
    let names = ["Iron", "Elven", "Orcish"];
    let own = 0x0100_0000;
    let pieces: Vec<_> = names
        .iter()
        .flat_map(|name| {
            [
                ("Armor", 0x4),
                ("Helmet", HAT),
                ("Gauntlets", HANDS),
                ("Boots", FEET),
            ]
            .map(|(piece, slot)| (format!("{name}{piece}"), slot))
        })
        .collect();
    let sets: Vec<Wear> = pieces
        .iter()
        .map(|(name, slot)| (&**name, *slot, HEAVY, 2000, 50, 0))
        .collect();
    // Of another mod only the boots are of use, for clothes that have none.
    let more: [Wear; 3] = [
        ("SteelArmor", 0x4, HEAVY, 2000, 50, 0),
        ("LoneHelmet", HAT, HEAVY, 2000, 50, 0),
        ("LoneGauntlets", HANDS, HEAVY, 2000, 50, 0),
    ];
    let folder = Folder::new("clothing-one-set");
    let mut world = city();
    for id in 0..60 {
        let wears = [link("DOFT", 0xE03), member(BANDITS)];
        world = world.npc(0x2000 + id, &format!("Fighter{id}"), NORD, &wears);
    }
    folder.plugins(&[
        ("Skyrim.esm", world.bytes()),
        ("Sets.esp", clothes(of_mod(), own, &sets).bytes()),
        ("More.esp", clothes(of_mod(), own, &more).bytes()),
    ]);
    let shares = general(json!({"women": {}, "men": {"heavy": 100}}));
    let plan = run(&folder, "plan", Some(shares)).unwrap();
    let (mut seen, mut helmets) = (BTreeSet::new(), 0);
    for (name, _, look) in looks(&plan) {
        let body = look.iter().find_map(|one| one.strip_suffix("Armor"));
        let body = body.unwrap_or_else(|| panic!("{name}: {look:?}"));
        seen.insert(body.to_string());
        assert!(look.iter().any(|one| one.ends_with("Boots")), "{look:?}");
        for piece in &look {
            let is_own = piece.starts_with(body) || body == "Steel" && piece.ends_with("Boots");
            assert!(
                is_own || body == "Steel" && piece.starts_with("Lone"),
                "{look:?}"
            );
            helmets += usize::from(piece.ends_with("Helmet"));
        }
    }
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert!(helmets > 5);
}

/// The game marks a job that somebody only gets later, or has without the faction, with -1.
fn later(faction: u32) -> Vec<u8> {
    field(
        "SNAM",
        &[&faction.to_le_bytes()[..], &[255, 0, 0, 0]].concat(),
    )
}

/// People of the game that need care, and a mod with clothes for some of them.
fn odd_people(test: &str) -> Folder {
    let mut world = city()
        .record("FACT", 0x9C0, "CrimeFactionWinterhold", &[])
        .record("FACT", 0x9C1, "IsGuardFaction", &[])
        .record("FACT", 0x9C2, "GovRuling", &[])
        .record(
            "RACE",
            0x851,
            "SexyHagravenRace",
            &[race_data(false, 1.0), link("KWDA", PEOPLE)],
        );
    let watch = [member(0x9A1), member(0x9C0), member(0x9A5)].concat();
    for (id, name, race, wears, faction) in [
        (0, "Watch", NORD, 0xE04, watch),
        (
            1,
            "Uncle",
            NORD,
            0xE00,
            [later(0x9A0), member(0x9C2)].concat(),
        ),
        (2, "PlayerMannequin", NORD, 0xE03, Vec::new()),
        (3, "Hag", 0x851, 0xE04, Vec::new()),
        (4, "Fighter", NORD, 0xE03, member(BANDITS)),
        (5, "Neighbour", NORD, 0xE01, member(0x9A4)),
        (6, "Orc", NORD, 0xE04, member(0x9C1)),
        // Only if the war brings it.
        (7, "Heir", NORD, 0xE00, later(0x9A0)),
    ] {
        let fields = [link("DOFT", wears), faction];
        world = world.npc(0x2000 + id, name, race, &fields);
    }
    let own = 0x0100_0000;
    let new: [Wear; 7] = [
        ("WinterholdGuardArmor", 0x4, 0, 2500, 50, 0),
        ("StormcloakArmor", 0x4, 0, 2500, 50, 0),
        ("LeatherArmor", 0x4, 0, 2000, 50, 0),
        ("StrawHat", HAT, NO_ARMOUR, 0, 5, 0),
        ("SteelMask", HAT, HEAVY, 900, 5, 0),
        ("ClothMask", HAT, NO_ARMOUR, 0, 5, 0),
        ("LeatherArmor (No Top)", 0x4, 0, 2000, 50, 0),
    ];
    // Somebody too young for new clothes wears this one, so nobody else gets it.
    let kids = clothes(of_mod(), own, &[("HideArmor", 0x4, 0, 2000, 50, 0)]);
    let kids = outfit(kids, own | 0xE00, "KidOutfit", &[own | 0xC00]);
    let kids = kids.npc(own | 0xB80, "Kid", CHILD, &[link("DOFT", own | 0xE00)]);
    let folder = Folder::new(&format!("clothing-{test}"));
    folder.plugins(&[
        ("Skyrim.esm", world.bytes()),
        ("New.esp", clothes(of_mod(), own, &new).bytes()),
        ("Kids.esp", kids.bytes()),
    ]);
    folder
}

#[test]
fn a_guard_has_the_clothes_of_the_hold_and_not_of_the_army() {
    let folder = odd_people("winterhold");
    let light = json!({"men": {"light": 100}, "others": true});
    let plan = run(&folder, "plan", Some(general(light))).unwrap();
    let men = |piece: &str| wearers(&plan, piece)[1].clone();
    // Winterhold has no faction for its guards. They are also in the one of the Stormcloaks.
    assert_eq!(men("WinterholdGuardArmor"), ["Watch".into()].into());
    assert_eq!(men("StormcloakArmor"), ["Soldier".into()].into());
    assert!(men("LeatherArmor").contains("Neighbour"));
    assert!(!plan.to_string().contains("HideArmor"), "{plan}");
}

#[test]
fn a_job_for_later_counts_for_the_group() {
    let folder = odd_people("later");
    let choices = run(&folder, "choices", None).unwrap();
    let groups = choices["groups"].as_array().unwrap();
    let jarls = groups
        .iter()
        .find(|one| one["name"] == "Jarls and stewards");
    assert_eq!(jarls.unwrap()["npcs"], 2, "{groups:?}");
}

/// The game has the Companions and all orcs in strongholds in `IsGuardFaction` too.
#[test]
fn only_guards_are_guards() {
    let folder = odd_people("guards");
    let choices = run(&folder, "choices", None).unwrap();
    let groups = choices["groups"].as_array().unwrap();
    let guards = groups.iter().find(|one| one["name"] == "Guards");
    // The two of the city and the one of Winterhold.
    assert_eq!(guards.unwrap()["npcs"], 3, "{groups:?}");
    // What is made for these is theirs, and a soldier is somewhere else.
    let own = json!(["guards", "guards of Winterhold"]);
    assert_eq!(guards.unwrap()["own"], own, "{groups:?}");
    let who = json!({"groups": ["Guards"]});
    let plan = run(
        &folder,
        "plan",
        Some(json!([rule("G", who, &["LeatherArmor"])])),
    )
    .unwrap();
    let dressed = told(&plan).0;
    assert!(
        dressed.contains(&"Watch: LeatherArmor".into()),
        "{dressed:?}"
    );
    assert!(!plan["npcs"].to_string().contains("Orc"), "{dressed:?}");
}

#[test]
fn dolls_and_creatures_get_nothing_by_themselves() {
    let folder = odd_people("dolls");
    let all = json!({"light": 100, "hats/hat": 100});
    let plan = run(&folder, "plan", Some(general(json!({"men": all})))).unwrap();
    let npcs = plan["npcs"].to_string();
    assert!(!npcs.contains("Mannequin") && !npcs.contains("\"Hag\""));
    let why = "is not human, and keeps the clothes of their kind";
    let not = told(&plan).1;
    assert_eq!(not.iter().filter(|one| one.ends_with(why)).count(), 1);
    // A doll is nobody whom a window could show.
    let choices = run(&folder, "choices", None).unwrap();
    let people = choices["npcs"].to_string();
    assert!(people.contains("\"Hag\"") && !people.contains("Mannequin"));
    // The user can still give something to the creature.
    let rule = rule("A", json!({"npcs": ["Hag"]}), &["StrawHat"]);
    let plan = run(&folder, "plan", Some(json!([rule]))).unwrap();
    assert!(!told(&plan).1[0].contains(why), "{plan}");
}

#[test]
fn masks_have_to_be_asked_for() {
    let folder = odd_people("masks");
    let men = |kind: &str, piece: &str| {
        let plan = run(&folder, "plan", Some(general(json!({"men": {kind: 100}}))));
        wearers(&plan.unwrap(), piece)[1].clone()
    };
    assert!(men("hats", "StrawHat").contains("Neighbour"));
    for mask in ["SteelMask", "ClothMask"] {
        assert!(men("hats", mask).is_empty());
    }
    let (steel, cloth) = (men("hats/mask", "SteelMask"), men("hats/mask", "ClothMask"));
    assert!(cloth.contains("Neighbour"));
    // Nobody has hoods, and the window can say so.
    let hoods = general(json!({"men": {"hats/hood": 50}}));
    let hoods = run(&folder, "plan", Some(hoods)).unwrap();
    assert_eq!(hoods["general"]["men"]["types"], json!({"hats/hood": 0}));
    // One of steel only goes with armor.
    assert!(!steel.contains("Neighbour") && !steel.contains("Merchant"));
    let choices = run(&folder, "choices", None).unwrap();
    let skimpy = &choices["mods"][0]["clothes"];
    let text = choices["mods"].to_string();
    assert!(text.contains("\"light/skimpy/leather\""), "{skimpy}");
}

#[test]
fn a_slider_without_a_mod_gives_what_many_wear_in_the_game() {
    // Four people wear elven armor already, a fifth has one for a hero, and only one has scaled armor.
    let game: [Wear; 5] = [
        ("ElvenArmor", 0x4, 0, 2000, 50, 0),
        ("ScaledArmor", 0x4, 0, 2500, 90, 0),
        ("FalmerArmor", 0x4, 0, 2500, 90, 0),
        ("PlainRing", 0x40, NO_ARMOUR, 0, 5, 0),
        ("ElvenBoots", 0x80, 0, 500, 5, 0),
    ];
    let mut world = clothes(city(), 0x300, &game);
    // It looks the same as the armor of the four, and only one has it.
    let hero = [link("BOD2", 0x4), link("MODL", 0x1000), link("DNAM", 2000)];
    world = world.record("ARMO", 0x2F0, "ElvenHeroArmor", &hero);
    world = outfit(world, 0xEF3, "OneSet", &[0x2F0]);
    world = world.npc(0x2200, "Hero", NORD, &[link("DOFT", 0xEF3)]);
    world = outfit(world, 0xEF0, "ElvenSet", &[0xF00, 0xF03, 0xF04]);
    world = outfit(world, 0xEF1, "HeroSet", &[0xF01]);
    for id in 0..40 {
        let wears = match id {
            0..4 => 0xEF0,
            4 => 0xEF1,
            _ => 0xE01,
        };
        let of = [link("DOFT", wears), member(0x9A4)];
        world = world.npc(0x2000 + id, &format!("Folk{id}"), NORD, &of);
    }
    // Many wear this too, but none of them is a person.
    world = outfit(world, 0xEF2, "FalmerSet", &[0xF02]);
    for id in 0..5 {
        world = world.npc(
            0x2100 + id,
            &format!("Falmer{id}"),
            0x850,
            &[link("DOFT", 0xEF2)],
        );
    }
    let own = 0x0100_0000;
    let robe = clothes(of_mod(), own, &[("PlainRobes", 0x4, NO_ARMOUR, 0, 50, 0)]);
    let folder = Folder::new("clothing-of-the-game");
    folder.plugins(&[("Skyrim.esm", world.bytes()), ("New.esp", robe.bytes())]);
    let choices = run(&folder, "choices", None).unwrap();
    let mods = choices["mods"].as_array().unwrap();
    let common =
        |name: &str| mods.iter().find(|one| one["name"] == name).unwrap()["common"].clone();
    assert_eq!(common("Skyrim.esm")["light/elven"], 2);
    assert_eq!(common("Skyrim.esm")["light/scaled"], Value::Null);
    assert_eq!(common("Skyrim.esm")["light/falmer"], Value::Null);
    assert_eq!(common("New.esp"), Value::Null);
    let plan = |men: Value| run(&folder, "plan", Some(general(json!({"men": men})))).unwrap();
    let half = plan(json!({"light/elven": 50}));
    let all = half["general"]["men"]["people"].as_u64().unwrap() as usize;
    let new = wearers(&half, "ElvenArmor")[1].clone();
    let kept = told(&half).1;
    let kept = kept
        .iter()
        .filter(|one| one.ends_with("wears clothes of this type already"));
    // Those who have it on are the first who count, and stay as they are.
    assert_eq!(kept.count(), 5);
    assert!(all > 40, "{all}");
    assert_eq!(new.len() + 5, (all * 50 + 50) / 100);
    assert_eq!(
        half["general"]["men"]["types"]["light/elven"],
        new.len() + 5
    );
    let given = half["npcs"].to_string();
    assert!(!given.contains("ScaledArmor"));
    assert!(!given.contains("ElvenHeroArmor"));
    // Shoes complete the set, and rings do not come along.
    assert_eq!(wearers(&half, "ElvenBoots")[1], new);
    assert!(!given.contains("PlainRing"));
    // What a mod has comes first.
    let robes = plan(json!({"robes": 50}));
    let of_mod = |npc: &Value| npc["gets"]["pieces"].to_string().contains("New.esp");
    assert!(
        robes["npcs"].as_array().unwrap().iter().all(of_mod),
        "{robes}"
    );
}

#[test]
fn nobody_gets_what_a_mod_made_for_somebody_very_small() {
    let own = 0x0100_0000;
    let robe: [Wear; 1] = [("SilkRobe", 0x4, NO_ARMOUR, 0, 50, 0)];
    let small = [race_data(false, 0.5), link("KWDA", PEOPLE)];
    let tiny = || {
        let world = clothes(of_mod(), own, &robe).record("RACE", own | 0x850, "TinyRace", &small);
        world.npc(own | 0xB80, "Tiny", own | 0x850, &[])
    };
    let given = |test: &str, bytes: Vec<u8>| {
        let folder = city_with(test, &[("Tiny.esp", bytes)]);
        let rules = general(json!({"men": {"robes": 100}}));
        let plan = run(&folder, "plan", Some(rules)).unwrap();
        plan["npcs"].to_string().contains("Tiny.esp")
    };
    assert!(!given("only-small", tiny().bytes()));
    // This mod has a tall person too, so its clothes are for all.
    let both = tiny().npc(own | 0xB81, "Tall", NORD, &[]);
    assert!(given("small-and-tall", both.bytes()));
}
