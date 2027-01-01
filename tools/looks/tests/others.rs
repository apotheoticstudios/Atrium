//! What the settings for OBody NG and OSkin NG, and the files for the BodyGen of RaceMenu, mean for
//! the list of our engine and for the two files that are written.
mod setup;

use serde_json::{Value, json};
use setup::made_up::{LIGHT, Made, TRAITS, field, link, race_data};
use setup::{CHILD, GUARDS, MAGE, NORD, PERSON, Setup, WOMAN, children, game, npc};
use std::fs;
use std::process::Command;

const OBODY: &str = "SKSE/Plugins/OBody_presetDistributionConfig.json";
const OBODY_MORE: &str = "SKSE/Plugins/OBody/obody_includes";
const OSKIN: &str = "SKSE/Plugins/OSkin_skinDistributionConfig.json";
const OSKIN_MORE: &str = "SKSE/Plugins/OSkin/oskin_includes";
/// What the user changes in the menu of OSkin NG. The only file that counts before ours.
const IN_GAME: &str = "SKSE/Plugins/OSkin/oskin_includes/~ZZZOSkin_Ingame.json";
const BODYGEN: &str = "meshes/actors/character/BodyGenData";

struct Looks {
    list: String,
    obody: Value,
    oskin: Value,
    text: String,
}

/// Anna and Dagny are guards, Celann and Dagny mages. Bjorn is a man, and Gerda from a small mod.
fn setup(test: &str) -> Setup {
    let both = [link("SNAM", GUARDS), link("SNAM", TOWN), link("CNAM", MAGE)];
    let game = children(game()).record("FACT", TOWN, "Aa town", &[]);
    let game = npc(game, 0xA05, "Dagny", WOMAN, NORD, &both);
    let gerda = Made::new(LIGHT, &["Skyrim.esm"]);
    let gerda = npc(gerda, 0x0100_0812, "Gerda", WOMAN, NORD, &[]);
    let plugins = [("Skyrim.esm", game.bytes()), ("Gerda.esp", gerda.bytes())];
    with_body(test, &plugins)
}

fn with_body(test: &str, plugins: &[(&str, Vec<u8>)]) -> Setup {
    let setup = Setup::new(test, plugins);
    let body = br#"<SliderSetInfo><SliderSet name="CBBE Body"></SliderSet></SliderSetInfo>"#;
    setup.write("CalienteTools/BodySlide/SliderSets/CBBE.osp", body);
    setup
}

impl Setup {
    fn json(&self, file: &str, json: Value) {
        self.write(file, json.to_string().as_bytes());
    }

    fn looks(&self, rules: Option<Value>) -> Looks {
        match rules {
            Some(rules) => self.whole(&json!({ "rules": rules })),
            None => self.read(self.run_with("--everybody")),
        }
    }

    /// With a whole file.
    fn whole(&self, rules: &Value) -> Looks {
        self.read(self.run(rules))
    }

    fn read(&self, (code, text): (i32, String)) -> Looks {
        assert_ne!(code, 1, "{text}");
        let read = |engine| fs::read_to_string(self.output(engine)).unwrap();
        let list = self.0.0.join("output/SKSE/Plugins/AtriumLooks.txt");
        Looks {
            list: fs::read_to_string(list).unwrap(),
            obody: serde_json::from_str(&read("OBody")).unwrap(),
            oskin: serde_json::from_str(&read("OSkin")).unwrap(),
            text,
        }
    }
}

impl Looks {
    /// Shapes or skins, like `Slim+Strong`, for each of these NPCs.
    fn of(&self, what: &str, npcs: &[&str]) -> Vec<String> {
        let of = |id: &&str| {
            let lines = |kind: &str| -> Vec<&str> {
                let kind = format!("{kind}\t");
                let lines = self.list.lines();
                lines.filter_map(|line| line.strip_prefix(&kind)).collect()
            };
            let npc = lines("npc").into_iter().find_map(|line| {
                let (known, look) = line.split_once('\t')?;
                (known == *id).then_some(look)
            });
            let Ok(look) = npc.unwrap().parse::<usize>() else {
                return "-".to_owned();
            };
            let look: Vec<_> = lines("look")[look].split('\t').collect();
            let numbers = look[1 + usize::from(what == "skin")].split(',');
            let name = |n: &str| match n.parse::<usize>() {
                Ok(n) => lines(what)[n],
                Err(_) => "-",
            };
            numbers.map(name).collect::<Vec<_>>().join("+")
        };
        npcs.iter().map(of).collect()
    }
}

const TOWN: u32 = 0x908;
const ANNA: &str = "A01";
const BJORN: &str = "A02";
const CELANN: &str = "A03";
const DAGNY: &str = "A05";
const GERDA: &str = "812";
const WOMEN: [&str; 4] = [ANNA, CELANN, DAGNY, GERDA];

fn all_slim() -> Option<Value> {
    Some(json!([{ "name": "All", "presets": ["Slim", "Tall"], "skins": ["Fair"] }]))
}

/// Hild is a guard in a town, Inga a vampire by race, Jofrid by faction, Karin one of the town, and
/// Lena a child in the same factions. Mia is Hild or Inga.
fn people(test: &str) -> Setup {
    let [guards, town, undead, blood, vampire, voice, other]: [u32; 7] =
        std::array::from_fn(|at| 0x910 + at as u32);
    let mut game = children(game());
    for (id, name) in [
        (guards, "guarddialoguefaction"),
        (town, "TownNewFaction"),
        (undead, "DLC1VampireFaction"),
    ] {
        game = game.record("FACT", id, name, &[]);
    }
    let game = game.record("KYWD", blood, "Vampire", &[]);
    let keywords = [PERSON, blood].map(u32::to_le_bytes).concat();
    let fields = [race_data(false, 1.0), field("KWDA", &keywords)];
    let game = game.record("RACE", vampire, "NordRaceVampire", &fields);
    let game = game.record("VTYP", voice, "FemaleNord", &[]);
    let game = game.record("VTYP", other, "FemaleSultry", &[]);
    let guard = [link("SNAM", guards), link("SNAM", town)];
    let hild = [&guard[..], &[link("VTCK", voice)]].concat();
    let game = npc(game, 0xA11, "Hild", WOMAN, NORD, &hild);
    let inga = [link("VTCK", other)];
    let game = npc(game, 0xA12, "Inga", WOMAN, vampire, &inga);
    let game = npc(game, 0xA13, "Jofrid", WOMAN, NORD, &[link("SNAM", undead)]);
    let game = npc(game, 0xA14, "Karin", WOMAN, NORD, &guard[1..]);
    let game = npc(game, 0xA15, "Lena", WOMAN, CHILD, &guard);
    // The game picks one of the first two for her.
    let game = game.list(0xC11, "Two", &[0xA11, 0xA12]);
    let game = game.from(0xA16, "Mia", NORD, 0xC11, TRAITS);
    with_body(test, &[("Skyrim.esm", game.bytes())])
}

const PEOPLE: [&str; 5] = ["A11", "A12", "A13", "A14", "A16"];

