//! What people get by themselves: the shares of the page General, and what a mod made for some of them.
mod setup;

use serde_json::{Value, json};
use setup::made_up::{link, race_data, text};
use setup::{CHILD, ELF, NORD, PERSON, SLIDER, Setup, WOMAN, children, game, npc, race};
use std::fs;
use std::process::Command;

const OLD: u32 = 0x910;

/// Four women and a man who are surely adults, one of the women old, and children.
fn setup(test: &str) -> Setup {
    let game = race(children(game()), OLD, "ElderRace", false, PERSON);
    let game = npc(game, 0xA11, "Hilde", WOMAN, OLD, &[]);
    let game = game.record("FACT", 0x920, "ThalmorFaction", &[]);
    let agent = [link("SNAM", 0x920)];
    let game = npc(game, 0xA12, "Elenwen", WOMAN, ELF, &agent);
    let setup = Setup::new(test, &[("Skyrim.esm", game.bytes())]);
    for (file, name) in [("f", "Altmer Beauty"), ("g", "Hagraven Body")] {
        let set = "CBBE Body";
        let text = format!(
            "<SliderPresets><Preset name=\"{name}\" set=\"{set}\">{SLIDER}</Preset></SliderPresets>"
        );
        let file = format!("CalienteTools/BodySlide/SliderPresets/{file}.xml");
        setup.write(&file, text.as_bytes());
    }
    let paint = |name: &str| {
        let folder = "textures/actors/character/slavetats/pack";
        setup.write(&format!("{folder}/{name}.dds"), b"DDS ");
        let texture = format!("pack\\{name}.dds");
        json!({ "section": "Pack", "name": name, "area": "Body", "texture": texture })
    };
    let all = [
        "Dragon Back",
        "Oak Arm",
        "Altmer Sign",
        "Thalmor Mark",
        "Empty",
        "Scar 1",
    ];
    let file = "textures/actors/character/slavetats/pack.json";
    setup.write(file, json!(all.map(paint)).to_string().as_bytes());
    setup
}

fn list(setup: &Setup) -> String {
    let file = setup.0.0.join("output/SKSE/Plugins/AtriumLooks.txt");
    fs::read_to_string(file).unwrap()
}

/// The shapes, or the tattoos, that this one can get, and by what.
fn gets(plan: &Value, name: &str) -> (Value, Value, Vec<String>) {
    let mut people = plan["npcs"].as_array().unwrap().iter();
    let one = people.find(|one| one["name"] == name).unwrap();
    let paints = one["paints"].as_array().unwrap().iter();
    let paints = paints.map(|paint| paint.as_str().unwrap().to_owned());
    (
        one["shape"].clone(),
        one["shape_by"].clone(),
        paints.collect(),
    )
}

/// The shape that a page shows for somebody whom the game rolls for.
fn example(plan: &Value, name: &str) -> Value {
    let mut people = plan["npcs"].as_array().unwrap().iter();
    people.find(|one| one["name"] == name).unwrap()["example"].clone()
}

#[test]
fn what_is_made_for_somebody_is_only_for_them() {
    let setup = setup("what_is_made_for_somebody");
    let (_, plan) = setup.plan(&json!({ "rules": [], "everybody": true, "work": false }));
    let by = "made for High Elves";
    assert_eq!(
        gets(&plan, "Celann"),
        (json!("Altmer Beauty"), json!(by), vec![])
    );
    let (shape, by, _) = gets(&plan, "Anna Stone");
    let general = "by chance, from General, and the game chooses for each of them";
    assert_eq!((shape, by), (json!("one of Slim, Strong"), json!(general)));
    // Nobody has the body of a hagraven, and nobody gets either by a star.
    assert!(!list(&setup).contains("Hagraven"));
    let star = json!([{ "name": "All", "presets": ["*"], "paints": ["*"] }]);
    setup.plan(&json!({ "rules": star }));
    let text = list(&setup);
    assert!(
        !text.contains("Hagraven") && !text.contains("Altmer"),
        "{text}"
    );
    assert!(
        text.contains("Dragon Back") && !text.contains("Empty"),
        "{text}"
    );
    // By hand anything is possible, with a warning.
    let hand = json!([{ "name": "All", "who": { "sex": "female" }, "presets": ["Altmer Beauty", "Hagraven Body"] }]);
    let (_, text) = setup.run(&json!({ "rules": hand }));
    for line in [
        "All: \"Altmer Beauty\" is made for High Elves, and 2 of these people are not",
        "All: \"Hagraven Body\" is made for creatures, and they are not",
    ] {
        assert!(text.contains(line), "{text}");
    }
    // A choice of the user counts first, and what is off is for nobody.
    let one =
        json!([{ "name": "Elves", "who": { "races": ["HighElfRace"] }, "presets": ["Slim"] }]);
    let (_, plan) = setup.plan(&json!({ "rules": one, "everybody": true, "work": false }));
    assert_eq!(gets(&plan, "Celann").0, "Slim");
    let off = json!({ "presets": ["Altmer Beauty"] });
    let (_, plan) =
        setup.plan(&json!({ "rules": [], "everybody": true, "work": false, "without": off }));
    assert_eq!(gets(&plan, "Celann").0, "one of Slim, Strong");
}

