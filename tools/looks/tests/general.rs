//! What people get by themselves: the shares of the page General, and what a mod made for some of them.
mod setup;

use serde_json::{Value, json};
use setup::made_up::link;
use setup::{ELF, PERSON, SLIDER, Setup, WOMAN, children, game, npc, race};
use std::fs;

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

#[test]
fn what_is_made_for_somebody_is_only_for_them() {
    let setup = setup("what_is_made_for_somebody");
    let (_, plan) = setup.plan(&json!({ "rules": [], "everybody": true }));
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
        "All: \"Hagraven Body\" is made for creatures, and 4 of these people are not",
    ] {
        assert!(text.contains(line), "{text}");
    }
    // A choice of the user counts first, and what is off is for nobody.
    let one =
        json!([{ "name": "Elves", "who": { "races": ["HighElfRace"] }, "presets": ["Slim"] }]);
    let (_, plan) = setup.plan(&json!({ "rules": one, "everybody": true }));
    assert_eq!(gets(&plan, "Celann").0, "Slim");
    let off = json!({ "presets": ["Altmer Beauty"] });
    let (_, plan) = setup.plan(&json!({ "rules": [], "everybody": true, "without": off }));
    assert_eq!(gets(&plan, "Celann").0, "one of Slim, Strong");
}

#[test]
fn the_numbers_of_general_are_in_the_list() {
    let setup = setup("the_numbers_of_general");
    let women =
        json!({ "presets": { "Slim": 25 }, "paints": { "Tattoos": 30, "Tattoos/Arms": 10 } });
    let men = json!({ "presets": { "Other": 0 } });
    let rules = json!({ "rules": [], "everybody": true, "shares": { "women": women, "men": men } });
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
    let wrong = json!({ "rules": [], "shares": { "men": { "skins": { "Light": 101 } } } });
    assert_eq!(setup.run(&wrong).0, 1);
}

#[test]
fn old_people_get_a_shape_if_the_user_wants_it() {
    let setup = setup("old_people_get_a_shape");
    for (old, shape) in [(false, Value::Null), (true, json!("one of Slim, Strong"))] {
        let (_, plan) = setup.plan(&json!({ "rules": [], "everybody": true, "old": old }));
        assert_eq!(gets(&plan, "Hilde").0, shape);
        let obody = fs::read_to_string(setup.output("OBody")).unwrap();
        assert_eq!(obody.contains("000A11"), old, "{obody}");
    }
}

#[test]
fn children_get_nothing_by_themselves_either() {
    let setup = setup("children_get_nothing_by_themselves");
    let all = json!({ "Tattoos": 100, "Scars and marks": 100 });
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