/// The same groups as in the clothing tool.
#[test]
fn a_rule_can_name_a_group() {
    let setup = people("a_group");
    let rule = |who| json!([{ "name": "One", "who": who, "presets": ["Slim"], "skins": ["Fair"] }]);
    let both = json!(["guarddialoguefaction", "TownNewFaction"]);
    for (who, expected, factions) in [
        (
            json!({ "groups": ["guards"] }),
            "x----",
            json!(["guarddialoguefaction"]),
        ),
        (
            json!({ "groups": ["Townspeople"] }),
            "x--x-",
            json!(["TownNewFaction"]),
        ),
        (
            json!({ "groups": ["Guards", "Townspeople"] }),
            "x--x-",
            both,
        ),
        // Not in this game, so it is for nobody.
        (json!({ "groups": ["Bandits"] }), "-----", Value::Null),
        // Both must fit.
        (
            json!({ "groups": ["Townspeople"], "factions": ["GuardDialogueFaction"] }),
            "x----",
            json!(["GuardDialogueFaction"]),
        ),
        (
            json!({ "groups": ["Townspeople"], "npcs": ["Karin"] }),
            "---x-",
            json!(["TownNewFaction"]),
        ),
    ] {
        let looks = setup.looks(Some(rule(who.clone())));
        for (what, name) in [("shape", "Slim"), ("skin", "Fair")] {
            let found = looks.of(what, &PEOPLE);
            let found: Vec<_> = found
                .iter()
                .map(|f| if f == name { "x" } else { "-" })
                .collect();
            assert_eq!(found.concat(), expected, "{who}");
        }
        assert!(!looks.list.contains("A15"), "a child: {who}");
        let ours = &looks.oskin["skinRules"]["Atrium: One"];
        assert_eq!(ours["faction"], factions, "{who}");
        // OSkin NG has no word for both, so they are named one by one.
        let named = who.get("factions").is_some() || who.get("npcs").is_some();
        assert_eq!(ours.get("npcFormID").is_some(), named, "{ours}");
    }
    let (code, text) = setup.run(&json!({ "rules": rule(json!({ "groups": ["Guard"] })) }));
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("there is no group \"Guard\". There are \"Jarls and stewards\", "),
        "{text}"
    );
}

/// By itself nothing goes by race, only if the user wants it.
#[test]
fn a_rule_can_name_a_race() {
    let setup = people("a_race");
    let rule = |name: &str, preset: &str| json!({ "name": name, "who": { "groups": [name] }, "presets": [preset], "skins": ["Fair"] });
    let nords = json!(["NordRaceVampire", "NordRace"]);
    let rules = json!([rule("Guards", "Strong"), rule("Nords", "Slim")]);
    let looks = setup.looks(Some(rules.clone()));
    // Hild is a guard first, and Mia may be Hild.
    let shapes = ["Strong", "Slim", "Slim", "Slim"];
    assert_eq!(looks.of("shape", &PEOPLE[..4]), shapes);
    assert!(!looks.list.contains("A15"), "a child");
    let of =
        |looks: &Looks, name: &str| looks.oskin["skinRules"][format!("Atrium: {name}")].clone();
    let ours = of(&looks, "Nords");
    assert_eq!((&ours["race"], &ours["faction"]), (&nords, &Value::Null));
    assert_eq!(ours.get("npcFormID"), None);

    // OSkin NG has no word for one or the other, so they are named.
    let who = json!({ "groups": ["Guards", "Nords"] });
    let mixed = json!([{ "name": "One", "who": who, "presets": ["Slim"], "skins": ["Fair"] }]);
    let looks = setup.looks(Some(mixed));
    assert_eq!(looks.of("shape", &PEOPLE), ["Slim"; 5]);
    let ours = of(&looks, "One");
    assert_eq!(
        (&ours["race"], &ours["faction"]),
        (&Value::Null, &Value::Null)
    );
    assert!(ours.get("npcFormID").is_some(), "{ours}");

    let looks = setup.looks(Some(json!([rule("Orcs", "Slim")])));
    assert_eq!(looks.of("shape", &PEOPLE), ["-"; 5]);

    // A page has them after all others, with everybody of them.
    let (_, plan) = setup.plan(&json!({ "rules": rules }));
    let hild = plan["npcs"].as_array().unwrap().iter();
    let hild = hild.clone().find(|one| one["name"] == "Hild").unwrap();
    assert_eq!(
        (&hild["group"], &hild["race"]),
        (&json!("Guards"), &json!("Nords"))
    );
}

/// Everybody else gets a look, and no settings for other mods count for them either.
#[test]
fn a_group_can_stay_as_it_is() {
    let setup = people("a_group_can_stay_as_it_is");
    setup.json(
        OBODY,
        json!({
            "npcFormID": { "Skyrim.esm": { "A11": ["Strong"] } },
            "raceFemale": { "NordRace": ["Strong"] }
        }),
    );
    let town = json!({ "name": "Town", "who": { "groups": ["Townspeople"] }, "presets": ["Slim"] });
    let guards = json!({ "name": "Guards", "who": { "groups": ["Guards"] }, "stay": true });
    let look = |rules: Value| {
        let file = setup.0.0.join("rules.json");
        fs::write(
            &file,
            json!({ "everybody": true, "rules": rules }).to_string(),
        )
        .unwrap();
        let output = setup.0.0.join("output");
        let args = [&file, &output].map(|path| path.to_str().unwrap());
        setup.page("write", &[args[0], args[1], "--json"]).1["npcs"].clone()
    };
    let of = |npcs: &Value, name: &str| {
        let mut npcs = npcs.as_array().unwrap().iter();
        let one = npcs.find(|one| one["name"] == name).unwrap();
        ["shape", "skin", "shape_by"].map(|key| one[key].as_str().unwrap_or("-").to_owned())
    };
    let men = json!({ "name": "Tall men", "who": { "sex": "male" }, "presets": ["Tall"] });
    let npcs = look(json!([men, guards, town]));
    let why = "you chose that \"Guards\" stay as they are";
    assert_eq!(of(&npcs, "Hild"), ["-", "-", why]);
    let karin = of(&npcs, "Karin");
    assert_eq!(karin[0], "Slim");
    assert_ne!(karin[1], "-");
    assert_eq!(of(&npcs, "Jofrid")[0], "Strong");
    let read = |engine| -> Value {
        serde_json::from_slice(&fs::read(setup.output(engine)).unwrap()).unwrap()
    };
    // Nor do the two other mods give her something by chance.
    let obody = read("OBody");
    let left_out = obody["blacklistedNpcsFormID"]["Skyrim.esm"]
        .as_array()
        .unwrap();
    assert!(left_out.contains(&json!("000A11")) && !left_out.contains(&json!("000A14")));
    let first = &read("OSkin")["skinRules"]["Atrium: stay as they are"]["npcFormID"];
    assert!(
        first["Skyrim.esm"]
            .as_array()
            .unwrap()
            .contains(&json!("000A11"))
    );

    // What a rule before it gives stays, and nothing else comes to it.
    let rest = json!({ "name": "Rest", "stay": true });
    let npcs = look(json!([town, rest]));
    let by = "by the rule \"Town\"";
    assert_eq!(of(&npcs, "Karin"), ["Slim", "-", by]);
    assert_eq!(of(&npcs, "Jofrid")[..2], ["-", "-"]);
    let first = &read("OSkin")["skinRules"]["Atrium: stay as they are"]["npcFormID"];
    let karin = json!("000A14");
    assert!(
        first["Skyrim.esm"].as_array().unwrap().contains(&karin),
        "{first}"
    );
    // Also if it has no shape, and another mod has one for all of her race.
    let only_skin =
        json!({ "name": "Town", "who": { "groups": ["Townspeople"] }, "skins": ["Fair"] });
    let npcs = look(json!([only_skin, rest]));
    let why = "no rule that fits has one";
    assert_eq!(of(&npcs, "Karin"), ["-", "Fair", why]);
    let left_out = &read("OBody")["blacklistedNpcsFormID"]["Skyrim.esm"];
    assert!(left_out.as_array().unwrap().contains(&karin), "{left_out}");
}