/// Followers and races of mods, which no list here knows.
#[test]
fn a_look_named_after_somebody_is_theirs() {
    const UNIQUE: u32 = 0x20;
    const LILMOTHIIT: u32 = 0x930;
    let named = |name: &str| [text("FULL", name)];
    let game = race(children(game()), OLD, "ElderRace", false, PERSON);
    let fields = [
        race_data(false, 1.0),
        link("KWDA", PERSON),
        text("FULL", "Lilmothiit"),
    ];
    let game = game.record("RACE", LILMOTHIIT, "LilmothiitRace", &fields);
    let game = npc(game, 0xA21, "R", WOMAN | UNIQUE, NORD, &named("Rosa Dune"));
    let game = npc(
        game,
        0xA22,
        "Mia1",
        WOMAN | UNIQUE,
        NORD,
        &named("Mira Oak"),
    );
    let game = npc(
        game,
        0xA23,
        "Mia2",
        WOMAN | UNIQUE,
        NORD,
        &named("Mira Elm"),
    );
    let game = npc(
        game,
        0xA24,
        "Sora",
        WOMAN | UNIQUE,
        LILMOTHIIT,
        &named("Sora"),
    );
    let game = npc(game, 0xA25, "Kid", WOMAN | UNIQUE, CHILD, &named("Lucy"));
    let game = npc(
        game,
        0xA26,
        "Tia",
        WOMAN | UNIQUE,
        LILMOTHIIT,
        &named("Tia"),
    );
    let animal = [race_data(false, 1.0), text("FULL", "Dog")];
    let game = game.record("RACE", 0x931, "DogRace", &animal);
    let game = npc(game, 0xA27, "Dog", WOMAN | UNIQUE, 0x931, &named("Meeko"));
    let game = npc(game, 0xA28, "Ghost", WOMAN | UNIQUE, NORD, &named("  "));
    let game = npc(game, 0xA29, "Riddle", WOMAN | UNIQUE, NORD, &named("?! "));
    let setup = Setup::new(
        "a_look_named_after_somebody",
        &[("Skyrim.esm", game.bytes())],
    );
    for name in [
        "CBBE Rosa SSE",
        "CBBE 3BA",
        "Mira Body",
        "Lilmothiit Curvy",
        "Lucy",
        "Meeko Body",
        "Tia",
        " ",
    ] {
        let text = format!(
            "<SliderPresets><Preset name=\"{name}\" set=\"CBBE Body\">{SLIDER}</Preset></SliderPresets>"
        );
        let file = format!("CalienteTools/BodySlide/SliderPresets/{name}.xml");
        setup.write(&file, text.as_bytes());
    }
    for part in ["femalebody_1", "femalehands_1", "femalehead"] {
        setup.write(
            &format!("textures/OSkin/Lilmothiit Fur/female/{part}.dds"),
            b"DDS ",
        );
    }
    let paint = json!([{ "section": "Pack", "name": "Lilmothiit Paw", "area": "Body", "texture": "pack\\paw.dds" }]);
    let tattoos = "textures/actors/character/slavetats";
    setup.write(&format!("{tattoos}/pack/paw.dds"), b"DDS ");
    setup.write(
        &format!("{tattoos}/pack.json"),
        paint.to_string().as_bytes(),
    );
    let shares = json!({ "women": { "paints": { "tattoos": 100 } } });
    let (_, plan) =
        setup.plan(&json!({ "rules": [], "everybody": true, "work": false, "shares": shares }));
    let shape = |name| gets(&plan, name).0;
    assert_eq!(shape("Rosa Dune"), "CBBE Rosa SSE");
    assert_eq!(gets(&plan, "Rosa Dune").1, "made for Rosa Dune");
    assert_eq!(shape("Sora"), "Lilmothiit Curvy");
    // A shape for one person counts before that of their race.
    assert_eq!(shape("Tia"), "Tia");
    let skin = |name: &str| {
        let mut people = plan["npcs"].as_array().unwrap().iter();
        people.find(|one| one["name"] == name).unwrap()["skin"].clone()
    };
    assert_eq!(
        [skin("Sora"), skin("Anna Stone")],
        [json!("Lilmothiit Fur"), json!("one of Fair, Rough")]
    );
    // The race of a mod in the name of a tattoo only says what it shows.
    assert_eq!(gets(&plan, "Anna Stone").2.len(), 1);
    // Two people have this name, so it is for everyone, and nobody knows that a child has the other.
    let others = "one of Slim, Strong, CBBE 3BA, Lucy, Meeko Body and 1 more";
    assert_eq!(shape("Anna Stone"), others);
    // "CBBE 3BA" says nothing about a person, and no more do these names.
    for name in ["Ghost", "?!"] {
        let by = gets(&plan, name).1;
        assert_eq!(by, "by chance, from General", "{name}");
    }
    assert!(!list(&setup).contains("npc\tA25\t"));
}

