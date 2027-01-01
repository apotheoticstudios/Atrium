//! Runs the program on made-up plugins and presets, and looks into the two files that it writes for
//! OBody NG and OSkin NG.
mod setup;

use serde_json::{Value, json};
use setup::made_up::{LIGHT, Made, TRAITS, link};
use setup::{MAN, NORD, Setup, WOLF, WOMAN, children, game, npc, says_version};
use std::fs;
use std::process::Command;

struct Written {
    code: i32,
    text: String,
    obody: Value,
    oskin: Value,
    /// As it was written, since the order of the rules counts.
    oskin_text: String,
}

impl Setup {
    fn rules(&self, rules: Value) -> Written {
        self.whole(&json!({ "rules": rules }))
    }

    fn whole(&self, file: &Value) -> Written {
        let (code, text) = self.run(file);
        let read = |engine| fs::read_to_string(self.output(engine)).expect(&text);
        let (obody, oskin_text) = (read("OBody"), read("OSkin"));
        Written {
            code,
            obody: serde_json::from_str(&obody).unwrap(),
            oskin: serde_json::from_str(&oskin_text).unwrap(),
            oskin_text,
            text,
        }
    }

    /// Nothing is written, for this reason.
    fn refuses(&self, rules: &Value, why: &str) {
        let (code, text) = self.run(rules);
        assert_eq!(code, 1, "{text}");
        assert!(text.contains(why), "{text}");
        assert!(!self.output("OBody").exists() && !self.output("OSkin").exists());
    }
}

fn everybody() -> Value {
    json!([{ "name": "All", "presets": ["Slim", "Tall"], "skins": ["Fair"] }])
}

#[test]
fn children_are_never_reached() {
    let game = children(game()).bytes();
    let setup = Setup::new("children_are_never_reached", &[("Skyrim.esm", game)]);
    let children = json!({ "Skyrim.esm": ["000B01", "000B02", "000B03", "000B04", "000B05"] });
    let by_name = json!([{
        "name": "On purpose",
        "who": { "npcs": ["Dora", "Erik", "TownKid", "LittleAnna", "0xB05~Skyrim.esm"] },
        "presets": ["Slim", "Tall"],
        "skins": ["Fair"]
    }]);
    let by_race = json!([{
        "name": "On purpose",
        "who": { "races": ["NordRaceChild", "KidRace"] },
        "presets": ["Slim", "Tall"],
        "skins": ["*"]
    }]);
    for (rules, adults) in [(everybody(), 3), (by_name, 0), (by_race, 0), (json!([]), 0)] {
        let written = setup.rules(rules);
        assert_eq!(written.code, 0, "{}", written.text);
        assert_eq!(written.obody["blacklistedNpcsFormID"], children);
        let named = written.obody["npcFormID"].to_string();
        assert!(!named.contains("000B"), "{named}");

        let rules = written.oskin["skinRules"].as_object().unwrap();
        let first = &rules["Atrium: stay as they are"];
        assert_eq!(*first, json!({ "npcFormID": children, "gameSkin": true }));
        assert_eq!(rules.len(), 1 + usize::from(adults > 0));
        assert!(
            written.text.contains("5 people left out"),
            "{}",
            written.text
        );
    }
}

#[test]
fn the_rule_for_children_comes_first() {
    let game = children(game()).bytes();
    let setup = Setup::new("the_rule_for_children_comes_first", &[("Skyrim.esm", game)]);
    let written = setup.rules(json!([
        { "name": "B", "who": { "sex": "female", "races": ["NordRace"] }, "skins": ["Rough"] },
        { "name": "A", "skins": ["Fair"] }
    ]));
    let at = |name: &str| written.oskin_text.find(name).unwrap();
    assert!(at("Atrium: stay as they are") < at("Atrium: B"));
    assert!(at("Atrium: B") < at("Atrium: A"));
}

#[test]
fn without_children_no_rule_is_about_everybody() {
    let setup = Setup::new(
        "without_children_no_rule_is_about_everybody",
        &[("Skyrim.esm", game().bytes())],
    );
    let written = setup.rules(json!([]));
    assert_eq!(written.oskin["skinRules"], json!({}));
    assert_eq!(written.obody["npcFormID"], json!({}));
}