/// For all adults that a rule could be about, whether they get something else or not.
#[test]
fn heights_are_one_number() {
    let setup = people("heights_are_one_number");
    let write = |rules: Value| {
        let (_, text) = setup.run(&rules);
        let list = setup.0.0.join("output/SKSE/Plugins/AtriumLooks.txt");
        (text, fs::read_to_string(list).unwrap())
    };
    let guards = json!({ "name": "Guards", "who": { "groups": ["Guards"] }, "stay": true });
    let town = json!({ "name": "Town", "who": { "groups": ["Townspeople"] }, "presets": ["Slim"] });
    let mut rules = json!({
        "heights": 7, "rules": [guards, town], "people": { "never": ["0xA13~Skyrim.esm"] }
    });
    let (text, list) = write(rules.clone());
    assert!(text.contains("Atrium looks, for heights"), "{text}");
    let look = |id: &str| {
        let start = format!("npc\t{id}\t");
        let line = list.lines().find_map(|line| line.strip_prefix(&start));
        let look = line.expect(id).split('\t').next().unwrap().parse::<usize>();
        let of = |look| list.split("\nlook\t").nth(1 + look).unwrap();
        let two = |look| {
            let lines = of(look).lines().filter(|line| !line.starts_with("vary"));
            lines.take(2).collect::<Vec<_>>()
        };
        look.ok().map(two)
    };
    assert_eq!([look("A11"), look("A13")], [None, None]);
    assert_eq!(look(ANNA), Some(vec!["f\t-\t-", "height\t7"]));
    assert_eq!(look(BJORN), Some(vec!["m\t-\t-", "height\t7"]));
    assert_eq!(look("A14"), Some(vec!["f\t0\t-", "height\t7"]));
    assert!(!list.contains("npc\tA15"), "{list}");

    // Lists from before the number only have a switch.
    rules["heights"] = json!(true);
    assert!(write(rules.clone()).1.contains("\nheight\t4\n"));
    for wrong in [json!(11), json!(-1), json!("7")] {
        rules["heights"] = wrong;
        let (code, text) = setup.run(&rules);
        assert_ne!(code, 0);
        assert!(text.contains("heights is a number from 0 to 10"), "{text}");
    }

    rules["heights"] = json!(0);
    let (text, list) = write(rules);
    assert!(
        !list.contains("height") && !text.contains("height"),
        "{text}{list}"
    );
}

/// Whoever fits one of the lists, or only may fit it, is left out.
#[test]
fn a_rule_can_leave_people_out() {
    let setup = people("except");
    setup.write(
        "Some_DISTR.ini",
        b"Keyword = Maybe|Karin|NONE|NONE|NONE|NONE|50\nKeyword = Sure|Hild\n",
    );
    let one = |except| json!([{ "name": "One", "except": except, "presets": ["Slim"], "skins": ["Fair"], "paints": ["Dot"] }]);
    let dot = "textures/actors/character/slavetats";
    setup.write(&format!("{dot}/dot.dds"), b"DDS ");
    let tattoo = r#"[{"name": "Dot", "section": "S", "texture": "dot.dds", "area": "Body"}]"#;
    setup.write(&format!("{dot}/dot.json"), tattoo.as_bytes());
    for (except, expected) in [
        (json!({}), "xxxxx"),
        (json!({ "npcs": ["Hild", "0xA12~Skyrim.esm"] }), "--xxx"),
        (
            json!({ "npcs": ["Hild"], "groups": ["Townspeople"] }),
            "-xx-x",
        ),
        (
            json!({ "races": ["NordRaceVampire"], "factions": ["DLC1VampireFaction"] }),
            "x--x-",
        ),
        (json!({ "sex": "female" }), "-----"),
        (json!({ "sex": "male" }), "xxxxx"),
        (json!({ "plugins": ["Skyrim.esm"] }), "-----"),
        // Not in this game, so nobody is in it.
        (json!({ "groups": ["Bandits"], "npcs": ["Gone"] }), "xxxxx"),
        // SPID gives it in half of all games.
        (json!({ "keywords": ["Maybe"] }), "xxx-x"),
        // Mia too, if she is Hild.
        (json!({ "keywords": ["Sure"] }), "-xxx-"),
        // The game picks Hild or Inga for Mia.
        (json!({ "npcs": ["Mia"] }), "xxxx-"),
        (json!({ "races": ["NordRace"] }), "-x---"),
    ] {
        let looks = setup.looks(Some(one(except.clone())));
        for (what, name) in [("shape", "Slim"), ("skin", "Fair")] {
            let found = looks.of(what, &PEOPLE);
            let found: Vec<_> = found
                .iter()
                .map(|f| if f == name { "x" } else { "-" })
                .collect();
            assert_eq!(found.concat(), expected, "{what} {except}");
        }
        assert!(!looks.list.contains("A15"), "a child: {except}");
        // OSkin NG has no word for it, so all others are named.
        let ours = &looks.oskin["skinRules"]["Atrium: One"];
        let named = ours["npcFormID"]["Skyrim.esm"]
            .as_array()
            .map_or(0, Vec::len);
        let of_game = if expected == "-----" { 0 } else { 3 };
        assert!(named >= expected.matches('x').count(), "{ours}");
        assert!(named <= expected.matches('x').count() + of_game, "{ours}");
    }
    // The one who is left out gets what the next rule gives.
    let mut rules = one(json!({ "npcs": ["Hild"] }));
    let next = json!({ "name": "Two", "presets": ["Strong"] });
    rules.as_array_mut().unwrap().push(next);
    let looks = setup.looks(Some(rules));
    assert_eq!(looks.of("shape", &["A11", "A12"]), ["Strong", "Slim"]);
    // A keyword by chance is not enough for `who`.
    let who =
        json!([{ "name": "One", "who": { "keywords": ["Maybe", "Sure"] }, "presets": ["Slim"] }]);
    let looks = setup.looks(Some(who));
    assert_eq!(looks.of("shape", &PEOPLE), ["Slim", "-", "-", "-", "-"]);

    for wrong in [
        json!({ "groups": ["Guard"] }),
        json!({ "races": [" NordRace"] }),
        json!({ "child": true }),
    ] {
        let (code, text) = setup.run(&json!({ "rules": one(wrong) }));
        assert_eq!(code, 1, "{text}");
    }
}

#[test]
fn skins_follow_voices_and_vampires() {
    let setup = people("voices_and_vampires");
    for (rule, expected) in [
        (json!({ "vampire": true }), "-xx--"),
        (json!({ "vampire": false }), "x--x-"),
        (json!({ "vampire": "no" }), "xxxxx"),
        (json!({ "voiceType": ["femalenord"] }), "x----"),
        (
            json!({ "voiceType": ["FemaleNord", "FemaleSultry"] }),
            "xx--x",
        ),
        (
            json!({ "voiceType": ["FemaleNord", "FemaleSultry"], "vampire": true }),
            "-x---",
        ),
    ] {
        let mut one = rule.clone();
        one["skins"] = json!(["Rough"]);
        setup.json(
            OSKIN,
            json!({ "skinRules": { "One": one, "Rest": { "skins": ["Fair"] } } }),
        );
        let looks = setup.looks(None);
        let found = looks.of("skin", &PEOPLE);
        let found: Vec<_> = found
            .iter()
            .map(|f| if f == "Rough" { "x" } else { "-" })
            .collect();
        assert_eq!(found.concat(), expected, "{rule}");
        assert!(!looks.list.contains("A15"), "a child: {rule}");
    }
    // One that SPID makes a vampire.
    setup.write("Some_DISTR.ini", b"Keyword = Vampire|Karin\n");
    let one = json!({ "vampire": true, "skins": ["Rough"] });
    setup.json(OSKIN, json!({ "skinRules": { "One": one } }));
    let looks = setup.looks(None);
    assert_eq!(looks.of("skin", &["A14"]), ["Rough"]);
}