#[test]
fn a_shape_can_fit_the_work() {
    let setup = setup("a_shape_can_fit_the_work");
    let obody = setup.0.data().join("SKSE/Plugins/OBody.dll");
    fs::remove_file(&obody).unwrap();
    let without = json!({ "presets": ["Altmer Beauty"] });
    let mut rules = json!({ "rules": [], "everybody": true, "work": false, "without": without });
    let (_, before) = setup.plan(&rules);
    let elenwen = "one of Slim, Strong";
    let by = "by chance, from General, and the game chooses for each of them";
    let expected = (json!(elenwen), json!(by), vec![]);
    assert_eq!(gets(&before, "Elenwen"), expected);
    let has = |line: &str| list(&setup).lines().any(|one| one == line);
    assert!(has("look\tf\t0,1\t0,1") && !has("look\tf\t8571:0;1428:1\t0,1"));

    // That is so without a word about it.
    rules.as_object_mut().unwrap().remove("work");
    let (_, plan) = setup.plan(&rules);
    let by = "by chance, from General, more often slim or average for their work, and the game chooses for each of them";
    let expected = (json!(elenwen), json!(by), vec![]);
    assert_eq!(gets(&plan, "Elenwen"), expected);
    let guard = gets(&plan, "Anna Stone").1;
    assert!(
        guard
            .as_str()
            .unwrap()
            .contains("more often athletic for their work")
    );
    assert_eq!(plan["rules"], before["rules"]);
    // The slim one six times as often as the strong one.
    assert!(has("look\tf\t8571:1;1428:0\t0,1"));
    // A guard has the strong one three times as often.
    assert!(has("look\tf\t7500:0;2500:1\t0,1"));
    let one_of_two = |plan| ["Slim", "Strong"].map(|name| example(plan, "Elenwen") == name);
    assert!(one_of_two(&plan).contains(&true), "{plan}");
    let is_said = |plan: &Value| {
        plan["notes"]
            .to_string()
            .contains("OBody NG chooses for each")
    };
    assert!(!is_said(&plan));

    // The choice of the user counts, and OBody NG takes any of them.
    let own = json!([{ "name": "Own", "who": { "factions": ["ThalmorFaction"] }, "presets": ["Strong"] }]);
    rules["rules"] = own;
    let (_, plan) = setup.plan(&rules);
    assert_eq!(gets(&plan, "Elenwen").0, "Strong");
    assert_eq!(example(&plan, "Elenwen"), Value::Null);
    fs::write(obody, b"").unwrap();
    assert!(is_said(&setup.plan(&rules).1));
    rules["rules"] = json!([]);
    assert!(one_of_two(&setup.plan(&rules).1).contains(&true));
    rules["work"] = json!(false);
    assert!(!is_said(&setup.plan(&rules).1));
}