#[test]
fn the_first_rule_that_fits_counts() {
    let mod_ = Made::new(LIGHT, &["Skyrim.esm"]);
    let mod_ = npc(mod_, 0x0100_0812, "Gerda", WOMAN, NORD, &[]);
    let game = npc(game(), 0xA04, "Wolf", WOMAN, WOLF, &[]);
    let setup = Setup::new(
        "the_first_rule_that_fits_counts",
        &[("Skyrim.esm", game.bytes()), ("Gerda.esp", mod_.bytes())],
    );
    let written = setup.rules(json!([
        { "name": "Guards", "who": { "factions": ["guardfaction"] }, "presets": ["Strong"] },
        { "name": "Mages", "who": { "classes": ["MageClass"] }, "skins": ["Rough"] },
        { "name": "Gerda", "who": { "npcs": ["0x812~Gerda.esp"] }, "skins": ["Rough", "Fair"] },
        { "name": "Women", "who": { "sex": "female" }, "presets": ["Slim", "Strong"], "skins": ["fair"] },
        { "name": "All", "presets": ["Slim", "Tall"] }
    ]));
    assert_eq!(written.code, 0, "{}", written.text);
    assert_eq!(
        written.obody["npcFormID"],
        json!({
            "Skyrim.esm": {
                "000A01": ["Strong"],
                "000A02": ["Tall"],
                "000A03": ["Slim", "Strong"]
            },
            "Gerda.esp": { "000812": ["Slim", "Strong"] }
        })
    );
    // Each one names the plugins, so that it does not reach children of a mod that comes later.
    assert_eq!(
        written.oskin["skinRules"],
        json!({
            "Atrium: Mages": {
                "class": ["MageClass"], "plugin": ["Skyrim.esm"], "skins": ["Rough"]
            },
            "Atrium: Gerda": {
                "plugin": ["Gerda.esp"],
                "npcFormID": { "Gerda.esp": ["000812"] },
                "skins": ["Rough", "Fair"]
            },
            "Atrium: Women": { "sex": "female", "plugin": ["Skyrim.esm"], "skins": ["fair"] }
        })
    );
    for line in [
        "Guards: a shape for 1 person, a skin for 0",
        "Mages: a shape for 0 people, a skin for 1",
        "Women: a shape for 2 people, a skin for 1",
        "All: a shape for 1 person, a skin for 0",
    ] {
        assert!(written.text.contains(line), "{}", written.text);
    }
}

#[test]
fn an_npc_must_fit_all_lists() {
    let setup = Setup::new(
        "an_npc_must_fit_all_lists",
        &[("Skyrim.esm", game().bytes())],
    );
    for (who, found) in [
        (json!({ "sex": "female", "races": ["nordrace"] }), "000A01"),
        (
            json!({ "sex": "male", "plugins": ["skyrim.esm"] }),
            "000A02",
        ),
        (
            json!({ "keywords": ["ActorTypeNPC"], "races": ["HighElfRace"] }),
            "000A03",
        ),
    ] {
        let rules = json!([{ "name": "One", "who": who, "presets": ["Slim", "Tall"] }]);
        let npcs = &setup.rules(rules).obody["npcFormID"]["Skyrim.esm"];
        let ids: Vec<_> = npcs.as_object().unwrap().keys().collect();
        assert_eq!(ids, [found]);
    }
    let who = json!({ "races": ["NordRace"], "plugins": ["Other.esp"] });
    let written = setup.rules(json!([{ "name": "None", "who": who, "presets": ["Slim"] }]));
    assert_eq!(written.obody["npcFormID"], json!({}));
}

#[test]
fn an_npc_from_a_list_has_the_sex_of_all_in_it() {
    let game = game()
        .list(0xC01, "Both", &[0xA01, 0xA02])
        .list(0xC02, "Women", &[0xA01, 0xA03])
        .from(0xC03, "Somebody", NORD, 0xC01, TRAITS)
        .from(0xC04, "SomeWoman", NORD, 0xC02, TRAITS);
    let setup = Setup::new("an_npc_from_a_list", &[("Skyrim.esm", game.bytes())]);
    let npcs = &setup.rules(everybody()).obody["npcFormID"]["Skyrim.esm"];
    // The two that it can be are named by themselves.
    assert_eq!(npcs.get("000C03"), None);
    assert_eq!(npcs["000C04"], json!(["Slim"]));

    // One of the two is an elf.
    let who = json!({ "races": ["NordRace"] });
    let written = setup.rules(json!([{ "name": "Nords", "who": who, "presets": ["Slim"] }]));
    assert_eq!(
        written.obody["npcFormID"],
        json!({ "Skyrim.esm": { "000A01": ["Slim"] } })
    );
}