/// The same as in the list, in words. It writes nothing.
#[test]
fn it_says_why_somebody_gets_a_look() {
    let setup = setup("why");
    setup.json(
        OBODY,
        json!({ "blacklistedNpcsFormID": { "Skyrim.esm": ["A03"] } }),
    );
    let rules = json!({ "skinRules": {
        "Named": { "npcFormID": { "Skyrim.esm": ["A05"] }, "gameSkin": true }
    } });
    setup.json(IN_GAME, rules);
    setup.write("Some_DISTR.ini", b"Keyword = RSVignore|Gerda\n");
    setup.write(
        &format!("{BODYGEN}/Skyrim.esm/templates.ini"),
        b"Slim=Waist@0.5\n",
    );
    setup.write(
        &format!("{BODYGEN}/Skyrim.esm/morphs.ini"),
        b"Gerda.esp|812=Slim\n",
    );
    let paint = "textures/actors/character/slavetats";
    setup.write(&format!("{paint}/dot.dds"), b"DDS ");
    let tattoo = r#"[{"name": "Dot", "section": "S", "texture": "dot.dds", "area": "Body"}]"#;
    setup.write(&format!("{paint}/dot.json"), tattoo.as_bytes());
    let rules = json!({ "rules": [
        { "name": "Guard", "who": { "npcs": ["Anna"] }, "presets": ["Slim", "Strong"], "paints": ["*"], "chance": 30 },
        { "name": "Rest", "who": { "sex": "female" }, "presets": ["Slim"], "skins": ["Fair"] },
    ] });
    let file = setup.0.0.join("rules.json");
    fs::write(&file, rules.to_string()).unwrap();
    let ask = |rules: &str, npc: &str, more: &[&str]| {
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
        program.arg("why").arg(setup.0.data()).arg(setup.0.list());
        let output = program.args([rules, npc]).args(more).output().unwrap();
        let text = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
        (output.status.code(), text)
    };
    let why = |rules: &str, npc: &str| ask(rules, npc, &[]);
    let own = "    Whoever has a skin of their own from a mod keeps it\n";
    let fair = format!("  Skin: Fair, by the rule \"Rest\"\n{own}");
    let none = "no rule that fits has one";
    let each = ", and the game chooses for each of them";
    let of_mod = "from another mod, through RaceMenu";
    let asks = "a mod asks for that";
    for (names, expected) in [
        (
            &["anna stone", "Anna", "0xA01~Skyrim.esm"][..],
            format!(
                "Anna Stone, 0xA01~Skyrim.esm\n  Shape: one of Slim, Strong, by the rule \"Guard\"{each}\n{fair}  \
                 Tattoo: S: Dot, by the rule \"Guard\", for 30 of 100\n"
            ),
        ),
        (
            &["Celann"],
            format!(
                "Celann, 0xA03~Skyrim.esm\n  Shape: none, by the settings for OBody NG\n{fair}"
            ),
        ),
        (
            &["Dagny"],
            "Dagny, 0xA05~Skyrim.esm\n  Shape: Slim, by the rule \"Rest\"\n  \
             Skin: none, by the settings for OSkin NG\n"
                .into(),
        ),
        (
            &["Gerda"],
            format!("Gerda, 0x812~Gerda.esp\n  Shape: none, {of_mod}\n  Skin: none, {asks}\n"),
        ),
        (
            &["Bjorn"],
            format!("Bjorn, 0xA02~Skyrim.esm\n  Shape: none, {none}\n  Skin: none, {none}\n"),
        ),
    ] {
        for name in names {
            assert_eq!(
                why(file.to_str().unwrap(), name),
                (Some(0), expected.clone())
            );
        }
    }
    // The same for a page, which knows each by the ID.
    let (code, text) = ask(file.to_str().unwrap(), "0xA01~Skyrim.esm", &["--json"]);
    let mut answer: Value = serde_json::from_str(&text).unwrap();
    let tags = answer[0].as_object_mut().unwrap().remove("tags").unwrap();
    assert_eq!(tags, json!(["guard", "common", "nord"]));
    let anna = json!([{
        "id": "0xA01~Skyrim.esm", "name": "Anna Stone", "woman": true, "race": "Nords", "weight": 100,
        "shape": "one of Slim, Strong", "example": "Slim",
        "shape_by": format!("by the rule \"Guard\"{each}"),
        "skin": "Fair", "skin_by": "by the rule \"Rest\"",
        "paints": ["S: Dot, by the rule \"Guard\", for 30 of 100"]
    }]);
    assert_eq!((code, answer), (Some(0), anna));
    // Without rules, by chance.
    let (_, text) = why("--everybody", "Bjorn");
    assert!(
        text.contains("Shape: Tall, by chance, from General\n"),
        "{text}"
    );
    for nobody in ["Dora", "TownKid", "0xB01~Skyrim.esm", "Gone"] {
        let (code, text) = why("--everybody", nobody);
        assert_eq!(code, Some(1), "{text}");
        let refuses = "No person who is surely an adult";
        assert!(text.starts_with(refuses), "{text}");
        let (code, text) = ask("--everybody", nobody, &["--json"]);
        assert_eq!(code, Some(1), "{text}");
        assert!(text.starts_with(refuses), "{text}");
    }
    assert!(!setup.0.0.join("output").exists());

    // Not all names of a long list.
    for (last, end) in [
        ('E', "A, B, C, D, E\n"),
        ('G', "A, B, C, D, E and 2 more\n"),
    ] {
        let names: Vec<_> = ('A'..=last).map(String::from).collect();
        setup.json(OBODY, json!({ "blacklistedNpcs": names }));
        let text = setup.looks(None).text;
        assert!(
            text.contains(&format!("your choices here may come first: {end}")),
            "{text}"
        );
    }
}

impl Setup {
    /// Runs the program with these arguments, and reads its JSON.
    fn page(&self, what: &str, more: &[&str]) -> (Option<i32>, Value) {
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
        program.arg(what).arg(self.0.data()).arg(self.0.list());
        let output = program.args(more).output().unwrap();
        let json = serde_json::from_slice(&output.stdout);
        (
            output.status.code(),
            json.unwrap_or_else(|e| panic!("{e}: {output:?}")),
        )
    }
}

/// How many people are in each group. A child in the same factions does not count.
#[test]
fn a_page_can_show_the_groups() {
    let setup = people("a_page_can_show_the_groups");
    let (code, choices) = setup.page("choices", &[]);
    assert_eq!(code, Some(0));
    let groups = choices["groups"].as_array().unwrap();
    let names: Vec<_> = groups.iter().map(|group| &group["name"]).collect();
    assert_eq!((names.len(), names[0]), (30, &json!("Jarls and stewards")));
    let with_people = groups.iter().filter(|group| group["npcs"] != 0);
    let expected = [
        json!({ "name": "Guards", "npcs": 1, "women": 1, "men": 0 }),
        json!({ "name": "Vampires", "npcs": 1, "women": 1, "men": 0 }),
        json!({ "name": "Townspeople", "npcs": 1, "women": 1, "men": 0 }),
        // All of them, whatever they do.
        json!({ "name": "High Elves", "npcs": 1, "women": 1, "men": 0, "is_race": true }),
        json!({ "name": "Nords", "npcs": 7, "women": 6, "men": 1, "is_race": true }),
    ];
    assert_eq!(with_people.collect::<Vec<_>>(), expected.each_ref());

    // Each person is in the first one that fits. Whoever the game makes from Hild has no group.
    let file = setup.0.0.join("rules.json");
    fs::write(&file, r#"{ "everybody": true, "rules": [] }"#).unwrap();
    let output = setup.0.0.join("output");
    let args = [&file, &output].map(|path| path.to_str().unwrap());
    let (_, plan) = setup.page("write", &[args[0], args[1], "--json"]);
    let group_of = |name: &str| {
        let mut npcs = plan["npcs"].as_array().unwrap().iter();
        npcs.find(|one| one["name"] == name)
            .map(|one| &one["group"])
    };
    assert_eq!(group_of("Hild"), Some(&json!("Guards")));
    assert_eq!(group_of("Karin"), Some(&json!("Townspeople")));
    assert_eq!(["Inga", "Mia"].map(group_of), [Some(&Value::Null); 2]);
    assert_eq!(group_of("Lena"), None);
}

/// First the own rules, then the settings for other mods, and then what fits by chance.
#[test]
fn everybody_can_have_a_look_beside_the_rules() {
    let setup = setup("everybody_beside_the_rules");
    let elves = json!({ "raceFemale": { "HighElfRace": ["Strong"], "NordRace": ["Strong"] } });
    setup.json(OBODY, elves);
    let nords = json!({ "race": ["HighElfRace", "NordRace"], "skins": ["Rough"] });
    // The settings of the user come after our rules.
    setup.json(OSKIN, json!({ "skinRules": { "Both": nords } }));
    let guards = json!({
        "name": "Guards", "who": { "npcs": ["Anna"] }, "presets": ["Slim"], "skins": ["Fair"]
    });
    let run = |rules: Value| setup.whole(&rules);
    let own = json!({ "rules": [guards] });
    let mut both = own.clone();
    both["everybody"] = json!(true);
    let looks = run(own);
    assert_eq!(
        looks.of("shape", &[ANNA, CELANN, BJORN]),
        ["Slim", "Strong", "-"]
    );
    assert_eq!(
        looks.of("skin", &[ANNA, CELANN, BJORN]),
        ["Fair", "Rough", "-"]
    );

    let looks = run(both.clone());
    assert_eq!(
        looks.of("shape", &[ANNA, CELANN, BJORN]),
        ["Slim", "Strong", "Tall"]
    );
    assert_eq!(
        looks.of("skin", &[ANNA, CELANN, BJORN]),
        ["Fair", "Rough", "-"]
    );
    // Bjorn has the only shape by chance. OBody NG finds the one for Celann by itself.
    let named = &looks.obody["npcFormID"]["Skyrim.esm"];
    assert_eq!(*named, json!({ "000A01": ["Slim"], "000A02": ["Tall"] }));
    let rules = looks.oskin["skinRules"].as_object().unwrap();
    assert!(rules.contains_key("Atrium: Guards"), "{rules:?}");
    assert!(!rules.contains_key("Atrium: Women"), "{rules:?}");
    let late = "only count after yours: Both\n";
    assert!(looks.text.contains(late), "{}", looks.text);

    // Two rules with one name would be one for OSkin NG.
    both["rules"][0]["name"] = json!("Women");
    let (code, text) = setup.run(&both);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("Two rules have the name \"Women\"."),
        "{text}"
    );
}