#[test]
fn obody_gives_a_person_the_shape_that_the_page_shows() {
    const UNIQUE: u32 = 0x20;
    let name = |at: u32| format!("One{at}");
    let game = (0..40).fold(children(game()), |game, at| {
        npc(game, 0xC00 + at, &name(at), WOMAN | UNIQUE, NORD, &[])
    });
    let plugins = [("Skyrim.esm", game.bytes())];
    let setup = Setup::new("obody_gives_a_person_the_shape", &plugins);
    let women = json!({ "presets": { "slim": 40, "athletic": 30 } });
    let rules = json!({ "rules": [], "everybody": true, "shares": { "women": women } });
    let (_, plan) = setup.plan(&rules);
    let obody = fs::read_to_string(setup.output("OBody")).unwrap();
    let obody: Value = serde_json::from_str(&obody).unwrap();
    let shapes = &obody["npcFormID"]["Skyrim.esm"];
    let left_out = obody["blacklistedNpcsFormID"]["Skyrim.esm"].as_array();
    let left_out = left_out.unwrap();
    let mut seen = [0; 3];
    for at in 0..40 {
        let id = json!(format!("{:06X}", 0xC00 + at));
        let shape = gets(&plan, &name(at)).0;
        let is_none = shape.is_null();
        assert_eq!(left_out.contains(&id), is_none, "{id}: {shape}");
        let named = &shapes[id.as_str().unwrap()];
        let expected = if is_none { Value::Null } else { json!([shape]) };
        assert_eq!(*named, expected);
        seen[["Slim", "Strong"]
            .iter()
            .position(|name| shape == *name)
            .unwrap_or(2)] += 1;
    }
    assert!(!seen.contains(&0), "{seen:?}");
    // The game has many guards, so OBody NG chooses for each of them.
    assert_eq!(shapes["000A01"], json!(["Slim", "Strong"]));
    let notes = plan["notes"].to_string();
    assert!(notes.contains("OBody NG chooses for each guard"), "{notes}");

    // AutoBody AE does not read our file, so nobody knows what it chooses.
    fs::remove_file(setup.0.data().join("SKSE/Plugins/OBody.dll")).unwrap();
    setup.write("SKSE/Plugins/autoBodyAE.dll", b"");
    let (_, plan) = setup.plan(&rules);
    assert_eq!(gets(&plan, &name(0)).0, "one of Strong, Slim");
    let is_said = |rule: Value| {
        let (_, plan) = setup.plan(&json!({ "rules": [rule] }));
        plan["notes"]
            .to_string()
            .contains("your choices for shapes do not count")
    };
    assert!(is_said(
        json!({ "name": "Own", "who": {}, "presets": ["Slim"] })
    ));
    assert!(!is_said(
        json!({ "name": "Own", "who": {}, "skins": ["*"] })
    ));
}

#[test]
fn a_ready_start_goes_by_the_shapes_that_there_are() {
    let setup = setup("a_ready_start");
    fs::remove_file(setup.0.data().join("SKSE/Plugins/OBody.dll")).unwrap();
    let shares = json!({ "start": "natural" });
    let mut rules = json!({ "rules": [], "everybody": true, "work": false, "shares": shares });
    setup.plan(&rules);
    let has = |line: &str| list(&setup).lines().any(|one| one == line);
    // Slim and Strong: slim ones have the rest, since there is nothing average.
    assert!(has("look\tf\t5000:0;5000:1\t0,1"), "{}", list(&setup));
    // Without strong ones nobody goes without a shape.
    rules["without"] = json!({ "presets": ["Strong"] });
    setup.plan(&rules);
    assert!(has("look\tf\t0\t0,1"), "{}", list(&setup));
    rules["shares"]["start"] = json!("Other");
    assert_eq!(setup.run(&rules).0, 1);
}

#[test]
fn the_numbers_of_general_are_in_the_list() {
    let setup = setup("the_numbers_of_general");
    let women =
        json!({ "presets": { "slim": 25 }, "paints": { "tattoos": 30, "tattoos/arms": 10 } });
    let men = json!({ "presets": { "other": 0 } });
    let rules = json!({ "rules": [], "everybody": true, "work": false, "shares": { "women": women, "men": men } });
    let (_, plan) = setup.plan(&rules);
    let text = list(&setup);
    let has = |line: &str| assert!(text.lines().any(|one| one == line), "{line}\n{text}");
    // Of 10000: 2500 slim ones. Of 3000 with a tattoo, 1000 have one on the arm.
    has("look\tf\t2500:0;7500:1\t0,1");
    has("paints\t30\t-\t1000:0;2000:1");
    // The only shape for men is for nobody, also in OBody NG.
    assert_eq!(gets(&plan, "Bjorn").0, Value::Null);
    let obody = fs::read_to_string(setup.output("OBody")).unwrap();
    assert!(obody.contains("Slim") && !obody.contains("Tall"), "{obody}");
    // The Thalmor surely have theirs, and High Elves as often as others have one. No scars without a number.
    let paints = |name| gets(&plan, name).2;
    assert_eq!(paints("Elenwen"), ["Pack: Thalmor Mark, made for Thalmor"]);
    let general = "one of Pack: Oak Arm, Pack: Dragon Back, by chance, from General, for 30 of 100";
    assert_eq!(paints("Anna Stone"), [general]);
    let sign = "Pack: Altmer Sign, made for High Elves, for 30 of 100";
    assert_eq!(paints("Celann"), [sign]);
    assert_eq!(paints("Bjorn"), Vec::<String>::new());
    assert!(!text.contains("Scar"), "{text}");
    // Nobody gets more than what the user chose for them.
    let guards = json!({ "factions": ["GuardFaction"] });
    let one =
        json!([{ "name": "Guards", "who": guards, "paints": ["Pack: Oak Arm"], "chance": 5 }]);
    let mut own = rules.clone();
    own["rules"] = one;
    let (_, plan) = setup.plan(&own);
    let theirs = "Pack: Oak Arm, by the rule \"Guards\", for 5 of 100";
    assert_eq!(gets(&plan, "Anna Stone").2, [theirs]);
    let wrong = json!({ "rules": [], "shares": { "men": { "skins": { "light": 101 } } } });
    assert_eq!(setup.run(&wrong).0, 1);
}