#[test]
fn settings_of_others_stay() {
    let includes = "SKSE/Plugins/OBody/obody_includes";
    let bom = |text: &str| [b"\xEF\xBB\xBF", text.as_bytes()].concat();
    let main = "SKSE/Plugins/OBody_presetDistributionConfig.json";
    let own = format!("{includes}/Atrium looks.json");
    let other = format!("{includes}/Other.json");
    for (test, file, text) in [
        (
            "id",
            main,
            r#"{"npcFormID": {"skyrim.esm": {"0A01": ["Strong"]}}}"#,
        ),
        (
            "left_out",
            main,
            r#"{"blacklistedNpcsFormID": {"Skyrim.esm": ["00000A01"]}}"#,
        ),
        ("name", main, r#"{"npc": {"Anna Stone": ["Strong"]}}"#),
        (
            "left_out_name",
            main,
            r#"{"blacklistedNpcs": ["Anna Stone"]}"#,
        ),
        (
            "class",
            &other,
            r#"{"blacklistedClassesFemale": ["mageclass"]}"#,
        ),
        (
            "race",
            &other,
            r#"{"blacklistedRacesFemale": ["NordRace"]}"#,
        ),
        (
            "plugin",
            &other,
            r#"{"blacklistedNpcsPluginMale": ["Skyrim.esm"]}"#,
        ),
        (
            "old",
            &own,
            r#"{"blacklistedNpcsPluginMale": ["Skyrim.esm"]}"#,
        ),
    ] {
        let test = format!("settings_of_others_{test}");
        let setup = Setup::new(&test, &[("Skyrim.esm", game().bytes())]);
        setup.write(file, &bom(text));
        let written = setup.rules(everybody());
        let npcs = written.obody["npcFormID"]["Skyrim.esm"].as_object();
        let ids: Vec<_> = npcs.unwrap().keys().map(String::as_str).collect();
        let expected: &[&str] = match test.as_str() {
            // What we wrote before does not count.
            "settings_of_others_old" => &["000A01", "000A02", "000A03"],
            "settings_of_others_plugin" => &["000A01", "000A03"],
            "settings_of_others_class" => &["000A01", "000A02"],
            _ => &["000A02", "000A03"],
        };
        assert_eq!(ids, expected, "{test}");
        let kept = fs::read(setup.0.data().join(file)).unwrap();
        assert_eq!(kept, bom(text));
    }
}

#[test]
fn others_can_write_ids_and_names_in_their_way() {
    let mod_ = Made::new(LIGHT, &["Skyrim.esm"]);
    let mod_ = npc(mod_, 0x0100_0812, "Gerda", WOMAN, NORD, &[]);
    let plugins = [("Skyrim.esm", game().bytes()), ("Gerda.esp", mod_.bytes())];
    let setup = Setup::new("others_can_write_ids_in_their_way", &plugins);
    // With the load order in front, as the console shows it.
    let file =
        br#"{"npcFormID": {"Gerda.esp": {"FE003812": ["Slim"]}}, "npc": {"Ghost": ["Slim"]}}"#;
    setup.write("SKSE/Plugins/OBody_presetDistributionConfig.json", file);
    let written = setup.rules(everybody());
    assert_eq!(written.obody["npcFormID"].get("Gerda.esp"), None);
    let text = written.text;
    assert!(
        text.contains("OSkin NG: a shape for 1 person, a skin for 0\n"),
        "{text}"
    );
    assert!(
        text.contains("your choices here may come first: Ghost\n"),
        "{text}"
    );
}

#[test]
fn without_obody_its_file_only_says_who_never_gets_a_shape() {
    let plugins = [("Skyrim.esm", children(game()).bytes())];
    let setup = Setup::new("without_obody", &plugins);
    let with = setup.rules(everybody()).obody;
    assert!(!with["npcFormID"].as_object().unwrap().is_empty());
    fs::remove_file(setup.0.data().join("SKSE/Plugins/OBody.dll")).unwrap();
    let without = setup.rules(everybody()).obody;
    assert_eq!(without["npcFormID"], json!({}));
    let never = "blacklistedNpcsFormID";
    assert!(without[never]["Skyrim.esm"].is_array());
    assert_eq!(without[never], with[never]);
}

#[test]
fn a_damaged_file_of_another_mod_does_not_count() {
    let setup = Setup::new("a_damaged_file", &[("Skyrim.esm", game().bytes())]);
    let good = setup.rules(everybody());
    for file in [
        "OBody/obody_includes/Other.json",
        "OSkin/oskin_packs/Pack.json",
        "OSkin_skinDistributionConfig.json",
    ] {
        setup.write(&format!("SKSE/Plugins/{file}"), b"{ \"npc\": ");
    }
    let now = setup.rules(everybody());
    assert_eq!(now.obody, good.obody);
    let line = "Damaged settings of other mods:\n  OSkin_skinDistributionConfig.json, \
                obody_includes/Other.json, oskin_packs/Pack.json. Nothing in them counts";
    assert!(now.text.contains(line), "{}", now.text);
}

#[test]
fn what_cannot_be_read_stops_it() {
    // With empty files nobody would be kept out any more.
    let setup = Setup::new("no_plugins", &[]);
    setup.refuses(&json!({ "rules": everybody() }), "No active plugin");

    let mut half = children(game()).bytes();
    half.truncate(half.len() - 10);
    let setup = Setup::new("a_damaged_plugin", &[("Skyrim.esm", half)]);
    setup.refuses(
        &json!({ "rules": everybody() }),
        "Skyrim.esm is damaged. Nobody knows which people in it are children",
    );
}

#[test]
fn rules_must_be_right() {
    let setup = Setup::new("rules_must_be_right", &[("Skyrim.esm", game().bytes())]);
    for (rules, why) in [
        (
            json!([{ "name": "A", "presets": ["Child Body"] }]),
            "for children",
        ),
        (
            json!([{ "name": "A", "skins": ["Loli skin"] }]),
            "for children",
        ),
        (json!([{ "name": "A" }, { "name": "A" }]), "Two rules"),
        (json!([{ "name": "A " }]), "space"),
        (
            json!([{ "name": "A", "stay": true, "paints": ["*"] }]),
            "gives something",
        ),
        (
            json!([{ "name": "A", "who": { "races": [""] } }]),
            "empty name",
        ),
        (json!([{ "name": "A", "skins": [" "] }]), "empty name"),
        (
            json!([{ "name": "A", "who": { "children": true } }]),
            "unknown field",
        ),
        (
            json!([{ "name": "A", "allow": "children" }]),
            "unknown field",
        ),
    ] {
        setup.refuses(&json!({ "rules": rules }), why);
    }
    setup.refuses(&json!({ "rules": [], "children": true }), "unknown field");
}

/// So nobody has to install the engine by hand.
#[test]
fn the_engine_beside_the_program_goes_with_the_files() {
    let setup = Setup::new("the_engine_goes_along", &[("Skyrim.esm", game().bytes())]);
    fs::remove_file(setup.0.data().join("SKSE/Plugins/OBody.dll")).unwrap();
    let folder = setup.0.0.join("program");
    fs::create_dir(&folder).unwrap();
    let program = folder.join("atrium-looks");
    fs::copy(env!("CARGO_BIN_EXE_atrium-looks"), &program).unwrap();
    let windows = setup.0.0.join("windows");
    let runtime = windows.join("System32/msvcp140.dll");
    fs::create_dir_all(windows.join("System32")).unwrap();
    says_version(&runtime, "14.38.33130.0");
    let run = || {
        let mut program = Command::new(&program);
        program.arg("write").arg(setup.0.data()).arg(setup.0.list());
        program.env("SystemRoot", &windows);
        let output = program.arg("--everybody").arg(setup.0.0.join("output"));
        String::from_utf8(output.output().unwrap().stdout).unwrap()
    };
    let engine = setup.0.0.join("output/SKSE/Plugins/AtriumLooks.dll");
    let text = run();
    assert!(
        text.contains("  Atrium looks or OBody NG, for shapes\n"),
        "{text}"
    );
    assert!(!engine.exists());

    fs::write(folder.join("AtriumLooks.dll"), "the engine").unwrap();
    let text = run();
    assert!(!text.contains("for shapes"), "{text}");
    assert!(
        text.contains("  RaceMenu, which Atrium looks needs\n"),
        "{text}"
    );
    assert_eq!(fs::read_to_string(&engine).unwrap(), "the engine");
    setup.write("SKSE/Plugins/skee64.dll", b"");
    assert!(!run().contains("Not there"));

    // With an old runtime of Microsoft it would crash the game.
    let newer =
        "  The newest Visual C++ Redistributable (x64) from Microsoft, which Atrium looks needs\n";
    fs::remove_file(&engine).unwrap();
    says_version(&runtime, "14.36.32532.0");
    let text = run();
    assert!(
        text.contains(newer) && !text.contains("for shapes"),
        "{text}"
    );
    fs::remove_file(&runtime).unwrap();
    assert!(run().contains(newer));
    assert!(!engine.exists());
    says_version(&runtime, "14.52.36328.0");
    assert!(!run().contains("Not there") && engine.exists());

    // It does nothing in an older game, but the two others do.
    let library = "  Address Library for this version of Skyrim, which Atrium looks needs\n";
    for version in ["1.6.1170", "1.6.1179", "1.7.104"] {
        setup.skyrim(&format!("{version}.0"));
        let text = run();
        assert!(text.contains(library), "{version}: {text}");
        let file = version.replace('.', "-");
        setup.write(&format!("SKSE/Plugins/versionlib-{file}-0.bin"), b"");
        assert!(!run().contains("Not there"), "{version}");
    }
    fs::remove_file(&engine).unwrap();
    let why = "Atrium looks needs Skyrim 1.6.1170 or newer, and this is ";
    for version in ["1.6.640", "1.5.97"] {
        setup.skyrim(&format!("{version}.0"));
        let text = run();
        assert!(text.contains(&format!("{why}{version}\n")), "{text}");
        assert!(text.contains("  OBody NG, for shapes\n"), "{text}");
        assert!(!text.contains(library), "{text}");
        says_version(&runtime, "14.36.32532.0");
        assert!(!run().contains(newer));
        assert!(!engine.exists());
    }
    setup.write("SKSE/Plugins/AtriumLooks.dll", b"");
    assert!(run().contains(why));
    setup.write("SKSE/Plugins/OBody.dll", b"");
    let text = run();
    assert!(!text.contains(why) && !text.contains("Not there"), "{text}");
    // Only our engine can do these.
    let all = json!({ "name": "All", "paints": ["Leaf"] });
    let (_, plan) = setup.plan(&json!({ "rules": [&all], "heights": true, "player": "Slim" }));
    assert_eq!(plan["needs"], json!(["A newer Skyrim, for heights"]));
    // Tattoos come with one press on the page, so they do not stand in the way of the rest.
    let (_, plan) = setup.plan(&json!({ "rules": [all] }));
    assert_eq!(plan["needs"], json!([]));
    let notes = plan["notes"].to_string();
    assert!(
        notes.contains("Tattoos need Skyrim 1.6.1170 or newer"),
        "{notes}"
    );
}

#[test]
fn looks_that_are_not_there_are_named() {
    let setup = Setup::new(
        "looks_that_are_not_there",
        &[("Skyrim.esm", game().bytes())],
    );
    let mixes = br#"{"skinMixes": {"My mix": {"base": "Fair"}}, "skinRules": {"Old": {}}}"#;
    setup.write("SKSE/Plugins/OSkin_skinDistributionConfig.json", mixes);
    let packs = "SKSE/Plugins/OSkin/oskin_packs";
    setup.write(
        &format!("{packs}/Linked.json"),
        br#"{"folder": "textures\\x"}"#,
    );
    for folder in ["x/female", "a", "b/male"] {
        let file = format!("textures/{folder}/femalebody_1.dds");
        setup.write(&file, b"DDS ");
    }
    let two = br#"{"packs": {"First": {"folder": "a"}, "Second": {"folder": "b"}}}"#;
    setup.write(&format!("{packs}/several.json"), two);

    let known = ["my mix", "Linked", "First", "Second", "Rough", "*"];
    let written = setup.rules(json!([{ "name": "All", "presets": ["Slim"], "skins": known }]));
    assert_eq!(written.code, 0, "{}", written.text);

    let later = "only count after yours: Old\n";
    assert!(written.text.contains(later), "{}", written.text);
    // It only has something for women.
    let written = setup.rules(json!([{ "name": "All", "skins": ["my mix"] }]));
    assert!(written.text.contains("a skin for 2,"), "{}", written.text);

    // OBody NG reads neither presets for clothing nor those in folders inside.
    let written = setup.rules(json!([{
        "name": "All", "presets": ["Slim", "Slim Outfit", "Deep", "slim"], "skins": ["several"]
    }]));
    assert_eq!(written.code, 2, "{}", written.text);
    let named = written.text.split_once("nobody gets it:\n").unwrap().1;
    assert_eq!(named.lines().count(), 4, "{named}");
    let npcs = &written.obody["npcFormID"]["Skyrim.esm"];
    assert_eq!(npcs["000A01"], json!(["Slim"]));

    // A mod is only missed if a rule needs it.
    for dll in ["OBody", "OSkin"] {
        fs::remove_file(setup.0.data().join(format!("SKSE/Plugins/{dll}.dll"))).unwrap();
    }
    let written = setup.rules(json!([{ "name": "All", "presets": ["Slim"] }]));
    assert_eq!(written.code, 2);
    assert!(
        written
            .text
            .ends_with("nobody gets it:\n  Atrium looks or OBody NG, for shapes\n"),
        "{}",
        written.text
    );

    // A page asks for all that fit, and maybe there is none.
    fs::remove_dir_all(setup.0.data().join("CalienteTools")).unwrap();
    let written = setup.rules(json!([{ "name": "All", "presets": ["*"], "paints": ["*"] }]));
    let none = "  All: there is no shape that fits and is turned on\n  All: there is no tattoo that fits and is turned on\n";
    assert!(written.text.contains(none), "{}", written.text);
}

/// Both engines give something by chance to whoever has no rule, so the files name those who stay.
#[test]
fn people_who_stay_as_they_are_are_named() {
    let game = npc(
        game(),
        0xA11,
        "Hulda",
        WOMAN,
        NORD,
        &[link("SNAM", 0x5C84D)],
    );
    let game = npc(game, 0xA12, "Rolf", MAN, NORD, &[link("SNAM", 0x5C84E)]);
    let plugins = [("Skyrim.esm", game.bytes())];
    let setup = Setup::new("people_who_stay_as_they_are_are_named", &plugins);
    let women = json!([{
        "name": "Women", "who": { "sex": "female" }, "presets": ["Slim"], "skins": ["Fair"]
    }]);
    let people = json!({ "never": ["0xA03~Skyrim.esm"] });
    let file = json!({ "rules": women, "people": people });
    let written = setup.whole(&file);
    let shapes = json!({ "Skyrim.esm": { "000A01": ["Slim"] } });
    assert_eq!(written.obody["npcFormID"], shapes);
    // No rule is about the man, so nothing is said of him.
    let stay = json!({ "Skyrim.esm": ["000A03", "000A11"] });
    assert_eq!(written.obody["blacklistedNpcsFormID"], stay);
    let first = &written.oskin["skinRules"]["Atrium: stay as they are"];
    assert_eq!(first["npcFormID"], stay, "{}", written.oskin_text);
    // With somebody who can follow, both still do what the settings of other mods say.
    let race = br#"{ "raceFemale": { "NordRace": ["Slim"] } }"#;
    setup.write("SKSE/Plugins/OBody/obody_includes/Other.json", race);
    let nords = br#"{ "skinRules": { "Nords": { "race": ["NordRace"], "skins": ["Fair"] } } }"#;
    setup.write("SKSE/Plugins/OSkin/oskin_includes/Other.json", nords);
    let without_skins = json!([{
        "name": "Women", "who": { "sex": "female" }, "presets": ["Slim"]
    }]);
    let written = setup.whole(&json!({ "rules": without_skins, "people": people }));
    let never = json!({ "Skyrim.esm": ["000A03"] });
    assert_eq!(written.obody["blacklistedNpcsFormID"], never);
    let first = &written.oskin["skinRules"]["Atrium: stay as they are"];
    assert_eq!(first["npcFormID"], never, "{}", written.oskin_text);
}