/// The same answer as in words, and who gets what.
#[test]
fn a_page_can_show_who_gets_what() {
    let setup = setup("a_page_can_show_who_gets_what");
    let paint = "textures/actors/character/slavetats";
    setup.write(&format!("{paint}/dot.dds"), b"DDS ");
    let tattoo = r#"[{"name": "Dot", "section": "S", "texture": "dot.dds", "area": "Body"}]"#;
    setup.write(&format!("{paint}/dot.json"), tattoo.as_bytes());
    let rules = json!({ "player": "Slim", "rules": [
        { "name": "Guards", "who": { "npcs": ["Anna"] }, "presets": ["Slim"], "paints": ["*"], "chance": 30 },
        { "name": "Mages", "who": { "npcs": ["Celann"] }, "skins": ["*", "Gone"] },
    ] });
    let file = setup.0.0.join("rules.json");
    fs::write(&file, rules.to_string()).unwrap();
    let output = setup.0.0.join("output");
    let args = [&file, &output].map(|path| path.to_str().unwrap());
    let (code, plan) = setup.page("write", &[args[0], args[1], "--json"]);
    assert_eq!(code, Some(2));
    assert!(output.join("SKSE/Plugins/AtriumLooks.txt").exists());
    let expected = json!([
        { "name": "Guards", "shapes": 1, "skins": 0, "paints": 1 },
        { "name": "Mages", "shapes": 0, "skins": 1, "paints": 0 },
    ]);
    assert_eq!(plan["rules"], expected);
    assert_eq!(plan["left_out"], 5);
    let why = "Choose the shape of your character in the menu of OBody NG or AutoBody AE";
    let by_chance = [("OBody NG", "shape"), ("OSkin NG", "skin")].map(|(other, what)| {
        format!("{other} is on and gives a {what} by chance to everybody for whom nothing is chosen here")
    });
    assert_eq!(plan["notes"], json!([why, by_chance[0], by_chance[1]]));
    // OBody NG and OSkin NG are there, so only the paint needs more.
    assert_eq!(plan["needs"], json!(["Atrium looks, for tattoos"]));
    let lines = [
        "Mages: there is no skin \"Gone\"",
        "Atrium looks, for tattoos",
    ];
    let problem = json!({ "title": "Not there, so nobody gets it", "lines": lines });
    assert_eq!(plan["problems"][0], problem);
    let none = "no rule that fits has one";
    let mut npcs = plan["npcs"].as_array().unwrap().clone();
    for npc in &mut npcs {
        let tags = npc.as_object_mut().unwrap().remove("tags").unwrap();
        assert!(
            tags.as_array().unwrap().contains(&json!("common")),
            "{tags}"
        );
    }
    assert_eq!(npcs.len(), 5, "{npcs:?}");
    let anna = json!({
        "id": "0xA01~Skyrim.esm", "name": "Anna Stone", "woman": true, "race": "Nords", "weight": 100,
        "shape": "Slim", "shape_by": "by the rule \"Guards\"",
        "skin": null, "skin_by": none, "paints": ["S: Dot, by the rule \"Guards\", for 30 of 100"]
    });
    assert_eq!(npcs[0], anna);
    let bjorn = json!({
        "id": "0xA02~Skyrim.esm", "name": "Bjorn", "woman": false, "race": "Nords", "weight": 100, "shape": null, "shape_by": none, "skin": null, "skin_by": none, "paints": []
    });
    assert_eq!(npcs[1], bjorn);
}