#[test]
fn a_rule_can_name_a_type() {
    let setup = setup("a_rule_can_name_a_type");
    let of = |list: &str, names: Value| {
        let rule = json!([{ "name": "All", list: names }]);
        let (_, text) = setup.run(&json!({ "rules": rule }));
        let (_, plan) = setup.plan(&json!({ "rules": rule }));
        (gets(&plan, "Anna Stone"), gets(&plan, "Bjorn"), text)
    };
    let (anna, bjorn, _) = of("presets", json!(["*/slim"]));
    assert_eq!((anna.0, bjorn.0), (json!("Slim"), Value::Null));
    let (anna, bjorn, _) = of("presets", json!(["*women/athletic", "*men"]));
    assert_eq!((anna.0, bjorn.0), (json!("Strong"), json!("Tall")));
    // On all places, or only on one.
    let by = "by the rule \"All\"";
    let (anna, ..) = of("paints", json!(["*/tattoos/dragons"]));
    assert_eq!(anna.2, [format!("Pack: Dragon Back, {by}")]);
    let (anna, ..) = of("paints", json!(["*/tattoos/arms", "*/scars"]));
    let both = format!("one of Pack: Oak Arm, Pack: Scar 1, {by}");
    assert_eq!(anna.2, [both]);
    // What is for others is not meant, and a type that nobody has is said in words.
    let (.., text) = of("paints", json!(["*/tattoos/belly"]));
    let line = "All: there is no tattoo of the type \"Tattoos, Belly\" that fits and is turned on";
    assert!(text.contains(line), "{text}");
}

#[test]
fn the_user_knows_better() {
    let setup = setup("the_user_knows_better");
    let pack = "textures/actors/character/slavetats/pack";
    let types = json!({
        "presets": { "Altmer Beauty": { "for": "" }, "Strong": { "kind": "curvy", "for": "Orcs" } },
        "paints": { "Pack: Dragon Back": { "kind": "scars/back" }, "Pack: Empty": { "kind": "nails" } },
        "files": { format!("{pack}/oak arm.dds"): { "kind": "war-paint/arms" } }
    });
    let shares = json!({ "women": { "paints": { "war-paint": 100 } } });
    let paints = json!([{ "name": "All", "presets": ["*/curvy", "Slim"], "paints": ["*/scars", "*/nails"] }]);
    let (_, plan) = setup.plan(
        &json!({ "rules": [], "everybody": true, "work": false, "shares": shares, "types": types }),
    );
    let (shape, _, tattoos) = gets(&plan, "Anna Stone");
    assert_eq!(shape, "one of Slim, Altmer Beauty");
    assert_eq!(tattoos, ["Pack: Oak Arm, by chance, from General"]);
    let (_, plan) = setup.plan(&json!({ "rules": paints, "types": types }));
    // Strong is only for Orcs now, so nobody gets it by its type.
    let (shape, _, tattoos) = gets(&plan, "Anna Stone");
    assert_eq!(shape, "Slim");
    let all = "one of Pack: Dragon Back, Pack: Scar 1, Pack: Empty, by the rule \"All\"";
    assert_eq!(tattoos, [all]);
    // Creatures stay creatures, whatever their type is.
    let hag = json!({ "presets": { "Hagraven Body": { "kind": "slim" } } });
    let (_, plan) =
        setup.plan(&json!({ "rules": [], "everybody": true, "work": false, "types": hag }));
    assert_eq!(gets(&plan, "Anna Stone").0, "one of Slim, Strong");
    // What does not exist any more changes nothing.
    let old = json!({ "presets": { "Slim": { "kind": "Gone", "for": "Nobody" } } });
    let (_, plan) =
        setup.plan(&json!({ "rules": [], "everybody": true, "work": false, "types": old }));
    assert_eq!(gets(&plan, "Anna Stone").0, "one of Slim, Strong");
}