/// The first that decides, as OBody NG asks: the NPC, then those left out, then the groups.
#[test]
fn shapes_follow_the_settings_for_obody() {
    let any = "Slim+Strong";
    for (at, (about, by_rule, for_the_rest)) in [
        // Single NPCs count before our rules.
        (
            json!({ "npcFormID": { "skyrim.ESM": { "00000A01": ["Strong"] } } }),
            ["Strong", "Slim", "Slim", "Slim"],
            ["Strong", any, any, any],
        ),
        (
            json!({ "npc": { "Anna Stone": ["Strong"] }, "blacklistedRacesFemale": ["NordRace"] }),
            ["Strong", "Slim", "-", "-"],
            ["Strong", any, "-", "-"],
        ),
        (
            json!({
                "npcFormID": { "Skyrim.esm": { "A01": ["Strong"], "A05": ["Strong"] } },
                "blacklistedNpcs": ["Anna Stone"],
                "blacklistedNpcsFormID": { "Gerda.esp": ["FE000812"] }
            }),
            ["-", "Slim", "Strong", "-"],
            ["-", any, "Strong", "-"],
        ),
        // A preset that is not there says nothing. It is for men, or for clothing.
        (
            json!({ "npcFormID": { "Skyrim.esm": { "A01": ["Tall", "Slim Outfit"] } } }),
            ["Slim", "Slim", "Slim", "Slim"],
            [any, any, any, any],
        ),
        // Groups only for whom our rules say nothing, but always before chance.
        (
            json!({
                "raceFemale": { "NordRace": ["Slim"], "HighElfRace": ["Slim"] },
                "npcPluginFemale": { "Gerda.esp": ["Strong"] },
                "classFemale": { "MageClass": ["Slim", "Strong"] },
                "factionFemale": { "GuardFaction": ["Strong"] },
                "raceMale": { "HighElfRace": ["Tall"] }
            }),
            ["Slim", "Slim", "Slim", "Slim"],
            ["Strong", any, "Strong", "Strong"],
        ),
        (
            json!({
                "blacklistedClassesFemale": ["MageClass"],
                "blacklistedNpcsPluginFemale": ["Gerda.esp"],
                "classFemale": { "MageClass": ["Strong"] }
            }),
            ["Slim", "-", "-", "-"],
            [any, "-", "-", "-"],
        ),
        (
            json!({ "blacklistedPresetsFromRandomDistribution": ["Slim"] }),
            ["Slim", "Slim", "Slim", "Slim"],
            ["Strong", "Strong", "Strong", "Strong"],
        ),
        (
            json!({ "disablePresetDistribution": "female" }),
            ["Slim", "Slim", "Slim", "Slim"],
            ["-", "-", "-", "-"],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let setup = setup(&format!("shapes_{at}"));
        setup.json(OBODY, about.clone());
        for (rules, expected) in [(all_slim(), by_rule), (None, for_the_rest)] {
            let looks = setup.looks(rules);
            assert_eq!(looks.of("shape", &WOMEN), expected, "{about}");
            assert_eq!(looks.of("shape", &[BJORN]), ["Tall"], "{about}");
        }
    }
}

#[test]
fn groups_count_where_no_rule_fits() {
    let setup = setup("groups_count");
    setup.json(
        OBODY,
        json!({ "raceFemale": { "NordRace": ["Strong"] }, "raceMale": { "NordRace": ["Tall"] } }),
    );
    let mages = json!([{ "name": "M", "who": { "classes": ["MageClass"] }, "presets": ["Slim"] }]);
    let looks = setup.looks(Some(mages));
    let expected = ["Strong", "Slim", "Slim", "Strong"];
    assert_eq!(looks.of("shape", &WOMEN), expected);
    assert_eq!(looks.of("shape", &[BJORN]), ["Tall"]);
    let count = "OSkin NG: a shape for 3 people, a skin for 0\n";
    assert!(looks.text.contains(count), "{}", looks.text);
    assert!(looks.text.contains("M: a shape for 2 people"));
    let named = &looks.obody["npcFormID"]["Skyrim.esm"];
    assert_eq!(*named, json!({ "000A03": ["Slim"], "000A05": ["Slim"] }));

    // OBody NG asks single NPCs first, so chance must not name those of a group.
    let looks = setup.looks(None);
    let named = &looks.obody["npcFormID"]["Skyrim.esm"];
    assert_eq!(*named, json!({ "000A03": ["Slim", "Strong"] }));
}

#[test]
fn files_for_obody_add_up() {
    let setup = setup("files_for_obody_add_up");
    let faction = json!({ "GuardFaction": ["Slim"], "NoFaction": ["Strong"] });
    setup.json(
        OBODY,
        json!({
            "npcFormID": { "Skyrim.esm": { "A01": ["Slim"], "A03": ["Slim"] } },
            "blacklistedNpcsFormID": { "Skyrim.esm": ["A02", "A05"] },
            "blacklistedNpcs": ["Gerda"],
            "factionFemale": faction,
        }),
    );
    // Read by name, whatever the case: b, C, and what was set in the game at the end.
    setup.json(
        &format!("{OBODY_MORE}/C.json"),
        json!({ "npcFormID": { "Skyrim.esm": { "000A01": ["Strong"] } } }),
    );
    setup.json(
        &format!("{OBODY_MORE}/b.json"),
        json!({
            "npcFormID": { "Skyrim.esm": { "A01": ["Slim", "Strong"] } },
            "factionFemale": { "GuardFaction": ["Strong"] },
            "remove": {
                "npcFormID": { "Skyrim.esm": ["A03"] },
                "blacklistedNpcsFormID": { "Skyrim.esm": ["A05"] }
            },
        }),
    );
    let looks = setup.looks(None);
    let expected = ["Strong", "Slim+Strong", "Strong", "Slim+Strong"];
    assert_eq!(looks.of("shape", &WOMEN), expected);
    assert_eq!(looks.of("shape", &[BJORN]), ["-"]);

    let last = json!({
        "remove": { "blacklistedNpcs": ["Gerda"], "factionFemale": ["GuardFaction"] },
        "blacklistedNpcs": ["Celann"],
        "blacklistedNpcsFormID": { "Skyrim.esm": ["A01"] },
        // Only the settings of the user can do this.
        "disablePresetDistribution": "all"
    });
    setup.json(&format!("{OBODY_MORE}/~ZZZOBody_Ingame.json"), last);
    let looks = setup.looks(None);
    let expected = ["-", "Slim+Strong", "Slim+Strong", "Slim+Strong"];
    assert_eq!(looks.of("shape", &WOMEN), expected);
}

#[test]
fn settings_for_children_are_never_followed() {
    let setup = setup("settings_for_children");
    let ids = ["B01", "B02", "B03", "B04", "B05"];
    let named = ids.map(|id| (id.to_owned(), json!(["Slim"])));
    let named: Value = named.into_iter().collect::<serde_json::Map<_, _>>().into();
    setup.json(
        OBODY,
        json!({
            "npcFormID": { "Skyrim.esm": named },
            "npc": { "Dora": ["Slim"] },
            "raceFemale": { "NordRaceChild": ["Slim"], "KidRace": ["Slim"] }
        }),
    );
    setup.json(
        OSKIN,
        json!({ "skinRules": {
            "By name": { "npcFormID": { "Skyrim.esm": ids }, "skins": ["Fair"] },
            "All": { "skins": ["*"] }
        } }),
    );
    for rules in [None, all_slim()] {
        let looks = setup.looks(rules);
        for id in ids {
            assert!(
                !looks.list.contains(&format!("npc\t{id}")),
                "{}",
                looks.list
            );
        }
        let left_out = ids.map(|id| format!("000{id}"));
        let expected = json!({ "Skyrim.esm": left_out });
        assert_eq!(looks.obody["blacklistedNpcsFormID"], expected);
        let first = &looks.oskin["skinRules"]["Atrium: stay as they are"];
        assert_eq!(first["npcFormID"], expected);
    }
}

#[test]
fn skins_follow_the_rules_for_oskin() {
    let any = "Fair+Rough";
    for (at, (files, by_rule, for_the_rest)) in [
        // The settings of the user and of other mods come after ours, whatever their name is.
        (
            vec![(
                OSKIN.to_owned(),
                json!({ "Mages": { "class": ["mageclass"], "skins": ["Rough"] } }),
            )],
            ["Fair", "Fair", "Fair", "Fair"],
            [any, "Rough", "Rough", any],
        ),
        (
            vec![(
                format!("{OSKIN_MORE}/Z.json"),
                json!({ "Mages": { "class": ["mageclass"], "skins": ["Rough"] } }),
            )],
            ["Fair", "Fair", "Fair", "Fair"],
            [any, "Rough", "Rough", any],
        ),
        (
            vec![
                (
                    IN_GAME.to_owned(),
                    json!({
                        "Gerda": { "plugin": ["gerda.esp"], "skins": ["Rough"] },
                        "Same": { "faction": ["NoFaction"], "skins": ["Rough"] }
                    }),
                ),
                (
                    format!("{OSKIN_MORE}/Aaa.json"),
                    json!({
                        "Same": { "skins": ["Fair"] },
                        "Rest": { "faction": ["GuardFaction"], "skins": ["Rough"] }
                    }),
                ),
            ],
            ["Fair", "Fair", "Fair", "Rough"],
            ["Rough", any, "Rough", "Rough"],
        ),
        // Whole skins of the game, all but one, and one that is off. The first that fits counts.
        (
            vec![(
                IN_GAME.to_owned(),
                json!({
                    "1 off": { "skins": ["Fair"], "off": true },
                    "2 elves": { "race": ["HighElfRace"], "gameSkin": true },
                    "3 one": { "npcFormID": { "Gerda.esp": ["812"] }, "skins": ["fair", "Gone"] },
                    "4 gone": { "npcFormID": { "Skyrim.esm": ["A05"] }, "skins": ["Gone"] },
                    "5 all but all": { "skins": ["*"], "exceptSkins": ["Fair", "rough"] },
                    "5 nowhere": { "npcFormID": { "Gone.esp": ["A05"] }, "skins": ["Fair"] },
                    "6 women": { "sex": "female", "skins": ["*"], "exceptSkins": ["Fair"] },
                    "7 Anna": { "npcFormID": { "Skyrim.esm": ["A01"] }, "skins": ["Fair"] }
                }),
            )],
            ["Rough", "-", "Rough", "Fair"],
            ["Rough", "-", "Rough", "Fair"],
        ),
        (
            vec![(
                IN_GAME.to_owned(),
                json!({
                    "By weight": { "weight": [0, 50], "skins": ["Rough"] },
                    "Some": { "chance": 50, "skins": ["Rough"] },
                    "By keyword": { "keyword": ["ActorTypeNPC"], "sex": "male", "skins": ["Rough"] }
                }),
            )],
            ["Fair", "Fair", "Fair", "Fair"],
            [any, any, any, any],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let setup = setup(&format!("skins_{at}"));
        for (file, rules) in &files {
            setup.json(file, json!({ "skinRules": rules }));
        }
        for (rules, expected) in [(all_slim(), by_rule), (None, for_the_rest)] {
            let looks = setup.looks(rules.clone());
            assert_eq!(looks.of("skin", &WOMEN), expected, "{files:?}");
            assert_eq!(looks.of("skin", &[BJORN]), ["-"]);
            // Ours would come before theirs in OSkin NG, which gives the rest a skin by itself.
            let ours = looks.oskin["skinRules"].as_object().unwrap().len();
            assert_eq!(ours, 1 + usize::from(rules.is_some()));
        }
        let open = "cannot follow these rules for OSkin NG: By weight, Some\n";
        assert!(!setup.looks(None).text.contains(open));
        fs::remove_file(setup.0.data().join("SKSE/Plugins/OSkin.dll")).unwrap();
        let text = setup.looks(None).text;
        assert_eq!(text.contains(open), at == 4, "{text}");
    }
}

#[test]
fn the_first_in_a_file_counts() {
    let setup = setup("the_first_in_a_file");
    let factions = r#"{"factionFemale": {"GuardFaction": ["Strong"], "Aa town": ["Slim"]}}"#;
    setup.write(OBODY, factions.as_bytes());
    let rules = r#"{"skinRules": {
        "B": {"faction": ["GuardFaction"], "skins": ["Rough"]}, "A": {"skins": ["Fair"]}
    }}"#;
    setup.write(OSKIN, rules.as_bytes());
    let looks = setup.looks(None);
    assert_eq!(looks.of("shape", &[DAGNY]), ["Strong"]);
    assert_eq!(looks.of("skin", &WOMEN), ["Rough", "Fair", "Rough", "Fair"]);
}

#[test]
fn files_for_oskin_add_up() {
    let setup = setup("files_for_oskin_add_up");
    let file = |name: &str, about| setup.json(&format!("{OSKIN_MORE}/{name}.json"), about);
    let skins = || setup.looks(None).of("skin", &[ANNA]).concat();
    file(
        "b",
        json!({ "skinRules": { "One": { "skins": ["Rough"] } } }),
    );
    assert_eq!(skins(), "Rough");
    file(
        "C",
        json!({ "skinRules": { "Two": { "skins": ["Fair"] } } }),
    );
    assert_eq!(skins(), "Fair");
    file(
        "d",
        json!({ "remove": { "skinRules": ["Two"] }, "disableSkinDistribution": "all" }),
    );
    assert_eq!(skins(), "Rough");
}

/// The game makes Ada from Anna or Celann, and only Anna is a guard.
#[test]
fn all_that_the_game_can_pick_must_fit() {
    let game = children(game()).list(0xC02, "Any", &[0xA01, 0xA03]);
    let game = game.from(0xC04, "Ada", NORD, 0xC02, 0xFFFF);
    let setup = with_body("all_must_fit", &[("Skyrim.esm", game.bytes())]);
    let guards = json!({ "factionFemale": { "GuardFaction": ["Strong"] } });
    setup.json(OBODY, guards);
    assert_eq!(
        setup.looks(None).of("shape", &[ANNA, "C04"]),
        ["Strong", "Slim+Strong"]
    );
}

/// More.esp changes Anna. Only the blacklist asks for the plugin that made her.
#[test]
fn plugins_that_only_change_an_npc_count() {
    let game = children(game());
    let more = npc(
        Made::new(LIGHT, &["Skyrim.esm"]),
        0xA01,
        "Anna",
        WOMAN,
        NORD,
        &[],
    );
    let plugins = [("Skyrim.esm", game.bytes()), ("More.esp", more.bytes())];
    let setup = with_body("plugins_that_change", &plugins);
    let group = json!({ "npcPluginFemale": { "More.esp": ["Strong"] } });
    setup.json(OBODY, group);
    let rule = json!({ "plugin": ["more.esp"], "skins": ["Rough"] });
    setup.json(OSKIN, json!({ "skinRules": { "More": rule } }));
    let looks = setup.looks(None);
    let people = [ANNA, CELANN];
    assert_eq!(looks.of("shape", &people), ["Strong", "Slim+Strong"]);
    assert_eq!(looks.of("skin", &people), ["Rough", "Fair+Rough"]);
    setup.json(
        OBODY,
        json!({ "blacklistedNpcsPluginFemale": ["More.esp"] }),
    );
    assert_eq!(setup.looks(None).of("shape", &people), ["Slim+Strong"; 2]);
}

/// Names of presets and skins that are for children, or may be.
#[test]
fn what_is_for_children_is_never_used() {
    let setup = setup("what_is_for_children");
    let preset = r#"<SliderPresets><Preset name="Little" set="CBBE Body"><SetSlider name="Belly" size="big" value="0"/></Preset></SliderPresets>"#;
    setup.write(
        "CalienteTools/BodySlide/SliderPresets/Little.xml",
        preset.as_bytes(),
    );
    setup.write("textures/OSkin/Child/femalebody_1.dds", b"DDS ");
    let named = json!({ "Skyrim.esm": { "A01": ["Little"], "A03": ["Little", "Strong"] } });
    setup.json(OBODY, json!({ "npcFormID": named }));
    setup.json(
        OSKIN,
        json!({ "skinRules": { "All": { "skins": ["Child"] } } }),
    );
    let looks = setup.looks(all_slim());
    assert_eq!(
        looks.of("shape", &WOMEN),
        ["Slim", "Strong", "Slim", "Slim"]
    );
    assert_eq!(looks.of("skin", &WOMEN), ["Fair"; 4]);
    for name in ["Little", "Child"] {
        assert!(!looks.list.contains(name), "{}", looks.list);
    }
}

#[test]
fn keywords_from_spid_count() {
    let setup = setup("keywords_from_spid");
    let lines = "Keyword = Noble|Anna\nKeyword = Noble|Dora\nKeyword = Noble|Gerda|NONE|NONE|NONE|NONE|50\n";
    setup.write("Some_DISTR.ini", lines.as_bytes());
    let ours = json!([{ "name": "Ours", "who": { "keywords": ["noble"] }, "presets": ["Strong"] }]);
    let theirs = json!({ "Theirs": { "keyword": ["Noble"], "skins": ["Rough"] } });
    setup.json(OSKIN, json!({ "skinRules": theirs }));
    let looks = setup.looks(Some(ours));
    assert_eq!(looks.of("shape", &WOMEN), ["Strong", "-", "-", "-"]);
    assert_eq!(looks.of("skin", &WOMEN), ["Rough", "-", "-", "-"]);
    assert!(!looks.list.contains("npc\tB01"));
}