/// The mod is often the only one that says for whom a paint is, and a kind says it if nothing else does.
#[test]
fn what_is_for_women_stays_with_women() {
    let setup = setup("what_is_for_women");
    let pack = "textures/actors/character/slavetats";
    let (women, men, both) = (
        json!(["female"]),
        json!(["male"]),
        json!(["female", "male"]),
    );
    let for_both = "Ink for CBBE and HIMBO";
    let (pubic, chest) = ("body-hair/pubic", "body-hair/chest-and-belly");
    let all = [
        ("Trimmed 1", "pubic_hair_all", "", &women, "its type", pubic),
        (
            "Trimmed 2",
            "x",
            "Pubic hairstyles CBBE",
            &women,
            "its mod",
            pubic,
        ),
        ("Trimmed 3", "pubic", for_both, &both, "its mod", pubic),
        (
            "Wave",
            "x",
            "Ink 3BA UBE UNP",
            &women,
            "its mod",
            "tattoos/body",
        ),
        (
            "Anchor",
            "x",
            "Ink for HIMBO",
            &men,
            "its mod",
            "tattoos/body",
        ),
        ("Sail", "x", for_both, &both, "its mod", "tattoos/body"),
        ("Womb1", "x", for_both, &women, "its name", "tattoos/belly"),
        ("Chest hair", "x", "", &men, "its name", chest),
        ("Hairy belly", "x", "", &men, "its type", chest),
        ("Armpits", "x", "", &both, "", "body-hair/other"),
        ("Lipstick", "x", "", &women, "its type", "makeup/lips"),
        ("Drop", "x", "", &both, "", "tattoos/body"),
    ];
    let mut mods = String::new();
    let entries = all.iter().map(|(name, folder, of_mod, ..)| {
        setup.write(&format!("{pack}/{folder}/{name}.dds"), b"DDS ");
        if !of_mod.is_empty() {
            mods += &format!("Textures/actors/character/slavetats/{folder}/{name}.dds\t{of_mod}\n");
        }
        json!({ "section": "Mix", "name": name, "area": "Body", "texture": format!("{folder}\\{name}.dds") })
    });
    let entries = Value::from_iter(entries).to_string();
    setup.write(&format!("{pack}/mix.json"), entries.as_bytes());
    setup.write("../mods.txt", mods.as_bytes());
    let run = |args: &[&str]| -> Value {
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
        let file = |name| setup.0.0.join(name);
        program.arg(args[0]).arg(setup.0.data());
        if let ["write", rules] = args {
            fs::write(file("rules.json"), rules).unwrap();
            program.arg(file("plugins.txt")).arg(file("rules.json"));
            program.arg(file("output")).arg("--json");
        }
        let output = program
            .arg("--mods")
            .arg(file("mods.txt"))
            .output()
            .unwrap();
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{output:?}"))
    };
    let found = run(&["choices"]);
    for (name, _, _, sexes, by, kind) in &all {
        let mut paints = found["paints"].as_array().unwrap().iter();
        let one = paints
            .find(|one| one["name"] == format!("Mix: {name}"))
            .unwrap();
        let told = (
            &one["sexes"],
            one["sexes_by"].as_str().unwrap_or(""),
            one["kind"].as_str(),
        );
        assert_eq!(told, (*sexes, *by, Some(*kind)), "{name}");
        // The drawing alone, never on a body.
        assert!(one["texture"].is_string(), "{name}");
    }
    assert_eq!(found["kinds"]["usual"][pubic], "female");

    // Neither by a star, nor by a kind, nor by the numbers, and not if a rule names it either.
    let gets = |rules: &Value| {
        let plan = run(&["write", &rules.to_string()]);
        ["Anna Stone", "Bjorn"].map(|name| gets(&plan, name).2.join("; "))
    };
    let rule = |paints: Value| json!({ "rules": [{ "name": "All", "paints": paints }] });
    for paints in [
        json!(["Mix: *"]),
        json!(["*/body-hair", "*/makeup"]),
        json!(["Mix: Trimmed 1", "Mix: Chest hair"]),
    ] {
        let [woman, man] = gets(&rule(paints));
        assert!(
            woman.contains("Trimmed 1") && !woman.contains("Chest hair"),
            "{woman}"
        );
        assert!(
            man.contains("Chest hair") && !man.contains("Trimmed 1"),
            "{man}"
        );
    }
    let numbers = json!({ "paints": { "body-hair": 100, "makeup": 100 } });
    let mut general = json!({ "rules": [], "everybody": true, "work": false,
        "shares": { "women": numbers, "men": numbers } });
    let [woman, man] = gets(&general);
    assert!(
        woman.contains("Lipstick") && !woman.contains("Hairy"),
        "{woman}"
    );
    assert!(
        man.contains("Hairy") && !man.contains("Lipstick") && !man.contains("Trimmed 1"),
        "{man}"
    );

    // The user knows it better, for one or for all from a file. Another type can mean others too.
    general["types"] = json!({
        "paints": { "Mix: Lipstick": { "sex": "both" }, "Mix: Drop": { "kind": "nails" } },
        "files": { format!("{pack}/pubic_hair_all/trimmed 1.dds"): { "sex": "male" } }
    });
    general["shares"]["men"]["paints"]["nails"] = json!(100);
    let [woman, man] = gets(&general);
    assert!(
        !woman.contains("Trimmed 1") && man.contains("Trimmed 1"),
        "{woman}\n{man}"
    );
    assert!(man.contains("Lipstick") && !man.contains("Drop"), "{man}");
}