#[test]
fn who_wants_no_skin_must_be_named() {
    let setup = setup("who_wants_no_skin");
    let lines = b"Keyword = RSVignore|Anna,Celann,Dagny\n";
    setup.write("Some_DISTR.ini", lines);
    let named = json!({ "npcFormID": { "Skyrim.esm": ["A05"] }, "skins": ["Rough"] });
    let rules = json!({ "Named": named, "Rest": { "skins": ["Rough"] } });
    setup.json(OSKIN, json!({ "skinRules": rules }));
    let looks = setup.looks(None);
    assert_eq!(looks.of("skin", &WOMEN), ["-", "-", "Rough", "Rough"]);
    let ours = json!([
        { "name": "One", "who": { "npcs": ["Anna"] }, "skins": ["Fair"] },
        { "name": "All", "skins": ["Fair"] }
    ]);
    let looks = setup.looks(Some(ours));
    assert_eq!(looks.of("skin", &WOMEN), ["Fair", "-", "Rough", "Fair"]);
    // Without a file for OSkin NG, and then if it says that they get one all the same.
    fs::remove_file(setup.0.data().join(OSKIN)).unwrap();
    let looks = setup.looks(None);
    let both = "Fair+Rough";
    assert_eq!(looks.of("skin", &WOMEN), ["-", "-", "-", both]);
    setup.json(OSKIN, json!({ "excludedNpcsGetSkins": true }));
    assert_eq!(setup.looks(None).of("skin", &WOMEN), [both; 4]);
}

#[test]
fn skins_that_nobody_gets_by_chance() {
    let setup = setup("skins_by_chance");
    let not = json!({ "blacklistedSkinsFromRandomDistribution": ["rough"] });
    setup.json(OSKIN, not);
    assert_eq!(setup.looks(None).of("skin", &WOMEN), ["Fair"; 4]);
    setup.json(OSKIN, json!({ "disableSkinDistribution": "all" }));
    assert_eq!(setup.looks(None).of("skin", &WOMEN), ["-"; 4]);
    assert_eq!(setup.looks(all_slim()).of("skin", &WOMEN), ["Fair"; 4]);
}

/// What somebody does not like is for nobody, unless a rule says its name.
#[test]
fn what_the_user_does_not_want_is_only_for_who_is_named() {
    let setup = setup("what_the_user_does_not_want");
    let run = |rules: Value| {
        let rules = json!({
            "rules": rules, "everybody": true, "work": false,
            "without": { "presets": ["slim", "Gone"], "skins": ["Rough"] }
        });
        setup.whole(&rules)
    };
    let looks = run(json!([]));
    assert_eq!(looks.of("shape", &WOMEN), ["Strong"; 4]);
    assert_eq!(looks.of("skin", &WOMEN), ["Fair"; 4]);
    // The two mods know the same setting, for whoever they choose for.
    let shapes = &looks.obody["blacklistedPresetsFromRandomDistribution"];
    assert_eq!(*shapes, json!(["slim", "Gone"]));
    let skins = &looks.oskin["blacklistedSkinsFromRandomDistribution"];
    assert_eq!(*skins, json!(["Rough"]));

    let anna = json!({
        "name": "Anna", "who": { "npcs": ["Anna"] }, "presets": ["Slim"], "skins": ["Rough"]
    });
    let all = json!({ "name": "All", "presets": ["S*"], "skins": ["*"] });
    let looks = run(json!([anna, all]));
    assert_eq!(
        looks.of("shape", &WOMEN),
        ["Slim", "Strong", "Strong", "Strong"]
    );
    assert_eq!(looks.of("skin", &WOMEN), ["Rough", "Fair", "Fair", "Fair"]);
}

/// "Bow" is where a weapon goes, so it is no shape.
const TEMPLATES: &str = "#Bow=Body@1\r\nSlim = Body@0.0:1.0|Arms@1, Legs@0.5 / Body@0.3\r\n\
    Bow=RMWBow@1.0, RMFMagic@2\r\nGone=Body@1\r\nGone=RMWBow@1\r\n";

#[test]
fn who_has_a_shape_from_racemenu_keeps_it() {
    let setup = setup("shape_from_racemenu");
    setup.write(
        &format!("{BODYGEN}/Skyrim.esm/templates.ini"),
        TEMPLATES.as_bytes(),
    );
    for (morphs, who) in [
        ("All|Female=Slim", &WOMEN[..]),
        ("All|Male=Slim", &[BJORN]),
        ("All=Slim", &[]),
        ("All|Female=Bow", &[]),
        ("#All|Female=Slim\r\n# Skyrim.esm|A03=Slim", &[]),
        ("Skyrim.esm|00000A01 = Bow, Bow|slim", &[ANNA]),
        ("Skyrim.esm|A01|Male=Slim", &[]),
        ("Gerda.esp|All=Slim", &[GERDA]),
        ("Gone.esp|All=Slim\r\nGone.esp|A05=Slim", &[]),
        ("Skyrim.esm|All|Female|HighElfRace=Slim", &[CELANN]),
        ("All|Female|NoSuchRace=Slim", &[]),
        ("Skyrim.esm|All,Skyrim.esm|906=Slim", &[ANNA, DAGNY]),
        // The last one that fits counts.
        (
            "All|Female=Slim\r\nSkyrim.esm|A05=Bow\r\nSkyrim.esm|A03=Gone, Unknown",
            &[ANNA, GERDA],
        ),
    ] {
        setup.write(
            &format!("{BODYGEN}/Skyrim.esm/morphs.ini"),
            morphs.as_bytes(),
        );
        let looks = setup.looks(all_slim());
        for npc in WOMEN.iter().chain([&BJORN]) {
            let keeps = looks.of("shape", &[npc]) == ["-"];
            assert_eq!(keeps, who.contains(npc), "{npc}, {morphs}");
        }
        let count = match who.len() {
            1 => "1 person keeps the shape that another mod gives them\n".to_owned(),
            n => format!("{n} people keep the shape that another mod gives them\n"),
        };
        assert_eq!(
            looks.text.contains(&count),
            !who.is_empty(),
            "{}",
            looks.text
        );
    }
}

#[test]
fn shapes_from_racemenu_and_other_settings() {
    let setup = setup("racemenu_and_others");
    let file = |name: &str, text: &str| setup.write(&format!("{BODYGEN}/{name}"), text.as_bytes());
    file("Skyrim.esm/templates.ini", TEMPLATES);
    file(
        "Skyrim.esm/morphs.ini",
        "Skyrim.esm|A01=Slim\nSkyrim.esm|A03=Slim",
    );
    // Only the folder of a plugin that is there counts.
    file("Gone.esp/morphs.ini", "All|Female=Slim");
    for rules in [all_slim(), None] {
        let looks = setup.looks(rules);
        let shapes = looks.of("shape", &WOMEN);
        assert_eq!(shapes[..2], ["-", "-"], "{}", looks.text);
        assert!(!shapes[2..].contains(&"-".into()), "{shapes:?}");
        // OBody NG would add its own to that of RaceMenu.
        let left_out = &looks.obody["blacklistedNpcsFormID"]["Skyrim.esm"];
        let left_out: Vec<_> = left_out.as_array().unwrap().iter().skip(5).collect();
        assert_eq!(left_out, ["000A01", "000A03"]);
        assert!(!looks.of("skin", &[ANNA, CELANN]).contains(&"-".into()));
    }

    // Who is named for OBody NG gets that, and all if BodyGen is turned off.
    let named = json!({ "npcFormID": { "Skyrim.esm": { "A01": ["Strong"] } } });
    setup.json(OBODY, named);
    let shapes = || setup.looks(all_slim()).of("shape", &WOMEN[..3]);
    assert_eq!(shapes(), ["Strong", "-", "Slim"]);
    let ini = "SKSE/Plugins/skee64.ini";
    setup.write(ini, b"[Features]\r\nbEnableBodyGen=1\r\n");
    assert_eq!(shapes(), ["Strong", "-", "Slim"]);
    let ini = "SKSE/Plugins/skee64_custom.ini";
    setup.write(ini, b"[Features]\r\nbEnableBodyGen = 0\r\n");
    assert_eq!(shapes(), ["Strong", "Slim", "Slim"]);
}