#[test]
fn old_people_get_a_shape_if_the_user_wants_it() {
    let setup = setup("old_people_get_a_shape");
    for (old, shape) in [(false, Value::Null), (true, json!("one of Slim, Strong"))] {
        let (_, plan) = setup.plan(&json!({ "rules": [], "everybody": true, "old": old }));
        assert_eq!(gets(&plan, "Hilde").0, shape);
        // OBody NG would give her one by chance, so its file names her in any case.
        let obody = fs::read_to_string(setup.output("OBody")).unwrap();
        let obody: Value = serde_json::from_str(&obody).unwrap();
        let gets = &obody["npcFormID"]["Skyrim.esm"]["000A11"];
        let keeps = &obody["blacklistedNpcsFormID"]["Skyrim.esm"];
        let keeps = keeps.as_array().unwrap().contains(&json!("000A11"));
        assert_eq!((gets.is_array(), keeps), (old, !old), "{obody}");
    }
}

#[test]
fn children_get_nothing_by_themselves_either() {
    let setup = setup("children_get_nothing_by_themselves");
    let all = json!({ "tattoos": 100, "scars": 100 });
    let shares = json!({ "women": { "paints": all }, "men": { "paints": all } });
    let (_, plan) =
        setup.plan(&json!({ "rules": [], "everybody": true, "old": true, "shares": shares }));
    let names = plan["npcs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["name"].as_str().unwrap());
    let mut names: Vec<_> = names.collect();
    names.sort_unstable();
    assert_eq!(names, ["Anna Stone", "Bjorn", "Celann", "Elenwen", "Hilde"]);
    let text = list(&setup);
    for child in ["B01", "B02", "B03", "B04", "B05"] {
        assert!(!text.contains(&format!("npc\t{child}\t")), "{text}");
    }
}

/// What the user says about somebody counts, a rule can be for a tag, and children never have one.
#[test]
fn a_rule_can_be_for_a_tag() {
    let setup = setup("a_rule_can_be_for_a_tag");
    let rule = json!([{ "name": "Cooks", "who": { "tags": ["cook"] }, "presets": ["Slim"] }]);
    let mut rules = json!({ "rules": rule });
    let none = "no rule that fits has one";
    let (code, plan) = setup.plan(&rules);
    assert_eq!((code, &gets(&plan, "Anna Stone").1), (0, &json!(none)));

    rules["people"] = json!({ "tags": { "0xA01~Skyrim.esm": { "work": "cook" }, "0xB01~Skyrim.esm": { "work": "cook" } } });
    let (_, plan) = setup.plan(&rules);
    assert_eq!(gets(&plan, "Anna Stone").0, "Slim");
    assert_eq!(gets(&plan, "Elenwen").1, none);
    let people = plan["npcs"].as_array().unwrap();
    let anna = people.iter().find(|one| one["name"] == "Anna Stone");
    assert_eq!(anna.unwrap()["tags"][0], "cook");
    assert!(!people.iter().any(|one| one["name"] == "Dora"));
    assert!(!list(&setup).contains("npc\tB01\t"));

    // And without the tag it is for nobody, also as an exception.
    rules["rules"][0]["who"] = json!({ "sex": "female" });
    rules["rules"][0]["except"] = json!({ "tags": ["cook"] });
    let (_, plan) = setup.plan(&rules);
    assert_eq!(gets(&plan, "Anna Stone").1, none);
    assert_eq!(gets(&plan, "Elenwen").0, "Slim");
    rules["rules"][0]["who"] = json!({ "tags": ["baker"] });
    let (code, text) = setup.run(&rules);
    assert!(
        code == 1 && text.contains("there is no tag \"baker\""),
        "{text}"
    );
}

/// Ghosts and the like get nothing by chance, and nothing by a rule that does not name them.
#[test]
fn ghosts_stay_as_they_are_unless_a_rule_names_them() {
    let named = |name: &str| [text("FULL", name)];
    let game = race(children(game()), OLD, "ElderRace", false, PERSON);
    let game = npc(game, 0xA11, "Hilde", WOMAN, NORD, &named("Hilde"));
    let game = npc(game, 0xA31, "Shade", WOMAN, NORD, &named("Pale Ghost"));
    let game = npc(game, 0xA32, "TestCarry", WOMAN, NORD, &named("Carry"));
    let game = npc(game, 0xB31, "Small", WOMAN, CHILD, &named("Small Ghost"));
    let setup = Setup::new("ghosts_stay", &[("Skyrim.esm", game.bytes())]);
    let plan = |rules: Value| setup.plan(&rules).1;
    let kept = json!("is not like other people, and keeps theirs unless you choose something");

    let everybody = plan(json!({ "rules": [], "everybody": true, "heights": 5 }));
    assert_ne!(gets(&everybody, "Hilde").0, Value::Null);
    let (shape, by, _) = gets(&everybody, "Pale Ghost");
    assert_eq!((shape, by), (Value::Null, kept.clone()));
    assert!(list(&setup).contains("npc\tA31\t-\n"));
    let notes = everybody["notes"].to_string();
    assert!(notes.contains("1 person is not like others"), "{notes}");

    let rule = |who: Value| {
        plan(
            json!({ "rules": [{ "name": "Own", "who": who, "presets": ["Slim"] }], "people":
            { "tags": { "0xA11~Skyrim.esm": { "work": "cook" }, "0xA31~Skyrim.esm": { "work": "cook" } } } }),
        )
    };
    for (who, [hilde, ghost]) in [
        (json!({ "sex": "female" }), [true, false]),
        (json!({ "tags": ["cook"] }), [true, false]),
        (json!({ "tags": ["ghost"] }), [false, true]),
        (json!({ "npcs": ["Shade"] }), [false, true]),
        // One of each kind has to fit.
        (json!({ "tags": ["smith", "cook", "nord"] }), [true, false]),
        (json!({ "tags": ["ghost", "cook"] }), [false, true]),
        (json!({ "tags": ["ghost", "smith"] }), [false, false]),
    ] {
        let plan = rule(who.clone());
        let found = ["Hilde", "Pale Ghost"].map(|name| gets(&plan, name).0 == "Slim");
        assert_eq!(found, [hilde, ghost], "{who}");
        // A record for a test is nobody, and children are in no list at all.
        let names = plan["npcs"].to_string();
        assert!(!names.contains("Carry") && !names.contains("Small"));
        assert!(!list(&setup).contains("npc\tB31\t"));
    }
}

/// By chance, only those who work hard or fight have scars. A choice of the user still counts.
#[test]
fn scars_are_for_those_whom_they_suit() {
    let setup = setup("scars_are_for_those_whom_they_suit");
    let shares = json!({ "women": { "paints": { "scars": 100 } } });
    let mut rules = json!({ "rules": [], "everybody": true, "shares": shares });
    let has = |rules: &Value| {
        let (_, plan) = setup.plan(rules);
        ["Anna Stone", "Elenwen"].map(|name| {
            let paints = gets(&plan, name).2;
            paints.iter().any(|paint| paint.contains("Scar 1"))
        })
    };
    assert_eq!(has(&rules), [true, false]);
    rules["work"] = json!(false);
    assert_eq!(has(&rules), [true, true]);
    rules["work"] = json!(true);
    let own = json!({ "name": "Own", "who": { "tags": ["thalmor"] }, "paints": ["Pack: Scar 1"] });
    rules["rules"] = json!([own]);
    assert_eq!(has(&rules), [true, true]);
}
