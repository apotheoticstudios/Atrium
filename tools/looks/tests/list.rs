//! Runs the program on made-up packs, and looks into the list that it writes for our engine.
#[path = "setup/cube.rs"]
mod cube;
#[path = "setup/mesh.rs"]
mod mesh;
mod setup;

use mesh::{BODY, Mesh, archive, numbers};
use serde_json::{Value, json};
use setup::made_up::{LIGHT, Made, TRAITS, base, field, link, text};
use setup::{CHILD, ELF, MAN, NORD, PERSON, SLIDER, Setup, WOLF, WOMAN, children, game, npc, race};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const PACK: &str = "Actors\\Character\\Overlays\\Pack";

/// A compiled script with only its texts and calls. 40 letters stand for the name of its file.
fn script(calls: &[(&str, &str, &str)]) -> Vec<u8> {
    let short = |number: usize| u16::try_from(number).unwrap().to_be_bytes();
    let text = |text: &str| [&short(text.len()), text.as_bytes()].concat();
    let mut file = b"\xFA\x57\xC0\xDE\x03\x02\x00\x01\0\0\0\0\0\0\0\0".to_vec();
    file.extend([text(&"a".repeat(40)), text("somebody"), text("")].concat());
    file.extend(short(calls.len() * 3 + 1));
    file.extend(text("self"));
    for (function, name, texture) in calls {
        file.extend([text(function), text(name), text(texture)].concat());
    }
    file.extend([0, 0, 0, 0, 1]);
    for at in (0..calls.len()).map(|at| at * 3 + 1) {
        let value = |kind: u8, number: usize| [&[kind][..], &short(number)].concat();
        file.push(0x17);
        file.extend([value(1, at), value(1, 0), value(1, 0)].concat());
        file.extend([3, 0, 0, 0, 2]);
        file.extend([value(2, at + 1), value(2, at + 2)].concat());
    }
    file
}

/// LZ4 with a copy that overlaps itself, and a block that is not packed.
fn packed(content: &[u8]) -> Vec<u8> {
    let size = |size: usize| u32::try_from(size).unwrap().to_le_bytes();
    let start = content.iter().position(|b| *b == b'a').unwrap() + 1;
    let after = start + 39;
    let end = content.len() - 10;
    // 15 and more go into the next byte.
    let mut block = vec![0xFF, start as u8 - 15];
    block.extend(&content[..start]);
    block.extend([1, 0, 39 - 4 - 15]);
    let plain = end - after;
    block.push(0xF0);
    block.extend(vec![255; (plain - 15) / 255]);
    block.push(((plain - 15) % 255) as u8);
    block.extend(&content[after..end]);
    let mut file = size(content.len()).to_vec();
    file.extend(b"\x04\x22\x4D\x18\x60\x40\x82");
    file.extend([&size(block.len())[..], &block].concat());
    let stored = (10u32 | 1 << 31).to_le_bytes();
    file.extend([&stored[..], &content[end..], &size(0)].concat());
    file
}

impl Setup {
    /// With a list of rules, or with a whole file.
    fn list(&self, rules: Value) -> (i32, String, String) {
        let is_file = rules.is_object();
        let (code, text) = self.run(&if is_file {
            rules
        } else {
            json!({ "rules": rules })
        });
        let file = self.0.0.join("output/SKSE/Plugins/AtriumLooks.txt");
        let list = fs::read_to_string(file).expect(&text);
        (code, text, list)
    }

    fn for_everybody(&self) -> (i32, String, String) {
        let (code, text) = self.run_with("--everybody");
        let file = self.0.0.join("output/SKSE/Plugins/AtriumLooks.txt");
        (code, fs::read_to_string(file).expect(&text), text)
    }

    fn choices(&self) -> Value {
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
        let output = program.arg("choices").arg(self.0.data()).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }

    /// What a page gets for these shapes of women: `figures` for pictures, `figure` to turn one.
    fn shown(&self, what: &str, names: &[&str], weight: Option<u8>) -> Value {
        let asks = names.iter().map(|name| {
            let file = format!("CalienteTools/BodySlide/SliderPresets/{name}.xml");
            json!({ "name": name, "sex": "female", "file": file, "weight": weight })
        });
        self.write(
            "../asks.json",
            Value::from_iter(asks).to_string().as_bytes(),
        );
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
        let data = self.0.data();
        let output = program.args([what.as_ref(), data.as_os_str()]);
        let output = output.arg(data.join("../asks.json")).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }

    fn texture(&self, file: &str) {
        self.write(&format!("textures/{}", file.replace('\\', "/")), b"DDS ");
    }
}

/// The lines of one kind, without the word for it.
fn lines<'a>(list: &'a str, kind: &str) -> Vec<&'a str> {
    let kind = format!("{kind}\t");
    list.lines()
        .filter_map(|line| line.strip_prefix(&kind))
        .collect()
}

/// A body with sliders, a skin, and paints from two scripts and a list.
fn full(test: &str) -> Setup {
    full_with(test, children(game()))
}

fn full_with(test: &str, game: Made) -> Setup {
    let game =
        game.list(0xC02, "Women", &[0xA01, 0xA03])
            .from(0xC04, "SomeWoman", NORD, 0xC02, TRAITS);
    let game = npc(game, 0xA04, "Wolf", WOMAN, WOLF, &[]);
    let other = Made::new(LIGHT, &["Skyrim.esm"]);
    let other = npc(other, 0x0100_0812, "Gerda", WOMAN, NORD, &[]);
    let empty = Made::new(LIGHT, &["Skyrim.esm"]);
    let setup = Setup::new(
        test,
        &[
            ("Skyrim.esm", game.bytes()),
            ("Gerda.esp", other.bytes()),
            ("Empty.esp", empty.bytes()),
        ],
    );
    let osp = r#"<SliderSetInfo version="1"><SliderSet name="CBBE Body">
        <OutputPath>meshes\actors\character\character assets</OutputPath>
        <OutputFile GenWeights="true">femalebody</OutputFile>
        <Slider name="Ankles" invert="false" small="100" big="0"/>
        <Slider name="Arms" invert="true" small="100" big="100"/>
        <Slider name="Waist" invert="false" small="0" big="0"/>
        <Slider name="Hide" invert="false" small="0" big="0" zap="true"/>
        <Slider name="Cut" invert="false" small="0" big="0" clamp="true"/>
        </SliderSet></SliderSetInfo>"#;
    setup.write(
        "CalienteTools/BodySlide/SliderSets/CBBE.osp",
        osp.as_bytes(),
    );
    let presets = r#"<SliderPresets><Preset name="Slim" set="CBBE Body">
        <SetSlider name="Ankles" size="small" value="100"/>
        <SetSlider name="Ankles" size="big" value="50"/>
        <SetSlider name="Arms" size="both" value="75"/>
        <SetSlider name="Waist" size="big" value="-20"/>
        <SetSlider name="Hide" size="big" value="100"/>
        <SetSlider name="Cut" size="big" value="100"/>
        <SetSlider name="Unknown" size="small" value="12.5"/>
        <SetSlider name="Same" size="small" value="0"/>
        </Preset><Preset name="Other" set="CBBE Body">
        <SetSlider name="Ankles" size="big" value="20"/></Preset>
        <Preset name="Slim" set="CBBE Body">
        <SetSlider name="Waist" size="big" value="77"/></Preset></SliderPresets>"#;
    setup.write(
        "CalienteTools/BodySlide/SliderPresets/a.xml",
        presets.as_bytes(),
    );

    let skin = "OSkin\\Fair\\Data\\textures\\actors\\character\\female";
    setup.texture(&format!("{skin}\\femalehead_msn.dds"));
    setup.texture("OSkin\\Fair\\nordfemale\\femalehead_msn.dds");
    setup.write("textures/OSkin/Fair/read me.txt", b"");

    let paint = |function, name, file: &str| (function, name, format!("{PACK}\\{file}.dds"));
    let calls = [
        paint("AddBodyPaint", "Leaf", "leaf"),
        paint("AddHandPaintEx", "Leaf", "leaf_hands"),
        paint("AddFacePaint", "Line", "line"),
        // Only one for each part of the body.
        paint("AddBodyPaint", "Leaf", "line"),
        // Only for the face of the player, in another way.
        paint("AddWarpaint", "War", "leaf"),
        paint("AddBodyPaint", "Not there", "missing"),
        paint("AddBodyPaint", "Kids star", "leaf"),
        paint("AddBodyPaint", "Star", "child\\star"),
    ];
    let calls: Vec<_> = calls.iter().map(|(f, n, t)| (*f, *n, &**t)).collect();
    setup.write("Scripts/Pack.pex", &script(&calls));
    for file in ["leaf", "leaf_hands", "line", "child\\star"] {
        setup.texture(&format!("{PACK}\\{file}.dds"));
    }

    let feet = ("addfeetpaint", "Moss", "textures/Moss/feet.dds");
    // The loose script counts and not this one.
    let old = ("AddBodyPaint", "Old", "Moss\\feet.dds");
    let named =
        |file: &str, content: Vec<u8>| [&[file.len() as u8], file.as_bytes(), &content].concat();
    let files = [
        ("scripts\\moss.pex", packed(&script(&[feet]))),
        ("scripts\\pack.pex", packed(&script(&[old]))),
        ("textures\\moss\\feet.dds", b"DDS ".to_vec()),
    ];
    let files = files.map(|(name, content)| (name, named(name, content)));
    setup.write("Moss.bsa", &archive(0x107, &files));
    let stone = ("AddBodyPaint", "Stone", "Moss\\feet.dds");
    let files = [("scripts\\stone.pex", script(&[stone]))];
    setup.write("Stone.bsa", &archive(3, &files));

    let tattoos = json!([
        { "section": "Sea", "name": "Wave", "area": "Body", "texture": "sea\\wave.dds" },
        { "section": "Sea", "name": "Nowhere", "area": "Tail", "texture": "sea\\wave.dds" },
        { "section": "Sea", "area": "Body", "texture": "sea\\wave.dds" }
    ]);
    let folder = "textures/actors/character/slavetats";
    setup.write(
        &format!("{folder}/sea.json"),
        tattoos.to_string().as_bytes(),
    );
    setup.write(&format!("{folder}/damaged.json"), b"[{");
    setup.write(&format!("{folder}/sea/wave.dds"), b"DDS ");
    setup.write("SKSE/Plugins/AtriumLooks.dll", b"");
    setup.write("SKSE/Plugins/skee64.dll", b"");
    setup
}

#[test]
fn children_are_never_in_the_list() {
    let setup = full("children_are_never_in_the_list");
    let looks = json!({ "presets": ["*"], "skins": ["*"], "paints": ["*"] });
    let rule = |who: Value| {
        let mut rule = looks.clone();
        rule["name"] = json!("On purpose");
        rule["who"] = who;
        json!([rule])
    };
    let names = ["Dora", "Erik", "TownKid", "LittleAnna", "0xB05~Skyrim.esm"];
    for (rules, with_look) in [
        (json!([]), false),
        (rule(json!({})), true),
        (rule(json!({ "npcs": names })), false),
        (
            rule(json!({ "races": ["NordRaceChild", "KidRace"] })),
            false,
        ),
    ] {
        let (code, text, list) = setup.list(rules);
        assert_eq!(code, 0, "{text}");
        // The engine knows nobody else, so it can do nothing to them.
        let npcs = lines(&list, "npc").into_iter();
        let (ids, given): (Vec<_>, Vec<_>) = npcs.map(|npc| npc.split_once('\t').unwrap()).unzip();
        assert_eq!(ids, ["A01", "A02", "A03", "C04", "812"], "{list}");
        assert!(
            given.iter().all(|look| (*look != "-") == with_look),
            "{list}"
        );
        assert_eq!(lines(&list, "end"), ["5"]);
    }
}

/// All that a rule can name, and nothing for children. A page can show it.
/// So that its mesh in the game is known as that of CBBE. Returns the folder of the mesh.
fn install_cbbe(setup: &Setup) -> &'static str {
    let osp = r#"<SliderSetInfo version="1"><SliderSet name="CBBE Body">
        <DataFolder>CBBE</DataFolder><SourceFile>body.nif</SourceFile>
        <OutputPath>meshes\actors\character\character assets</OutputPath>
        <OutputFile GenWeights="true">femalebody</OutputFile></SliderSet></SliderSetInfo>"#;
    setup.write(
        "CalienteTools/BodySlide/SliderSets/CBBE.osp",
        osp.as_bytes(),
    );
    let source = "CalienteTools/BodySlide/ShapeData/CBBE/body.nif";
    setup.write(source, &BODY.bytes());
    let folder = "meshes/actors/character/character assets";
    for weight in [0, 1] {
        setup.write(&format!("{folder}/femalebody_{weight}.nif"), &BODY.bytes());
    }
    folder
}

/// By how much room it takes, compared with the body as it was built.
#[test]
fn a_shape_says_how_much_larger_it_is() {
    let setup = full("a_shape_says_how_much");
    let folder = install_cbbe(&setup);
    let cube = cube::cube();
    let body = Mesh {
        surface: &cube,
        ..BODY
    };
    setup.write(&format!("{folder}/femalebody_1.nif"), &body.bytes());
    let tri = format!("{folder}/femalebody.tri");
    setup.write(&tri, &cube::wider(BODY.shape));
    let preset = |name: &str, set: &str, sliders: &str| {
        let text = format!(
            "<SliderPresets><Preset name=\"{name}\" set=\"{set}\">{sliders}</Preset></SliderPresets>"
        );
        let file = format!("CalienteTools/BodySlide/SliderPresets/{name}.xml");
        setup.write(&file, text.as_bytes());
    };
    let slider = |name: &str, size: &str, value: i32| {
        format!("<SetSlider name=\"{name}\" size=\"{size}\" value=\"{value}\"/>")
    };
    let both = |name, value| slider(name, "both", value);
    preset("Wider", "CBBE Body", &both("wide", 50));
    let ends = [slider("Wide", "small", -10), slider("Wide", "big", -30)];
    preset("Narrow", "CBBE Body", &ends.concat());
    preset("Same", "CBBE Body", "");
    preset(
        "Partly",
        "CBBE Body",
        &[both("Wide", 10), both("Elbow", 90)].concat(),
    );
    preset("Elbow", "CBBE Body", &both("Elbow", 90));
    preset("Unlike", "UNP Body", &both("Wide", 50));
    let ours = ["Wider", "Narrow", "Same", "Partly", "Elbow", "Unlike"];
    let sizes = || -> Vec<(String, Option<i64>)> {
        let found = setup.choices();
        let all = found["presets"].as_array().unwrap().iter();
        let of = |one: &Value| Some((one["name"].as_str()?.to_owned(), one["size"].as_i64()));
        let all: Vec<_> = all.filter_map(of).collect();
        let find = |name: &str| all.iter().find(|(known, _)| known == name).unwrap().clone();
        ours.map(find).to_vec()
    };
    let named = |sizes: [Option<i64>; 6]| -> Vec<(String, Option<i64>)> {
        ours.iter()
            .map(|name| name.to_string())
            .zip(sizes)
            .collect()
    };
    // Its sides have 5 of 6 parts of what a whole cube has.
    let expected = [Some(30), Some(-12), Some(0), Some(6), None, None];
    assert_eq!(sizes(), named(expected));

    // No figure can be made of a few boxes, so a page draws a plain dummy from the outlines of the trunk, a leg and an
    // arm. A cube has no limbs.
    let weighing = |name: &str, weight| {
        let both = ["figures", "figure"];
        let [pictures, models] = both.map(|what| setup.shown(what, &[name], weight));
        assert_eq!(pictures, models);
        assert_eq!(pictures[0]["picture"], Value::Null);
        pictures[0]["form"].clone()
    };
    let form = |name: &str| weighing(name, None);
    assert_eq!(form("Wider"), Value::Null);
    let limbs = cube::body();
    let body = Mesh {
        surface: &limbs,
        ..BODY
    };
    setup.write(&format!("{folder}/femalebody_1.nif"), &body.bytes());
    let [same, wider] = ["Same", "Wider"].map(form);
    assert_eq!(
        [0, 1, 2].map(|part| same[part].as_array().unwrap().len()),
        [19, 20, 15]
    );
    // How high it is, its middle, and how far it goes to the right.
    let of = |form: &Value, ring: usize| [0, 1, 2, 3].map(|at| form[0][ring][at].as_i64().unwrap());
    assert_eq!(
        [0, 18].map(|ring| of(&same, ring)),
        [[975, 0, 0, 50], [525, 0, 0, 50]]
    );
    assert_eq!(
        [0, 18].map(|ring| of(&wider, ring)),
        [[975, 0, 0, 51], [525, 0, 0, 74]]
    );
    assert_eq!([&same[1], &same[2]], [&wider[1], &wider[2]]);
    // Nothing in it is for this body.
    assert_eq!(form("Elbow"), Value::Null);
    assert_eq!(form("Gone"), Value::Null);
    let plain = sizes();

    // Without a weight it is somebody heavy. The others are between the two meshes of the body, with their own share
    // of each slider.
    let slim = cube::body_of(0.8);
    let slim = Mesh {
        surface: &slim,
        ..BODY
    };
    setup.write(&format!("{folder}/femalebody_0.nif"), &slim.bytes());
    for (weight, upper, lower) in [
        (None, 49, 35),
        (Some(100), 49, 35),
        (Some(50), 44, 35),
        (Some(0), 40, 35),
    ] {
        let narrow = weighing("Narrow", weight);
        let wide = [0, 18].map(|ring| of(&narrow, ring)[3]);
        assert_eq!(wide, [upper, lower], "{weight:?}");
    }
    // A shape that is in the installed body already does not come on top.
    let built = cube::body_of(1.5);
    let built = Mesh {
        surface: &built,
        ..BODY
    };
    setup.write(&format!("{folder}/femalebody_1.nif"), &built.bytes());
    assert_ne!(form("Wider"), wider);
    assert_ne!(sizes(), plain);
    let start = "CalienteTools/BodySlide/ShapeData/CBBE/body.nif";
    setup.write(start, &body.bytes());
    assert_eq!([form("Same"), form("Wider")], [same, wider]);
    assert_eq!(sizes(), plain);

    setup.write(&tri, &cube::wider(BODY.shape)[..60]);
    assert_eq!(sizes(), named([None; 6]));
    setup.write(&tri, &cube::wider(BODY.shape));
    let mut far = cube.clone();
    *far.last_mut().unwrap() = 1;
    let mut elsewhere = cube.clone();
    elsewhere[17] = 0;
    for damaged in [&cube[..200], &far, &elsewhere] {
        let body = Mesh {
            surface: damaged,
            ..BODY
        };
        setup.write(&format!("{folder}/femalebody_1.nif"), &body.bytes());
        assert_eq!(sizes(), named([None; 6]));
    }
}

/// The game adds each shape to the body as it is built.
#[test]
fn a_body_with_a_shape_in_it_must_be_built_again() {
    let setup = full("a_body_with_a_shape_in_it");
    let remove = |file: &str| fs::remove_file(setup.0.data().join(file)).unwrap();
    remove("SKSE/Plugins/OBody.dll");
    let folder = install_cbbe(&setup);
    let sliders = |wide: &str| {
        let osp = format!(
            r#"<SliderSetInfo version="1"><SliderSet name="CBBE Body">
            <DataFolder>CBBE</DataFolder><SourceFile>body.nif</SourceFile>
            <OutputPath>meshes\actors\character\character assets</OutputPath>
            <OutputFile GenWeights="true">femalebody</OutputFile>
            <Slider name="Wide" {wide}/></SliderSet></SliderSetInfo>"#
        );
        let file = "CalienteTools/BodySlide/SliderSets/CBBE.osp";
        setup.write(file, osp.as_bytes());
    };
    let mesh = |file: &str, surface: &[u8]| {
        let mesh = Mesh { surface, ..BODY };
        setup.write(file, &mesh.bytes());
    };
    let start = "CalienteTools/BodySlide/ShapeData/CBBE/body.nif";
    let built = format!("{folder}/femalebody_1.nif");
    mesh(start, &cube::cube());
    setup.write(
        &format!("{folder}/femalebody.tri"),
        &cube::wider(BODY.shape),
    );
    let rule = |look: &str, name: &str| json!({ "rules": [{ "name": "All", "who": { "sex": "female" }, look: [name] }] });
    let has_shape = |rules: &Value| {
        let plan = setup.plan(rules).1;
        let mut all = plan["problems"].as_array().unwrap().iter();
        let line = "Women: the body has a shape in it already";
        let problem = all.find(|one| one["lines"].to_string().contains(line));
        problem.is_some_and(|one| one["open"]["kind"] == "outfits")
    };
    let shapes = rule("presets", "Slim");

    // How much of it is there without a preset, how much of it was built, and whether that is a shape.
    for (usual, wide, expected) in [
        (r#"small="0" big="0""#, 0., false),
        (r#"small="0" big="0""#, 0.8, true),
        (r#"small="0" big="80""#, 0.8, false),
        (r#"small="0" big="80""#, 0., true),
        (r#"invert="true" small="0" big="20""#, 0.8, false),
        (r#"invert="true" small="0" big="100""#, 0.8, true),
    ] {
        sliders(usual);
        mesh(&built, &cube::built(wide));
        assert_eq!(has_shape(&shapes), expected, "{usual} {wide}");
    }
    sliders(r#"small="0" big="0""#);
    // Nobody gets a shape, so it is the one for all.
    assert!(!has_shape(&rule("skins", "Fair")));
    // The body without a shape can have a slider that is moved.
    let zero = r#"<SliderPresets><Preset name="Zeroed Sliders" set="CBBE Body">
        <SetSlider name="Wide" size="big" value="80"/></Preset></SliderPresets>"#;
    let file = "CalienteTools/BodySlide/SliderPresets/zero.xml";
    setup.write(file, zero.as_bytes());
    assert!(!has_shape(&shapes));
    remove(file);
    assert!(has_shape(&shapes));
    // That of another body, or none at all, says nothing.
    mesh(start, &[]);
    assert!(!has_shape(&shapes));
    remove(start);
    assert!(!has_shape(&shapes));
}

#[test]
fn the_choices_are_what_rules_can_name() {
    let setup = full("the_choices");
    for (file, set, name) in [
        ("x", "Himbo Body", "Slim"),
        ("y", "UNP Body", "Lean"),
        ("z", "CBBE Body", "Child"),
        // Each of these two is only in one of the two lists of such words.
        ("w", "CBBE Body", "Little"),
    ] {
        let text = format!(
            "<SliderPresets><Preset name=\"{name}\" set=\"{set}\">{SLIDER}</Preset></SliderPresets>"
        );
        let file = format!("CalienteTools/BodySlide/SliderPresets/{file}.xml");
        setup.write(&file, text.as_bytes());
    }
    setup.texture("OSkin\\Softkids\\femalebody_1.dds");
    setup.texture("OSkin\\Oak\\malebody_1.dds");
    setup.texture("OSkin\\UNP Skin\\femalebody_1.dds");
    setup.texture("OSkin\\Rough\\female\\femalehead_msn.dds");
    let mix = json!({ "skinMixes": { "Mix": { "base": "Rough", "headNormal": "Fair" } } });
    let file = "SKSE/Plugins/OSkin/oskin_includes/some.json";
    setup.write(file, mix.to_string().as_bytes());
    let more = json!([
        { "section": "Sea", "name": "Naked truth", "area": "Body", "texture": "sea\\wave.dds" }
    ]);
    let file = "textures/actors/character/slavetats/more.json";
    setup.write(file, more.to_string().as_bytes());
    let folder = install_cbbe(&setup);
    let choices = || setup.choices();
    let found = choices();
    let preset = |name, sex, fits, file| {
        let file = format!("CalienteTools/BodySlide/SliderPresets/{file}.xml");
        let kind = match name {
            "Lean" | "Slim" => "slim/slender",
            "Strong" => "athletic/muscular",
            _ => "other",
        };
        let mut preset =
            json!({ "name": name, "sex": sex, "fits": fits, "kind": kind, "file": file });
        if kind != "other" {
            preset["by"] = json!(["its name"]);
        }
        preset
    };
    let expected = [
        preset("Lean", "female", false, "y"),
        preset("Other", "female", true, "a"),
        preset("Slim", "female", true, "a"),
        preset("Slim", "male", true, "x"),
        preset("Strong", "female", true, "b"),
        preset("Tall", "male", true, "c"),
    ];
    assert_eq!(found["presets"], json!(expected));
    let skin = |name, sexes, fits| {
        let of = match name {
            "Fair" => "Data/textures/actors/character/female/femalehead_msn",
            "Rough" => "female/femalehead_msn",
            "Oak" => "malebody_1",
            _ => "femalebody_1",
        };
        let file = format!("textures/oskin/{name}/{of}.dds").to_lowercase();
        json!({ "name": name, "sexes": sexes, "fits": fits, "kind": "other", "file": file })
    };
    let expected = [
        skin("Fair", json!(["female"]), true),
        skin("Oak", json!(["male"]), true),
        skin("Rough", json!(["female"]), true),
        skin("UNP Skin", json!(["female"]), false),
    ];
    let mut expected = expected.to_vec();
    // From two mods.
    expected.push(json!({ "name": "Mix", "sexes": ["female"], "fits": true, "kind": "other" }));
    assert_eq!(found["skins"], json!(expected));
    let paints = found["paints"].as_array().unwrap();
    // From its own file, or from an archive.
    let leaf = format!(
        "textures/{}/leaf.dds",
        PACK.to_lowercase().replace('\\', "/")
    );
    let leaf = json!({
        "name": "Leaf", "sexes": ["female", "male"], "fits": true, "places": ["body", "hands"], "file": leaf,
        "texture": leaf.to_string().replace('/', "\\"), "kind": "tattoos/body/plants",
        "by": ["its place in RaceMenu", "its name"]
    });
    let moss = json!({
        "name": "Moss", "sexes": ["female", "male"], "fits": true, "places": ["feet"], "file": "Moss.bsa",
        "texture": "textures\\moss\\feet.dds", "kind": "tattoos/feet",
        "by": ["its place in RaceMenu"]
    });
    assert!(
        paints.contains(&leaf) && paints.contains(&moss),
        "{paints:?}"
    );
    let names: Vec<_> = paints
        .iter()
        .map(|paint| paint["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"Sea: Wave"), "{names:?}");
    // What is private is shown too, as the drawing alone.
    let naked = paints
        .iter()
        .find(|paint| paint["name"] == "Sea: Naked truth");
    assert_eq!(naked.unwrap()["kind"], "private");
    assert!(naked.unwrap()["texture"].is_string(), "{paints:?}");

    // Each name does something in a rule.
    let all = |what: &str| -> Vec<Value> {
        let all = found[what].as_array().unwrap().iter();
        all.map(|one| one["name"].clone()).collect()
    };
    let rule = json!({
        "name": "All", "presets": all("presets"), "skins": all("skins"), "paints": all("paints")
    });
    let (_, text, _) = setup.list(json!([rule]));
    assert!(!text.contains("Not there"), "{text}");

    // The body of the game keeps its shape.
    let men =
        ["malebody_0", "malebody_1"].map(|n| format!("{}\\{n}.nif", folder.replace('/', "\\")));
    let men = men.each_ref().map(|name| (name.as_str(), Vec::new()));
    setup.write("Skyrim - Meshes0.bsa", &archive(3, &men));
    let presets = choices()["presets"].clone();
    let fits = presets
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["fits"] == true);
    let fits: Vec<_> = fits.map(|preset| &preset["sex"]).collect();
    assert_eq!(fits, ["female"; 3]);
}

/// `engine/tests/core.cpp` reads the same file. After a change on purpose, run this test with
/// `ATRIUM_NEW_SAMPLE=1` to write it anew, and look at the difference.
#[test]
fn the_list_is_as_the_engine_reads_it() {
    let setup = full("the_list_is_as_the_engine_reads_it");
    let rules = json!([
        { "name": "Guards", "who": { "factions": ["GuardFaction"] }, "paints": ["leaf"] },
        { "name": "Men", "who": { "sex": "male" }, "presets": ["Tall"] },
        { "name": "Gerda", "who": { "plugins": ["Gerda.esp"] }, "skins": ["fair"] },
        {
            "name": "Women", "who": { "sex": "female" }, "presets": ["S*"],
            "paints": ["Moss", "Sea: Wave", "Line"], "chance": 30, "color": "#7A1F1F"
        },
    ]);
    let rules = json!({ "rules": rules, "player": "Strong", "heights": true });
    let (code, text, list) = setup.list(rules);
    assert_eq!(code, 0, "{text}");
    let line = "Women: a shape for 4 people, a skin for 0, a tattoo for 2";
    assert!(text.contains(line), "{text}");
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/engine/tests/sample.txt");
    if std::env::var_os("ATRIUM_NEW_SAMPLE").is_some() {
        fs::write(file, &list).unwrap();
    }
    assert_eq!(list, fs::read_to_string(file).unwrap());
}

/// Only the shape, only if the user names one, and never for a race of children.
#[test]
fn the_player_can_have_a_shape() {
    let setup = full("the_player_can_have_a_shape");
    let (_, text, list) = setup.list(json!([{ "name": "All", "presets": ["Slim"] }]));
    assert!(
        !list.contains("player") && !list.contains("race\t"),
        "{list}"
    );
    assert!(!text.contains("player"), "{text}");

    for (preset, line) in [("Strong", "f\t0"), ("Tall", "m\t0")] {
        let (code, text, list) = setup.list(json!({ "rules": [], "player": preset }));
        assert_eq!(code, 0, "{text}");
        assert_eq!(lines(&list, "player"), [line]);
        assert_eq!(lines(&list, "shape"), [preset]);
        // Of adults who are people. No NPC gets anything by it.
        assert_eq!(lines(&list, "race"), ["901", "902"]);
        assert!(lines(&list, "npc").iter().all(|npc| npc.ends_with("\t-")));
        assert_eq!(lines(&list, "end"), ["7"]);
        assert!(
            text.contains("Choose the shape of your character in the menu"),
            "{text}"
        );
    }
    // Beside presets for women.
    let women = json!([{ "name": "W", "who": { "sex": "female" }, "presets": ["Slim"] }]);
    let (_, _, list) = setup.list(json!({ "rules": women, "player": "Tall" }));
    assert_eq!(lines(&list, "shape"), ["Slim", "Tall"]);
    assert_eq!(lines(&list, "player"), ["m\t1"]);

    let player = || setup.list(json!({ "rules": [], "player": "Strong" }));
    let remove = |dll: &str| {
        let dll = setup.0.data().join("SKSE/Plugins").join(dll);
        fs::remove_file(dll).unwrap();
    };
    remove("OBody.dll");
    let (code, text, _) = player();
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("Your character gets the shape \"Strong\", if you play a woman\n"),
        "{text}"
    );
    remove("AtriumLooks.dll");
    let (code, text, _) = player();
    assert_eq!(code, 2, "{text}");
    let missing = "Atrium looks, for the shape of your character";
    assert!(text.contains(missing), "{text}");

    let (code, text, list) = setup.list(json!({ "rules": [], "player": "Gone" }));
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("Your character: there is no shape \"Gone\""));
    assert!(!text.contains("gets the shape"), "{text}");
    assert!(
        !list.contains("player") && !list.contains("race\t"),
        "{list}"
    );
    for childish in ["Little", "Kids Body"] {
        let (code, text) = setup.run(&json!({ "rules": [], "player": childish }));
        assert_eq!(code, 1, "{text}");
        assert!(text.contains("as if it were for children"), "{text}");
    }
}

/// Who chooses it wants this one, and not all that start like it.
#[test]
fn a_shape_can_have_a_star_at_its_end() {
    let setup = full("a_shape_can_have_a_star");
    let text = r#"<SliderPresets><Preset name="Sli*" set="CBBE Body">
        <SetSlider name="Waist" size="both" value="50"/></Preset></SliderPresets>"#;
    let file = "CalienteTools/BodySlide/SliderPresets/star.xml";
    setup.write(file, text.as_bytes());
    for (name, expected) in [("Sli*", &["Sli*"][..]), ("Sl*", &["Sli*", "Slim"])] {
        let (_, _, list) = setup.list(json!([{ "name": "All", "presets": [name] }]));
        let mut shapes = lines(&list, "shape");
        shapes.sort_unstable();
        assert_eq!(shapes, expected);
    }
}

/// The window shows one shape for each name, and the game has to get that one.
#[test]
fn of_two_shapes_with_one_name_the_one_for_this_body_counts() {
    let setup = full("of_two_shapes_with_one_name");
    install_cbbe(&setup);
    let sliders = || {
        let (_, _, list) = setup.list(json!([{ "name": "All", "presets": ["Slim"] }]));
        assert_eq!(lines(&list, "shape"), ["Slim"]);
        lines(&list, "slider").join(" ")
    };
    let before = sliders();
    let text = r#"<SliderPresets><Preset name="Slim" set="UNP Body">
        <SetSlider name="Waist" size="both" value="50"/></Preset></SliderPresets>"#;
    // Before the file with the other one, by its name.
    let file = "CalienteTools/BodySlide/SliderPresets/00.xml";
    setup.write(file, text.as_bytes());
    assert_eq!(sliders(), before);
    let found = setup.choices();
    let all = found["presets"].as_array().unwrap().iter();
    let women = all.filter(|one| one["name"] == "Slim" && one["sex"] == "female");
    let fits: Vec<_> = women.map(|one| &one["fits"]).collect();
    assert_eq!(fits, [true]);
}

#[test]
fn a_shape_is_the_preset_without_the_usual_values() {
    let setup = full("a_shape_is_the_preset");
    let (_, _, list) = setup.list(json!([{ "name": "All", "presets": ["Slim"] }]));
    let sliders = [
        "Arms\t0.250\t0.250",
        "Waist\t0.000\t-0.200",
        "Unknown\t0.125\t0.000",
    ];
    assert_eq!(lines(&list, "slider"), sliders);
    // The body itself uses this one for the weight, so it goes by the real weight in the game.
    assert_eq!(lines(&list, "steady"), ["Ankles\t0.000\t0.500"]);
    // What a preset does not name stays as it was built.
    let (_, _, list) = setup.list(json!([{ "name": "All", "presets": ["Other"] }]));
    assert_eq!(lines(&list, "steady"), ["Ankles\t0.000\t0.200"]);
}

#[test]
fn the_first_rule_with_a_shape_counts() {
    let setup = full("the_first_rule_with_a_shape_counts");
    let wide = r#"<SliderPresets><Preset name="Wide" set="HIMBO Body"><SetSlider name="Belly" size="big" value="0"/></Preset></SliderPresets>"#;
    setup.write(
        "CalienteTools/BodySlide/SliderPresets/wide.xml",
        wide.as_bytes(),
    );
    let (code, text, list) = setup.list(json!([
        { "name": "Anna", "who": { "npcs": ["Anna"] }, "presets": ["Slim"] },
        { "name": "Women", "who": { "sex": "female" }, "presets": ["Strong"], "skins": ["Rough"] },
        { "name": "All", "presets": ["Other", "Wide", "Tall"], "skins": ["Fair"] },
    ]));
    assert_eq!(code, 0, "{text}");
    assert_eq!(lines(&list, "shape"), ["Slim", "Wide", "Tall", "Strong"]);
    assert_eq!(lines(&list, "skin"), ["Rough"]);
    assert_eq!(lines(&list, "look"), ["f\t0\t0", "m\t1,2\t-", "f\t3\t0"]);
    // Many with one shape are not all the same. Anna gets exactly hers.
    assert_eq!(lines(&list, "vary"), ["15", "15"]);
    assert!(list.contains("look\tf\t0\t0\nlook\t"), "{list}");
}

/// The look of an NPC in the list, with names instead of numbers: sex, shapes, skins.
fn look_of(list: &str, id: &str) -> (String, Vec<String>, Vec<String>) {
    let npc = format!("{id}\t");
    let mut npcs = lines(list, "npc").into_iter();
    let number = npcs.find_map(|line| line.strip_prefix(&npc)).unwrap();
    let look = lines(list, "look")[number.parse::<usize>().unwrap()];
    let parts: Vec<_> = look.split('\t').collect();
    let names = |kind, numbers: &str| {
        let numbers = numbers.split(',').filter(|n| *n != "-");
        let names = numbers.map(|n| lines(list, kind)[n.parse::<usize>().unwrap()].to_owned());
        names.collect()
    };
    (
        parts[0].to_owned(),
        names("shape", parts[1]),
        names("skin", parts[2]),
    )
}

#[test]
fn without_rules_everybody_gets_what_fits() {
    let setup = full("without_rules");
    setup.texture("OSkin\\Hard\\male\\malebody_1.dds");
    setup.texture("OSkin\\Kid skin\\female\\femalebody_1.dds");
    let (code, list, text) = setup.for_everybody();
    assert_eq!(code, 0, "{text}");
    let texts = |all: &[&str]| all.iter().map(ToString::to_string).collect::<Vec<_>>();
    let woman = texts(&["Slim", "Other", "Strong"]);
    for id in ["A01", "A03", "C04", "812"] {
        let look = ("f".to_owned(), woman.clone(), texts(&["Fair", "Rough"]));
        assert_eq!(look_of(&list, id), look, "{list}");
    }
    let man = ("m".to_owned(), texts(&["Tall"]), texts(&["Hard"]));
    assert_eq!(look_of(&list, "A02"), man);
    // Only on request.
    assert!(lines(&list, "paints").is_empty(), "{list}");
    assert!(
        text.contains("Women: a shape for 4 people, a skin for 4"),
        "{text}"
    );
    assert!(
        text.contains("Men: a shape for 1 person, a skin for 1"),
        "{text}"
    );
    // Without a rule a file is needed.
    let (code, text) = setup.run_with("nowhere.json");
    assert_eq!(code, 1, "{text}");
}

#[test]
fn the_body_of_the_game_keeps_its_shape() {
    let setup = full("the_body_of_the_game");
    let body = "meshes\\actors\\character\\character assets\\";
    let names = ["femalebody_0", "femalebody_1", "malebody_0"].map(|n| format!("{body}{n}.nif"));
    let files = names.each_ref().map(|name| (name.as_str(), Vec::new()));
    setup.write("Skyrim - Meshes0.bsa", &archive(3, &files));
    let (_, list, _) = setup.for_everybody();
    assert!(look_of(&list, "A01").1.is_empty(), "{list}");
    // One of the two is not known, so nothing is said about men.
    assert_eq!(look_of(&list, "A02").1, ["Tall"], "{list}");
    let rules = json!([{ "name": "All", "presets": ["Slim", "Tall"] }]);
    let (code, text, _) = setup.list(rules);
    assert_eq!(code, 2, "{text}");
    let why = "nobody gets it:\n  A body from a mod for women. The one of the game cannot change its shape\n";
    assert!(text.ends_with(why), "{text}");
    // One for women with the name of one for men does not matter if only men get any.
    let twin = format!(
        "<SliderPresets><Preset name=\"Tall\" set=\"CBBE Body\">{SLIDER}</Preset></SliderPresets>"
    );
    setup.write(
        "CalienteTools/BodySlide/SliderPresets/x.xml",
        twin.as_bytes(),
    );
    let (code, text, _) = setup.list(json!([{ "name": "All", "presets": ["*men"] }]));
    assert_eq!(code, 0, "{text}");
    let men = json!({ "name": "All", "who": { "sex": "male" }, "presets": ["Tall"] });
    let (code, text, _) = setup.list(json!([men]));
    assert_eq!(code, 0, "{text}");
    let (code, _, text) = setup.for_everybody();
    assert_eq!(code, 0, "{text}");
}

/// Its files for BodySlide are not read before that.
#[test]
fn a_body_that_is_not_deployed_yet_is_not_called_hopeless() {
    let setup = full("a_body_that_is_not_deployed");
    setup.write("SKSE/Plugins/AtriumLooks.dll", b"");
    let library = setup.0.0.join("library");
    fs::create_dir(&library).unwrap();
    let sets = "CalienteTools/BodySlide/SliderSets";
    fs::remove_dir_all(setup.0.data().join(sets)).unwrap();
    let mesh = Mesh { morphs: "", ..BODY };
    let mut over = String::new();
    let mut waits = |file: &str, bytes: &[u8]| {
        let place = library.join(over.lines().count().to_string());
        fs::write(&place, bytes).unwrap();
        over += &format!("{file}\t{}\n", place.display());
        fs::write(setup.0.0.join("over.txt"), &over).unwrap();
        setup
            .list(json!([{ "name": "All", "presets": ["Slim"] }]))
            .1
    };
    let hopeless = "no files to build this body";
    let body = "meshes/actors/character/character assets/femalebody";
    waits(&format!("{body}_0.nif"), &mesh.bytes());
    let text = waits(&format!("{body}_1.nif"), &mesh.bytes());
    assert!(text.contains(hopeless), "{text}");
    let text = waits(&format!("{sets}/CBBE.osp"), b"");
    assert!(text.contains("must be built again"), "{text}");
    assert!(!text.contains(hopeless), "{text}");
}

#[test]
fn without_anything_that_fits_it_says_so() {
    let setup = Setup::new("nothing_fits", &[("Skyrim.esm", game().bytes())]);
    for folder in ["CalienteTools", "textures"] {
        fs::remove_dir_all(setup.0.data().join(folder)).unwrap();
    }
    let (code, _, text) = setup.for_everybody();
    assert_eq!(code, 2, "{text}");
    let why = "nobody gets it:\n  A shape or a skin that fits the body\n";
    assert!(text.ends_with(why), "{text}");
}

fn add_preset(setup: &Setup, file: &str, name: &str, set: &str) {
    let text = format!(
        "<SliderPresets><Preset name=\"{name}\" set=\"{set}\">{SLIDER}</Preset></SliderPresets>"
    );
    let file = format!("CalienteTools/BodySlide/SliderPresets/{file}.xml");
    setup.write(&file, text.as_bytes());
}

/// Nobody could see it in the window, so nobody could turn it off there.
#[test]
fn a_shape_with_a_name_as_if_for_children_is_for_nobody() {
    let setup = full("a_shape_with_a_name");
    add_preset(&setup, "x", "Little Girl", "CBBE Body");
    let names = ["Slim", "Other", "Strong", "Tall"];
    for presets in [json!(["*women", "*men"]), json!(["*"])] {
        let (_, text, list) = setup.list(json!([{ "name": "All", "presets": presets }]));
        assert_eq!(lines(&list, "shape").len(), names.len(), "{list}");
        assert!(!list.contains("Little"), "{list}{text}");
    }
    let (_, list, _) = setup.for_everybody();
    assert!(list.contains("Slim") && !list.contains("Little"), "{list}");
    let (_, _, list) = setup.list(json!([{ "name": "All", "presets": ["Little*", "Slim"] }]));
    assert!(!list.contains("Little"), "{list}");
}

#[test]
fn a_name_that_both_sexes_have_only_counts_where_it_fits() {
    let setup = full("a_name_that_both");
    install_cbbe(&setup);
    let men = Mesh {
        shape: "HIMBO",
        ..BODY
    };
    for weight in [0, 1] {
        let file = format!("meshes/actors/character/character assets/malebody_{weight}.nif");
        setup.write(&file, &men.bytes());
    }
    add_preset(&setup, "x", "Strong", "SOS Body");
    let (_, text, list) = setup.list(json!([{ "name": "All", "presets": ["Strong"] }]));
    assert_eq!(look_of(&list, "A01").1, ["Strong"], "{list}");
    assert!(lines(&list, "npc").contains(&"A02\t-"), "{list}");
    assert!(!text.contains("SOS"), "{text}");
    let (_, _, text) = setup.for_everybody();
    assert!(!text.contains("SOS"), "{text}");
    // Alone it still counts, with a warning.
    add_preset(&setup, "x", "Broad", "SOS Body");
    let (_, text, list) = setup.list(json!([{ "name": "All", "presets": ["Broad"] }]));
    assert_eq!(look_of(&list, "A02").1, ["Broad"], "{list}");
    assert!(text.contains("\"Broad\" is for SOS"), "{text}");

    // The same for your character.
    add_preset(&setup, "x", "Strong", "SOS Body");
    fs::remove_file(setup.0.data().join("SKSE/Plugins/OBody.dll")).unwrap();
    setup.write("SKSE/Plugins/AtriumLooks.dll", b"");
    let (_, text, _) = setup.list(json!({ "rules": [], "player": "Strong" }));
    let only = "the shape \"Strong\", if you play a woman\n";
    assert!(text.contains(only), "{text}");
}

/// So a rule can be about both, and a mod that comes later counts for its own ones.
#[test]
fn any_shape_can_be_for_women_or_for_men() {
    let setup = full("any_shape_can_be_for");
    let tall = |file: &str, name: &str| add_preset(&setup, file, name, "HIMBO Body");
    // One for men with the name of one for women.
    tall("x", "Strong");
    let shapes = |presets: Value| {
        let (_, text, list) = setup.list(json!([{ "name": "All", "presets": presets }]));
        let file = fs::read_to_string(setup.output("OBody")).unwrap();
        let file: Value = serde_json::from_str(&file).unwrap();
        let [woman, man] = ["A01", "A02"].map(|id| {
            let has_none = lines(&list, "npc").contains(&&*format!("{id}\t-"));
            let of = |id| look_of(&list, id).1;
            if has_none { Vec::new() } else { of(id) }
        });
        let theirs = &file["npcFormID"]["Skyrim.esm"];
        assert_eq!(theirs["000A01"], json!(woman), "{text}");
        if man.is_empty() {
            assert!(theirs.get("000A02").is_none(), "{file}");
        } else {
            assert_eq!(theirs["000A02"], json!(man), "{text}");
        }
        [woman, man]
    };
    let women = ["Slim", "Other", "Strong"].map(String::from).to_vec();
    let men = ["Tall", "Strong"].map(String::from).to_vec();
    let sorted = |all: [Vec<String>; 2]| {
        all.map(|mut names| {
            names.sort();
            names
        })
    };
    let expected = sorted([women, men]);
    let none = Vec::new;
    assert_eq!(sorted(shapes(json!(["*women", "*men"]))), expected);
    assert_eq!(sorted(shapes(json!(["*"]))), expected);
    let only = sorted(shapes(json!(["*women"])));
    assert_eq!(only, [expected[0].clone(), none()]);
    let mixed = sorted(shapes(json!(["*women", "Tall"])));
    assert_eq!(mixed, [expected[0].clone(), vec!["Tall".into()]]);
    // A name alone is for both, as it always was.
    let both = vec!["Strong".to_owned()];
    assert_eq!(shapes(json!(["Strong"])), [both.clone(), both]);
    // The one of a mod that comes later.
    tall("y", "Later");
    let later = shapes(json!(["Slim", "*Men"]));
    assert_eq!(later[0], ["Slim"]);
    assert!(later[1].contains(&"Later".into()), "{later:?}");

    // If there is none, it says for whom.
    for file in ["c", "x", "y"] {
        let file = format!("CalienteTools/BodySlide/SliderPresets/{file}.xml");
        fs::remove_file(setup.0.data().join(file)).unwrap();
    }
    let rules = json!([{ "name": "All", "presets": ["*women", "*men"] }]);
    let (_, text, _) = setup.list(rules);
    let why = "All: there is no shape for men that fits and is turned on\n";
    assert!(text.contains(why) && !text.contains("for women"), "{text}");
}

#[test]
fn turned_off_is_not_the_same_as_missing() {
    let setup = full("turned_off");
    let says = |without: Value| {
        let rules = json!({ "everybody": true, "rules": [], "without": without });
        let (_, plan) = setup.plan(&rules);
        plan["problems"].to_string()
    };
    let found = setup.choices();
    let names = |kind: &str| -> Vec<Value> {
        let all = found[kind].as_array().unwrap().iter();
        all.map(|look| look["name"].clone()).collect()
    };
    let (presets, skins) = (names("presets"), names("skins"));
    let why = "You turned off all shapes and skins that fit";
    let all = says(json!({ "presets": presets, "skins": skins }));
    assert!(all.contains(why) && !all.contains("Not there"), "{all}");
    let shapes = says(json!({ "presets": presets }));
    assert!(!shapes.contains(why), "{shapes}");
}

#[test]
fn a_skin_is_only_for_people_it_was_made_for() {
    let game = race(game(), 0x910, "KhajiitRace", false, PERSON);
    let game = npc(game, 0xA10, "Kasha", WOMAN, 0x910, &[]);
    let game = npc(game, 0xA11, "Karim", MAN, 0x910, &[]);
    // The game picks one of them, so a skin for one of them is enough.
    let game = game.list(0xC02, "Any", &[0xA01, 0xA10]);
    let game = game.from(0xC04, "Someone", NORD, 0xC02, TRAITS);
    let setup = Setup::new("only_for_people", &[("Skyrim.esm", game.bytes())]);
    fs::remove_dir_all(setup.0.data().join("textures")).unwrap();
    for file in [
        "Cat\\khajiitfemale\\femalebody_1.dds",
        "Man\\male\\malebody_1.dds",
        "Man\\khajiitmale\\malebody_1.dds",
        "Woman\\nordfemale\\femalebody_1.dds",
        "Hair\\maskedface\\face.dds",
    ] {
        setup.texture(&format!("OSkin\\{file}"));
    }
    let (_, _, list) = setup.list(json!([
        { "name": "First", "skins": ["Man", "Cat", "Woman"] },
        { "name": "Second", "skins": ["Hair"] }
    ]));
    for (id, skins) in [
        ("A01", &["Woman"][..]),
        ("A02", &["Man"]),
        ("A10", &["Cat"]),
        ("A11", &["Man"]),
        ("C04", &["Cat", "Woman"]),
    ] {
        assert_eq!(look_of(&list, id).2, skins, "{id} {list}");
    }
    // Whom the first rule has nothing for gets something from the second one.
    let (_, text, list) = setup.list(json!([
        { "name": "First", "skins": ["cat"] },
        { "name": "Second", "skins": ["Hair", "Man"] }
    ]));
    assert_eq!(look_of(&list, "A02").2, ["Hair", "Man"], "{list}");
    assert_eq!(look_of(&list, "A01").2, ["Hair"], "{list}");
    assert_eq!(look_of(&list, "A11").2, ["Man"], "{list}");
    for line in [
        "First: a shape for 0 people, a skin for 2,",
        "Second: a shape for 0 people, a skin for 4,",
    ] {
        assert!(text.contains(line), "{text}");
    }
}

#[test]
fn the_body_that_is_installed_decides() {
    let setup = full("the_body_that_is_installed_decides");
    let set = |name: &str, folder: &str, usual: u32| {
        let osp = format!(
            r#"<SliderSetInfo version="1"><SliderSet name="{name}">
            <DataFolder>{folder}</DataFolder><SourceFile>body.nif</SourceFile>
            <OutputPath>meshes\actors\character\character assets</OutputPath>
            <OutputFile GenWeights="true">femalebody</OutputFile>
            <Slider name="Waist" invert="false" small="0" big="{usual}"/>
            </SliderSet></SliderSetInfo>"#
        );
        let file = format!("CalienteTools/BodySlide/SliderSets/{folder}.osp");
        setup.write(&file, osp.as_bytes());
    };
    // The one that is not installed is read first.
    set("Another CBBE Body", "Another", 60);
    set("CBBE Body", "CBBE", 10);
    let source = |folder: &str, shape: &'static str| {
        let mesh = mesh::Mesh { shape, ..BODY };
        let file = format!("CalienteTools/BodySlide/ShapeData/{folder}/body.nif");
        setup.write(&file, &mesh.bytes());
        mesh.bytes()
    };
    source("Another", "Another");
    let installed = source("CBBE", BODY.shape);
    for weight in [0, 1] {
        let file = format!("meshes/actors/character/character assets/femalebody_{weight}.nif");
        setup.write(&file, &installed);
    }
    let unp = r#"<SliderPresets><Preset name="UNP Thin" set="UNP Body"><SetSlider name="Belly" size="big" value="0"/></Preset></SliderPresets>"#;
    setup.write(
        "CalienteTools/BodySlide/SliderPresets/unp.xml",
        unp.as_bytes(),
    );
    let (_, _, list) = setup.list(json!([{ "name": "All", "presets": ["Slim"] }]));
    assert!(
        lines(&list, "steady").contains(&"Waist\t0.000\t-0.300"),
        "{list}"
    );
    setup.texture("OSkin\\UNP Skin\\female\\femalebody_1.dds");
    let (_, _, list) = setup.list(json!([{ "name": "All", "presets": ["*"], "skins": ["*"] }]));
    let shapes = lines(&list, "shape");
    assert!(
        shapes.contains(&"Slim") && !shapes.contains(&"UNP Thin"),
        "{list}"
    );
    assert_eq!(lines(&list, "skin"), ["Fair", "Rough"]);

    // What the check of the body finds is said here too.
    let mesh = Mesh { morphs: "", ..BODY };
    let file = "meshes/actors/character/character assets/femalebody_1.nif";
    setup.write(file, &mesh.bytes());
    let (code, _, text) = setup.for_everybody();
    assert_eq!(code, 2, "{text}");
    let wrong = text.split_once("in Outfit builder:\n").unwrap().1;
    assert!(
        wrong.contains("the body cannot change its shape in the game"),
        "{text}"
    );
    // The page has a button for it.
    let plan = setup.plan(&json!({ "everybody": true, "rules": [] })).1;
    let mut problems = plan["problems"].as_array().unwrap().iter();
    let is_ours = |one: &&Value| {
        one["title"]
            .as_str()
            .unwrap()
            .contains("must be built again")
    };
    let problem = problems.find(is_ours).unwrap();
    assert_eq!(problem["open"], json!({ "kind": "outfits" }));
}

#[test]
fn a_skin_is_for_all_races_with_the_same_body() {
    let setup = full("a_skin_is_for_all_races");
    let (_, _, list) = setup.list(json!([{ "name": "All", "skins": ["Fair"] }]));
    let textures = lines(&list, "texture");
    let own = "textures\\oskin\\fair\\nordfemale\\femalehead_msn.dds";
    let shared =
        "textures\\oskin\\fair\\data\\textures\\actors\\character\\female\\femalehead_msn.dds";
    for (place, path) in [
        ("female\\femalehead_msn.dds", shared),
        ("bretonfemale\\femalehead_msn.dds", shared),
        ("orcfemale\\femaleheadorc_msn.dds", shared),
        ("femaleorc\\femaleheadorc_msn.dds", shared),
        ("nordfemale\\femalehead_msn.dds", own),
        (
            "femalebody_1.dds",
            "textures\\oskin\\fair\\femalebody_1.dds",
        ),
    ] {
        let line = format!("{place}\t{path}");
        assert!(textures.contains(&line.as_str()), "{line}\n{list}");
    }
    assert!(
        !list.contains("read me") && !list.contains("argonian"),
        "{list}"
    );
}

/// The files of one skin in the list: the place, and from which file.
fn textures_of(list: &str, skin: &str) -> Vec<String> {
    let start = format!("skin\t{skin}");
    let lines = list.lines().skip_while(|line| *line != start).skip(1);
    let lines = lines.map_while(|line| line.strip_prefix("texture\t"));
    // Those that are only copied for each race are left out.
    let own = |line: &&str| !line.contains("orc") && !line.contains("bretonfemale");
    let shared = [
        "darkelf", "highelf", "imperial", "nord", "redguard", "woodelf",
    ];
    let lines = lines.filter(own);
    let lines = lines.filter(|line| !shared.iter().any(|race| line.starts_with(race)));
    lines
        .map(|line| line.replace("\ttextures\\", " = "))
        .collect()
}

#[test]
fn folders_of_other_mods_can_be_skins() {
    let setup = Setup::new("folders_of_other_mods", &[("Skyrim.esm", game().bytes())]);
    fs::remove_file(setup.0.data().join("SKSE/Plugins/OSkin.dll")).unwrap();
    for file in [
        "Mod\\actors\\character\\female\\femalebody_1.dds",
        "Mod\\aa\\er\\textures\\actors\\character\\female\\femalebody_1.dds",
        "Mod\\female\\femalehands_1.dds",
        "Mod\\femalechild\\femalebody_1.dds",
        "Another\\female\\femalehands_1.dds",
        "Another\\female\\femalehead.dds",
        "Loose\\BodyFantasy_1.dds",
        "Loose\\Body_1.dds",
        "Loose\\Odd.dds",
        "Loose\\FemaleHead.dds",
    ] {
        setup.texture(file);
    }
    let packs = "SKSE/Plugins/OSkin/oskin_packs";
    let write = |name: &str, about: Value| {
        setup.write(
            &format!("{packs}/{name}.json"),
            about.to_string().as_bytes(),
        );
    };
    write(
        "Both",
        json!({ "folder": ["Textures/Mod/", "textures\\Another"] }),
    );
    write(
        "several",
        json!({ "packs": {
            "Plain": { "folder": "loose", "keyFolder": "Female" },
            "Fantasy": { "folder": "loose", "keyFolder": "female", "variant": "Fantasy",
                "keys": { "Odd.dds": "female\\femalehead.dds" } },
            "Not there": { "folder": "nowhere" },
            "fair": { "folder": "loose" },
            " ": { "folder": "loose" }
        } }),
    );
    let found = setup.choices();
    let mut skins = found["skins"].as_array().unwrap().iter();
    assert!(
        !skins.any(|skin| skin["name"] == " "),
        "no list can name it"
    );
    let rules = json!([{ "name": "All", "skins": ["both", "Plain", "Fantasy", "Fair"] }]);
    let (code, text, list) = setup.list(rules);
    // Without either engine.
    assert_eq!(code, 2, "{text}");
    assert!(
        text.ends_with("gets it:\n  Atrium looks or OSkin NG, for skins\n"),
        "{text}"
    );
    let both = [
        "female\\femalebody_1.dds = mod\\actors\\character\\female\\femalebody_1.dds",
        "female\\femalehands_1.dds = mod\\female\\femalehands_1.dds",
        "female\\femalehead.dds = another\\female\\femalehead.dds",
    ];
    assert_eq!(textures_of(&list, "Both"), both);
    let plain = [
        "female\\body_1.dds = loose\\body_1.dds",
        "female\\bodyfantasy_1.dds = loose\\bodyfantasy_1.dds",
        "female\\femalehead.dds = loose\\femalehead.dds",
        "female\\odd.dds = loose\\odd.dds",
    ];
    assert_eq!(textures_of(&list, "Plain"), plain);
    let fantasy = [
        "female\\body_1.dds = loose\\bodyfantasy_1.dds",
        "female\\femalehead.dds = loose\\odd.dds",
    ];
    assert_eq!(textures_of(&list, "Fantasy"), fantasy);
    // The folder in `textures\OSkin` counts.
    assert_eq!(
        textures_of(&list, "Fair"),
        ["femalebody_1.dds = oskin\\fair\\femalebody_1.dds"]
    );
    let (_, _, list) = setup.list(json!([{ "name": "All", "skins": ["*"] }]));
    let all = ["Fair", "Rough", "Both", "Fantasy", "Plain"];
    assert_eq!(look_of(&list, "A01").2, all, "{list}");
    let (_, text, _) = setup.list(json!([{ "name": "All", "skins": ["Not there"] }]));
    assert!(text.contains("there is no skin \"Not there\""), "{text}");
}

#[test]
fn steps_of_weight_are_from_one_skin() {
    let setup = Setup::new("steps_of_weight", &[("Skyrim.esm", game().bytes())]);
    for file in [
        "OSkin\\Steps\\female\\femalebody_2_msn.dds",
        "OSkin\\Steps\\female\\femalebody_4_msn.dds",
        "OSkin\\Steps\\female\\femalebody_200_msn.dds",
        "OSkin\\Steps\\nordfemale\\femalebody_1_msn.dds",
        "OSkin\\Steps\\set_2_a\\nail.dds",
        "OSkin\\One\\female\\femalebody_1_msn.dds",
        "Near\\female\\femalebody_1_msn.dds",
        "Near\\female\\femalebody_3x_msn.dds",
        "Far\\female\\femalebody_1_msn.dds",
        "Far\\female\\femalebody_2_msn.dds",
        "Far\\female\\femalehands_1_msn.dds",
        "Far\\female\\femalehands_2_msn.dds",
    ] {
        setup.texture(file);
    }
    let link = json!({ "folder": ["Near", "Far"] }).to_string();
    let file = "SKSE/Plugins/OSkin/oskin_packs/Linked.json";
    setup.write(file, link.as_bytes());
    let mix = json!({ "skinMixes": { "Mix": { "base": "Steps", "normal": "One" } } }).to_string();
    let file = "SKSE/Plugins/OSkin/oskin_includes/some.json";
    setup.write(file, mix.as_bytes());
    let names = ["Steps", "Linked", "Mix"];
    let (_, text, list) = setup.list(json!([{ "name": "All", "skins": names }]));
    // The name of each file and where it is from, both without what is the same in all of them.
    let steps = |skin: &str, of: &str| -> Vec<String> {
        let textures = textures_of(&list, skin).into_iter();
        let textures = textures.filter_map(|line| line.strip_prefix(of).map(str::to_owned));
        let short = |line: String| {
            line.replace("_msn.dds", "")
                .replace("female\\femalebody_", "")
        };
        textures.map(short).collect()
    };
    let body = "female\\femalebody_";
    // A size is no step.
    let own = ["1 = 2", "200 = 200", "2 = 2", "3 = 2", "4 = 4"];
    let own = own.map(|line| line.replace("= ", "= oskin\\steps\\"));
    assert_eq!(steps("Steps", body), own, "{text}");
    let other = ["2_a\\nail.dds = oskin\\steps\\set_2_a\\nail.dds"];
    assert_eq!(steps("Steps", "set_"), other);
    assert_eq!(steps("Linked", body), ["1 = near\\1", "3x = near\\3x"]);
    let hands = [
        "1 = far\\female\\femalehands_1",
        "2 = far\\female\\femalehands_2",
    ];
    assert_eq!(steps("Linked", "female\\femalehands_"), hands);
    assert_eq!(
        steps("Mix", body),
        ["1 = oskin\\one\\1", "200 = oskin\\steps\\200"]
    );
    // Nords have only one step here.
    let of_steps = list
        .split("skin\t")
        .find(|skin| skin.starts_with("Steps"))
        .unwrap();
    let has = |race: &str, step| of_steps.contains(&format!("{race}female\\femalebody_{step}_msn"));
    assert!(has("nord", 1) && !has("nord", 2) && !has("nord", 4));
    assert!(has("breton", 1) && has("breton", 3) && has("orc", 4));
}

#[test]
fn a_mix_takes_each_part_from_its_pack() {
    let setup = Setup::new("a_mix_takes_each_part", &[("Skyrim.esm", game().bytes())]);
    let maps = [
        "body_1.dds",
        "body_1_msn.dds",
        "body_1_sk.dds",
        "body_1_s.dds",
    ];
    let heads = ["head.dds", "head_msn.dds", "head_sk.dds", "head_s.dds"];
    for pack in ["A", "B", "C", "D"] {
        for file in maps.iter().chain(&heads) {
            // Not all of them are complete.
            if (pack, *file) != ("B", "body_1_s.dds") {
                setup.texture(&format!("OSkin\\{pack}\\female\\female{file}"));
            }
        }
        setup.texture(&format!("OSkin\\{pack}\\mouth\\mouth.dds"));
        setup.texture(&format!("OSkin\\{pack}\\male\\blankdetailmap.dds"));
    }
    let mixes = json!({ "skinMixes": {
        "Parts": { "base": "a", "specular": "B", "normal": "C", "headNormal": "D", "teeth": "B" },
        "Head": { "head": "B", "diffuse": "C", "defaultSkin": ["normal"] },
        "Head of the game": { "base": "A", "defaultSkin": ["head", "teeth", "subsurface"] },
        "Color": { "base": "A", "diffuse": "C" },
        "Nothing": { "base": "Nowhere" },
        "A": { "base": "B" }
    } });
    let file = "SKSE/Plugins/OSkin/oskin_includes/some.json";
    setup.write(file, mixes.to_string().as_bytes());
    let names = ["Parts", "Head", "Head of the game", "Color", "Nothing", "A"];
    let (code, text, list) = setup.list(json!([{ "name": "All", "skins": names }]));
    assert_eq!(code, 2, "{text}");
    assert!(
        text.contains("no skin \"Nothing\"\n") && !text.contains("no skin \"A\""),
        "{text}"
    );
    // For each file of the head, the body, the detail and the mouth the pack that it is from.
    let from = |skin: &str| -> String {
        let textures = textures_of(&list, skin);
        let of = |file: &str| {
            let mut found = textures
                .iter()
                .filter(|line| line.starts_with(&format!("{file} = ")));
            found.next().map_or('-', |line| {
                line.split('\\')
                    .rev()
                    .nth(2)
                    .unwrap()
                    .chars()
                    .next()
                    .unwrap()
            })
        };
        let women = heads
            .iter()
            .chain(&maps)
            .map(|map| format!("female\\female{map}"));
        let all = women.chain(["male\\blankdetailmap.dds", "mouth\\mouth.dds"].map(Into::into));
        all.map(|file| of(&file)).collect()
    };
    // Color, normal, subsurface and specular of the head, the same of the body, detail, mouth.
    assert_eq!(from("Parts"), "adab acaa ab".replace(' ', ""));
    assert_eq!(from("Head"), "bbbb c--- b-".replace(' ', ""));
    assert_eq!(from("Head of the game"), "---- aa-a --".replace(' ', ""));
    assert_eq!(from("Color"), "caaa caaa aa".replace(' ', ""));
    assert_eq!(from("A"), "aaaa aaaa aa".replace(' ', ""));
}

#[test]
fn paints_are_found_without_a_list() {
    let setup = full("paints_are_found_without_a_list");
    let (code, text, list) = setup.list(json!([{ "name": "All", "paints": ["*"] }]));
    assert_eq!(code, 0, "{text}");
    let names = ["Leaf", "Line", "Moss", "Sea: Wave", "Stone"];
    assert_eq!(lines(&list, "paint"), names);
    let overlays = "textures\\actors\\character\\overlays\\pack";
    let parts = [
        &format!("body\t{overlays}\\leaf.dds"),
        &format!("hands\t{overlays}\\leaf_hands.dds"),
        &format!("face\t{overlays}\\line.dds"),
        "feet\ttextures\\moss\\feet.dds",
        "body\ttextures\\actors\\character\\slavetats\\sea\\wave.dds",
        "body\ttextures\\moss\\feet.dds",
    ];
    assert_eq!(lines(&list, "part"), parts);

    let rules = json!([{ "name": "All", "paints": ["Old", "War", "Not there", "Kelp*"] }]);
    let (code, text, _) = setup.list(rules);
    assert_eq!(code, 2, "{text}");
    for name in ["Old", "War", "Not there", "Kelp*"] {
        assert!(
            text.contains(&format!("there is no tattoo \"{name}\"")),
            "{text}"
        );
    }
}

/// A page shows people as slim or heavy as the game does. That comes with the sex from a template.
#[test]
fn people_have_the_weight_of_their_record() {
    let weight = |weight: f32| field("NAM7", &weight.to_le_bytes());
    let game = npc(game(), 0xA31, "Light", WOMAN, NORD, &[weight(29.6)]);
    let game = npc(game, 0xA32, "Damaged", WOMAN, NORD, &[weight(-1e30)]);
    let game = npc(game, 0xA33, "Without", WOMAN, NORD, &[]);
    let game = game.from(0xA34, "Like Light", NORD, 0xA31, TRAITS);
    let setup = full_with("people_have_the_weight", game);
    let plan = setup.plan(&json!({ "everybody": true, "rules": [] })).1;
    let npcs = plan["npcs"].as_array().unwrap();
    for (id, expected) in [("A31", 30), ("A32", 0), ("A33", 100), ("A34", 30)] {
        let id = format!("0x{id}~Skyrim.esm");
        let one = npcs.iter().find(|one| one["id"] == id).unwrap();
        assert_eq!(one["weight"], expected, "{id}");
    }
}

/// RaceMenu does not know it, so the names tell, first that of the paint and then its file.
#[test]
fn paints_are_for_whom_they_are_made() {
    let game = game().list(0xC12, "Both", &[0xA01, 0xA02]);
    let game = game.from(0xC14, "Someone", NORD, 0xC12, TRAITS);
    let setup = full_with("paints_are_for_whom", game);
    install_cbbe(&setup);
    let paints = [
        ("Ash", "male\\ash", "m"),
        ("Bark HIMBO", "a", "m"),
        ("Clay", "clay", "fm"),
        ("Dew (Female)", "male\\dew", "f"),
        ("Elm for men and women", "male\\elm", "fm"),
        ("Fern", "3ba\\fern", "f"),
        ("Gale Male", "a", "m"),
        // As a real pack names them.
        ("Hail (F) [Body]", "a", "f"),
        ("Iris (M)", "a", "m"),
        ("Jade F", "a", "fm"),
    ];
    let other = ("Root UNP", "a", "f");
    let all: Vec<_> = paints.iter().chain([&other]).collect();
    let paths = all.iter().map(|(_, file, _)| format!("{PACK}\\{file}.dds"));
    let paths: Vec<_> = paths.collect();
    paths.iter().for_each(|path| setup.texture(path));
    let calls = all.iter().zip(&paths);
    let calls: Vec<_> = calls
        .map(|((name, ..), path)| ("AddBodyPaint", *name, &**path))
        .collect();
    let calls = [&calls[..], &[("AddBodyPaint", "$Kelp", &*paths[0])]].concat();
    // In place of those that are there.
    setup.write("Scripts/Pack.pex", &script(&calls));

    let (_, text, list) = setup.list(json!([{ "name": "All", "paints": ["*"] }]));
    assert!(!list.contains("Root") && !text.contains("Root"), "{text}");
    let gets = |id: &str| -> Vec<String> {
        let start = format!("\nnpc\t{id}\t");
        let number = list.split(&start).nth(1).unwrap();
        let number = number.split(['\t', '\n']).next().unwrap();
        let look = list
            .split("\nlook\t")
            .nth(1 + number.parse::<usize>().unwrap());
        let numbers = look.unwrap().split("\npaints\t100\t-\t").nth(1).unwrap();
        let numbers = numbers.lines().next().unwrap().split(',');
        let names = lines(&list, "paint");
        let names = numbers.map(|at| names[at.parse::<usize>().unwrap()].to_owned());
        let ours = |name: &String| all.iter().any(|(known, ..)| known == name);
        names.filter(ours).collect()
    };
    let of = |sex: char| -> Vec<&str> {
        let all = paints.iter().filter(|(.., sexes)| sexes.contains(sex));
        all.map(|(name, ..)| *name).collect()
    };
    assert_eq!([gets("A01"), gets("A02")], [of('f'), of('m')]);
    // The game picks one of two women, or a woman or a man.
    assert_eq!(gets("C04"), of('f'));
    assert_eq!(gets("C14"), ["Clay", "Elm for men and women", "Jade F"]);
    assert!(lines(&list, "paint").contains(&"Kelp"), "{list}");

    // One that the user does not want is not in it.
    let rules =
        json!({ "rules": [{ "name": "All", "paints": ["*"] }], "without": { "paints": ["clay"] } });
    let (_, _, list) = setup.list(rules);
    assert!(
        !lines(&list, "paint").contains(&"Clay") && list.contains("Fern"),
        "{list}"
    );

    // Whoever names it gets it, with a warning.
    let (_, text, list) = setup.list(json!([{ "name": "All", "paints": ["Root UNP"] }]));
    assert!(
        text.contains("\"Root UNP\" is for UNP, the body is CBBE"),
        "{text}"
    );
    assert_eq!(lines(&list, "paint"), ["Root UNP"]);

    let found = setup.choices();
    let found = found["paints"].as_array().unwrap().iter();
    for (name, _, sexes) in &all {
        let one = found.clone().find(|one| one["name"] == **name).expect(name);
        let of = [('f', "female"), ('m', "male")].into_iter();
        let of: Vec<_> = of.filter(|(sex, _)| sexes.contains(*sex)).collect();
        let of: Vec<_> = of.iter().map(|(_, name)| *name).collect();
        assert_eq!(one["sexes"], json!(of), "{name}");
        assert_eq!(one["fits"], json!(*name != "Root UNP"), "{name}");
    }
}

#[test]
fn nobody_gets_a_damaged_picture_by_chance() {
    let setup = full("damaged_pictures");
    setup.write("textures/OSkin/Torn skin/femalebody_1.dds", b"");
    let tattoos = "textures/actors/character/slavetats";
    let of = |name: &str| json!({ "section": "Pack", "name": name, "area": "Body", "texture": format!("pack\\{name}.dds") });
    let all = json!([of("Torn"), of("Whole")]).to_string();
    setup.write(&format!("{tattoos}/pack.json"), all.as_bytes());
    setup.write(&format!("{tattoos}/pack/torn.dds"), b"<html>");
    setup.write(&format!("{tattoos}/pack/whole.dds"), b"DDS ");
    let choices = setup.choices();
    for (bag, name) in [("skins", "Torn skin"), ("paints", "Pack: Torn")] {
        let out = choices[bag].as_array().unwrap().iter();
        let out = out.filter(|one| one["out"] == "has a damaged file");
        let out: Vec<_> = out.map(|one| &one["name"]).collect();
        assert_eq!(out, [name]);
    }
    let rules = json!([{ "name": "All", "skins": ["*"], "paints": ["*"] }]);
    let (_, _, list) = setup.list(rules);
    assert!(!list.contains("Torn"), "{list}");
    assert!(list.contains("Pack: Whole"), "{list}");
}

#[test]
fn a_star_leaves_out_what_is_for_children_or_another_body() {
    let setup = full("a_star_leaves_out");
    setup.texture("OSkin\\Kid skin\\female\\femalebody_1.dds");
    let preset = |name: &str, slider: &str| {
        let text = format!(
            "<SliderPresets><Preset name=\"{name}\" set=\"\">{slider}</Preset></SliderPresets>"
        );
        setup.write(
            &format!("CalienteTools/BodySlide/SliderPresets/{name}.xml"),
            text.as_bytes(),
        );
    };
    preset("Child shape", SLIDER);
    preset("Empty", "");
    preset("- Zeroed Sliders -", SLIDER);
    preset("Zero Two", SLIDER);
    let choices = setup.choices();
    let all = choices["presets"].as_array().unwrap().iter();
    let out = all.filter(|one| !one["out"].is_null());
    let out: Vec<_> = out.map(|one| json!([one["name"], one["out"]])).collect();
    let expected = [
        json!(["- Zeroed Sliders -", "is only for tests"]),
        json!(["Empty", "has no shape"]),
    ];
    assert_eq!(out, expected);
    let named = json!([{ "name": "All", "presets": ["- Zeroed Sliders -"] }]);
    let (_, _, list) = setup.list(named);
    assert_eq!(lines(&list, "shape"), ["- Zeroed Sliders -"]);
    let rules = json!([{ "name": "All", "presets": ["*"], "skins": ["*"] }]);
    let (code, text, list) = setup.list(rules);
    assert_eq!(code, 0, "{text}");
    assert_eq!(lines(&list, "skin"), ["Fair", "Rough"]);
    assert_eq!(
        lines(&list, "shape"),
        ["Slim", "Other", "Strong", "Zero Two", "Tall"]
    );
    for engine in ["OBody", "OSkin"] {
        let file = fs::read_to_string(setup.output(engine)).unwrap();
        assert!(
            !file.contains("Child shape") && !file.contains("Kid skin"),
            "{file}"
        );
        assert!(!file.contains('*'), "{file}");
    }
}

#[test]
fn rules_for_paints_must_be_right() {
    let setup = full("rules_for_paints_must_be_right");
    for (key, value, why) in [
        ("chance", json!(0), "from 1 to 100"),
        ("chance", json!(101), "from 1 to 100"),
        ("chance", json!(-1), "invalid value"),
        ("color", json!("red"), "not like #7A1F1F"),
        ("color", json!("#7A1F1"), "not like #7A1F1F"),
        ("color", json!("#7A1F1\t"), "not like #7A1F1F"),
        ("paints", json!(["Loli star"]), "for children"),
        ("paints", json!([" "]), "empty name"),
    ] {
        let mut rule = json!({ "name": "A" });
        rule[key] = value;
        let (code, text) = setup.run(&json!({ "rules": [rule] }));
        assert_eq!(code, 1, "{text}");
        assert!(text.contains(why), "{text}");
        assert!(!setup.0.0.join("output").exists());
    }
}

#[test]
fn what_the_engine_needs_is_named() {
    let setup = full("what_the_engine_needs_is_named");
    let plugins = setup.0.data().join("SKSE/Plugins");
    let rules =
        json!([{ "name": "All", "presets": ["Slim"], "skins": ["Fair"], "paints": ["Leaf"] }]);
    fs::remove_file(plugins.join("skee64.dll")).unwrap();
    let (code, text, _) = setup.list(rules.clone());
    assert_eq!(code, 2, "{text}");
    assert!(
        text.ends_with("nobody gets it:\n  RaceMenu, which Atrium looks needs\n"),
        "{text}"
    );

    fs::remove_file(plugins.join("AtriumLooks.dll")).unwrap();
    let (code, text, _) = setup.list(rules);
    assert_eq!(code, 2, "{text}");
    assert!(
        text.ends_with("nobody gets it:\n  Atrium looks, for tattoos\n"),
        "{text}"
    );
}

/// Many followers from mods have one, and it cannot change its shape.
#[test]
fn who_has_a_body_of_their_own_keeps_it() {
    let assets = "Actors\\Character\\Character Assets";
    let bodies = [
        (0xA21, "Lone", "Lone\\Body_1.nif".to_owned()),
        (0xA22, "Near", format!("{assets}\\NearBody_1.nif")),
        // Built in BodySlide with its morphs.
        (0xA23, "Soft", "Soft\\Body_1.nif".to_owned()),
        // These have the usual one, with textures or hands of their own.
        (0xA24, "Plain", format!("{assets}\\FemaleBody_1.nif")),
        (0xA25, "Hand", "Hand\\Hands_1.nif".to_owned()),
        (0xA26, "Gone", "Gone\\Body_1.nif".to_owned()),
        (0xA27, "Named", "Lone\\Body_1.nif".to_owned()),
    ];
    let mut game = game();
    for (id, name, mesh) in &bodies {
        let (addon, skin) = (id + 0x400, id + 0x500);
        let fields = [link("RNAM", NORD), text("MOD3", mesh)];
        game = game.record("ARMA", addon, "", &fields);
        let fields = [field("BOD2", &numbers(&[4, 0])), link("MODL", addon)];
        game = game.record("ARMO", skin, &format!("{name}Skin"), &fields);
        game = npc(game, *id, name, WOMAN, NORD, &[link("WNAM", skin)]);
    }
    // Made from the first one.
    game = game.from(0xA28, "Twin", NORD, 0xA21, TRAITS);
    let setup = full_with("who_has_a_body_of_their_own", game);
    let plain = Mesh { morphs: "", ..BODY };
    let soft = Mesh {
        morphs: "Soft\\body.tri",
        ..BODY
    };
    for (file, bytes) in [
        ("lone/body_1.nif", plain.bytes()),
        (
            "actors/character/character assets/nearbody_1.nif",
            plain.bytes(),
        ),
        ("soft/body_1.nif", soft.bytes()),
        ("soft/body.tri", b"PIRT".to_vec()),
        (
            "actors/character/character assets/femalebody_1.nif",
            plain.bytes(),
        ),
        ("hand/hands_1.nif", plain.bytes()),
    ] {
        setup.write(&format!("meshes/{file}"), &bytes);
    }
    let all = json!({ "name": "All", "presets": ["Slim"], "skins": ["Fair"], "paints": ["Leaf"] });
    let named = json!({ "name": "One", "who": { "npcs": ["Named"] }, "presets": ["Strong"] });
    let rules = json!({ "heights": true, "rules": [named, all] });
    let (_, text, list) = setup.list(rules);
    let keeps = |id: &str| lines(&list, "npc").contains(&&*format!("{id}\t-"));
    let kept: Vec<_> = (0xA21..=0xA28)
        .map(|id| keeps(&format!("{id:X}")))
        .collect();
    let (yes, no) = (true, false);
    assert_eq!(kept, [yes, yes, no, no, no, no, no, yes], "{list}");
    assert_eq!(look_of(&list, "A27").1, ["Strong"]);
    assert!(
        text.contains("3 people have a body of their own from a mod"),
        "{text}"
    );
}

#[test]
fn clothing_without_morphs_is_named() {
    let model = |sex, file: &str| text(sex, &format!("Clothes\\{file}.nif"));
    let addon = |game: Made, id, models: &[Vec<u8>]| {
        let fields = [&[link("RNAM", NORD)], models].concat();
        game.record("ARMA", id, "", &fields)
    };
    let mut game = addon(
        game(),
        0xD01,
        &[model("MOD2", "good"), model("MOD3", "plain")],
    );
    for (id, file) in [
        (0xD02, "good"),
        (0xD03, "lost"),
        (0xD04, "packed"),
        (0xD05, "game"),
    ] {
        game = addon(game, id, &[model("MOD3", file)]);
    }
    game = addon(game, 0xD06, &[model("MOD3", "nowhere")]);
    game = addon(game, 0xD07, &[model("MOD3", "damaged")]);
    let for_elves = [link("RNAM", ELF), model("MOD3", "good")];
    game = game.record("ARMA", 0xD08, "", &for_elves);
    // The slots 32 and 37. Only clothing for the body can have its shape.
    let (body, feet) = (4, 0x80);
    for (id, name, slots, addon) in [
        (0xD11, "Plain", body, 0xD01),
        (0xD12, "Good", body, 0xD02),
        (0xD13, "Lost", body, 0xD03),
        (0xD14, "Packed", body, 0xD04),
        (0xD15, "", body, 0xD05),
        (0xD16, "Nowhere", body, 0xD06),
        (0xD17, "Damaged", body, 0xD07),
        (0xD18, "Boots", feet, 0xD01),
        (0xD19, "Elven", body, 0xD08),
    ] {
        let fields = [field("BOD2", &numbers(&[slots, 0])), link("MODL", addon)];
        game = game.record("ARMO", id, name, &fields);
    }
    let entry = |id| field("LVLO", &numbers(&[1, id, 1]));
    game = game.record("LVLI", 0xD20, "Any", &[entry(0xD11), entry(0xD12)]);
    for (id, items) in [
        (0xD31, &[0xD20, 0xD18][..]),
        (0xD32, &[0xD11, 0xD13, 0xD14, 0xD15]),
        (0xD33, &[0xD12, 0xD16, 0xD17, 0xD18]),
        (0xD34, &[0xD19]),
        (0xD35, &[0xD13]),
    ] {
        game = game.record("OTFT", id, "Outfit", &[field("INAM", &numbers(items))]);
    }
    for (id, sex, race, outfit) in [
        (0xA11, WOMAN, NORD, 0xD31),
        (0xA12, WOMAN, NORD, 0xD32),
        (0xA13, WOMAN, NORD, 0xD33),
        // Another mesh, and none at all.
        (0xA14, MAN, NORD, 0xD31),
        (0xA15, WOMAN, ELF, 0xD32),
    ] {
        let name = format!("Npc{id:X}");
        game = npc(game, id, &name, sex, race, &[link("DOFT", outfit)]);
    }
    // She only takes the outfit from him, and wears it as a woman.
    let fields = [base(WOMAN, 0x100), link("RNAM", NORD), link("TPLT", 0xA14)];
    game = game.record("NPC_", 0xA17, "NpcA17", &fields);
    game = game.record("SPEL", 0xD40, "Glow", &[]);
    // Without an outfit.
    game = npc(game, 0xA18, "NpcA18", WOMAN, NORD, &[]);
    // Without a shape nobody has to care.
    game = npc(game, 0xA16, "Other", WOMAN, NORD, &[link("DOFT", 0xD32)]);

    let setup = Setup::new("clothing", &[("Skyrim.esm", game.bytes())]);
    let plain = Mesh { morphs: "", ..BODY };
    let good = Mesh {
        morphs: "Clothes\\good.tri",
        ..BODY
    };
    let lost = Mesh {
        morphs: "clothes\\lost.tri",
        ..BODY
    };
    for (file, bytes) in [
        ("plain.nif", plain.bytes()),
        ("good.nif", good.bytes()),
        ("good.tri", b"PIRT".to_vec()),
        ("lost.nif", lost.bytes()),
        ("damaged.nif", b"mesh".to_vec()),
    ] {
        setup.write(&format!("meshes/clothes/{file}"), &bytes);
    }
    let packed = [("meshes\\clothes\\packed.nif", plain.bytes())];
    setup.write("Mod.bsa", &archive(3, &packed));
    let of_game = ["meshes\\clothes\\game.nif", "meshes\\clothes\\plain.nif"];
    setup.write(
        "Skyrim - Meshes0.bsa",
        &archive(3, &of_game.map(|f| (f, Vec::new()))),
    );
    setup.write(
        "Skyrim - Textures0.bsa",
        &archive(3, &[("textures\\a.dds", Vec::new())]),
    );

    let rules = json!({ "rules": [
        { "name": "Other", "who": { "npcs": ["Other"] }, "skins": ["Fair"] },
        { "name": "All", "who": { "races": ["NordRace", "HighElfRace"] , "npcs":
            ["NpcA11", "NpcA12", "NpcA13", "NpcA14", "NpcA15", "NpcA17", "NpcA18"] }, "presets": ["Slim", "Tall"] }
    ] });
    let (code, text) = setup.run(&rules);
    assert_eq!(code, 0, "{text}");
    let pieces = "in Outfit builder:\n  Plain: 3\n  0xD15~Skyrim.esm: 1\n  Lost: 1\n  Packed: 1\n";
    assert!(
        text.contains("\nThe clothes of 3 of 7 people may not fit"),
        "{text}"
    );
    assert!(text.ends_with(pieces), "{text}");
    let problems = &setup.plan(&rules).1["problems"];
    assert_eq!(problems[0]["open"], json!({ "kind": "outfits" }));

    // What the tool for NPC clothing gives counts too, in the form in which it writes it.
    let first = "; Made by Atrium\n\
        Outfit = 0xD33~Skyrim.esm|NONE|0xA12~Skyrim.esm,-0xA13~Skyrim.esm|NONE|-C\n\
        Item = 0xD13~Skyrim.esm|NONE|0xA13~Skyrim.esm,0xA16~Skyrim.esm|NONE|-C|2\n\
        Outfit = 0xD32~Gone.esp|NONE|0xA13~Skyrim.esm|NONE|-C\n";
    setup.write("!Atrium clothing_DISTR.ini", first.as_bytes());
    // A17 is made from A14. The second line is for both of them.
    let last = "SleepOutfit = 0xD32~Skyrim.esm|NONE|0xA14~Skyrim.esm,-0xA17~Skyrim.esm|NONE|-C\n\
        SleepOutfit = 0xD33~Skyrim.esm|NONE|0xA11~Skyrim.esm|NONE|-C\n\
        Item = 0xD14~Skyrim.esm|NONE|0xA14~Skyrim.esm|NONE|-C\n\
        Spell = 0xD14~Skyrim.esm|NONE|0xA14~Skyrim.esm|NONE|-C\n";
    setup.write("~Atrium clothing_DISTR.ini", last.as_bytes());
    let (code, text) = setup.run(&rules);
    assert_eq!(code, 0, "{text}");
    let old = "does not know your newest mods yet. It does after Deploy\n";
    assert!(text.contains(old), "{text}");
    assert!(
        text.contains("\nThe clothes of 3 of 7 people may not fit"),
        "{text}"
    );
    let pieces = "in Outfit builder:\n  Plain: 2\n  Lost: 1\n  Packed: 1\n";
    assert!(text.ends_with(pieces), "{text}");

    // The rules of other mods, as SPID reads them.
    for file in ["!Atrium clothing_DISTR.ini", "~Atrium clothing_DISTR.ini"] {
        fs::remove_file(setup.0.data().join(file)).unwrap();
    }
    let others = "Outfit = 0xD32~Skyrim.esm|Fancy\n\
        Keyword = Fancy|NpcA13\n\
        ; Of these the first one that does not depend on chance counts.\n\
        Outfit = 0xD32~Skyrim.esm|NpcA12|NONE|NONE|NONE|NONE|50\n\
        Outfit = 0xD33~Skyrim.esm|NpcA12\n\
        ; She may keep her own.\n\
        Outfit = 0xD33~Skyrim.esm|NpcA11|NONE|NONE|NONE|NONE|50\n\
        ; Nobody here knows who has a spell, but one that is nowhere is skipped.\n\
        Outfit = 0xD35~Skyrim.esm|NpcA17|Glow\n\
        Outfit = 0xD32~Skyrim.esm|NpcA17|Nowhere\n\
        ; Not for Nords, and not for somebody without an outfit.\n\
        Outfit = 0xD34~Skyrim.esm|NpcA17\n\
        Outfit = 0xD32~Skyrim.esm|NpcA18\n\
        SleepOutfit = 0xD31~Skyrim.esm|NpcA18\n\
        SleepOutfit = 0xD32~Skyrim.esm|NpcA18\n\
        ; All of these.\n\
        Item = 0xD12~Skyrim.esm|NpcA18\n\
        Item = 0xD13~Skyrim.esm|NpcA18\n\
        Item = 0xD13~Gone.esp|NpcA13\n";
    setup.write("Others_DISTR.ini", others.as_bytes());
    let (code, text) = setup.run(&rules);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("\nThe clothes of 5 of 7 people may not fit"),
        "{text}"
    );
    assert!(!text.contains("mods from before"), "{text}");
    let pieces = "in Outfit builder:\n  Plain: 5\n  Lost: 4\n  0xD15~Skyrim.esm: 2\n  Packed: 2\n";
    assert!(text.ends_with(pieces), "{text}");

    // SkyPatcher changes what they have before SPID comes. The last line counts.
    let line = |npc: &str, gives: &str, outfit: &str| {
        format!("filterByNpcs=Skyrim.esm|{npc}:{gives}=Skyrim.esm|{outfit}\n")
    };
    let lines = [
        line("A12", "outfitDefault", "D31"),
        line("A12", "outfitDefault", "D33"),
        line("A13", "outfitDefault", "D32"),
        // A17 takes the outfit from A14, but whether that comes after this is not sure.
        line("A17", "outfitDefault", "D31"),
        line("A14", "outfitDefault", "D35"),
        line("A18", "outfitDefault", "D33"),
        line("A11", "outfitSleep", "D32"),
    ];
    let file = "SKSE/Plugins/SkyPatcher/npc/folder/Mod.ini";
    setup.write(file, lines.concat().as_bytes());
    setup.write("SKSE/Plugins/SkyPatcher.dll", b"");
    let others = "Outfit = 0xD31~Skyrim.esm|NpcA18\nSleepOutfit = 0xD33~Skyrim.esm|NpcA11\n";
    setup.write("Others_DISTR.ini", others.as_bytes());
    let (code, text) = setup.run(&rules);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("\nThe clothes of 4 of 7 people may not fit"),
        "{text}"
    );
    let pieces = "in Outfit builder:\n  Plain: 4\n  Lost: 2\n  0xD15~Skyrim.esm: 1\n  Packed: 1\n";
    assert!(text.ends_with(pieces), "{text}");
}

/// The engine rolls for each record, so a person with several needs one number for all of them.
#[test]
fn one_person_with_several_records_is_one() {
    const UNIQUE: u32 = 0x20;
    let named = |name: &str| [text("FULL", name)];
    let mut game = npc(
        children(game()),
        0xA11,
        "Ulf",
        MAN | UNIQUE,
        NORD,
        &named("Ulf Stone"),
    );
    game = npc(game, 0xA12, "BattleUlf", MAN, ELF, &named("ulf stone"));
    // Another sex, nobody who is unique, and too many to be one.
    game = npc(game, 0xA13, "SheUlf", WOMAN, NORD, &named("Ulf Stone"));
    for id in 0xA20..0xA22 {
        game = npc(
            game,
            id,
            &format!("Hunter{id}"),
            MAN,
            NORD,
            &named("Hunter"),
        );
    }
    for id in 0xA30..0xA36 {
        let sex = MAN | UNIQUE;
        game = npc(
            game,
            id,
            &format!("Bandit{id}"),
            sex,
            NORD,
            &named("Bandit"),
        );
    }
    // Only one record.
    game = npc(game, 0xA23, "Solo", MAN | UNIQUE, NORD, &named("Solo"));
    let follows = [link("SNAM", FOLLOWS)];
    game = npc(game, 0xA24, "Hulda", WOMAN, NORD, &follows);
    // Without a name nobody is known, and a child never counts, here or anywhere.
    game = npc(game, 0xA40, "NoName", MAN | UNIQUE, NORD, &[]);
    game = npc(game, 0xA41, "NoNameToo", MAN | UNIQUE, NORD, &[]);
    game = npc(game, 0xB11, "YoungUlf", MAN, CHILD, &named("Ulf Stone"));
    let later = Made::new(LIGHT, &["Skyrim.esm"]);
    let later = npc(later, 0x0100_0801, "Ghost", MAN, NORD, &named("Ulf Stone"));
    let plugins = [("Skyrim.esm", game.bytes()), ("Later.esp", later.bytes())];
    let setup = Setup::new("one_person_with_several_records_is_one", &plugins);
    let (_, text, list) = setup.list(json!([]));
    let linked = list.lines().filter(|line| line.split('\t').count() == 4);
    let linked: Vec<_> = linked.collect();
    // Whoever is there once has a number too, so that a page can say what they get.
    let once = linked.iter().filter(|line| {
        let fields: Vec<_> = line.split('\t').collect();
        fields[1] == fields[3]
    });
    assert_eq!(once.count(), 10, "{list}");
    let linked: Vec<_> = linked.iter().filter(|l| l.ends_with("\tA11")).collect();
    let expected = ["npc\tA11\t-\tA11", "npc\tA12\t-\tA11", "npc\t801\t-\tA11"];
    assert_eq!(linked, expected.iter().collect::<Vec<_>>(), "{text}{list}");
    assert!(!list.contains("B11"), "{list}");

    // Another look for one of the records is one for all of them.
    let _ = setup.plan(&json!({ "rules": [], "again": { "0xA12~Skyrim.esm": 1 } }));
    let file = setup.0.0.join("output/SKSE/Plugins/AtriumLooks.txt");
    let again = fs::read_to_string(file).unwrap();
    let number = |id: &str| {
        let mut lines = again
            .lines()
            .map(|line| line.split('\t').collect::<Vec<_>>());
        let line = lines.find(|line| line[0] == "npc" && line[1] == id);
        line.unwrap()[3].to_owned()
    };
    assert_ne!(number("A11"), "A11");
    assert_eq!(
        [number("A12"), number("801")],
        [number("A11"), number("A11")]
    );
    assert_eq!(number("A23"), "A23");

    // A page can leave all of them alone at once, and says why. What NPC clothing knows of people is no fault.
    let rules = setup.0.0.join("rules.json");
    let tags = json!({ "0xA12~Skyrim.esm": { "work": "cook" } });
    let people = json!({ "never": ["0xA11~Skyrim.esm"], "tags": tags });
    fs::write(&rules, json!({ "rules": [], "people": people }).to_string()).unwrap();
    let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
    program.arg("write").arg(setup.0.data()).arg(setup.0.list());
    let output = program
        .arg(&rules)
        .arg(setup.0.0.join("output"))
        .arg("--json");
    let plan: Value = serde_json::from_slice(&output.output().unwrap().stdout).unwrap();
    let find = |id: &str| {
        let mut npcs = plan["npcs"].as_array().unwrap().iter();
        npcs.find(|npc| npc["id"] == id).unwrap()
    };
    let ulf = find("0xA11~Skyrim.esm");
    let others = json!(["0xA12~Skyrim.esm", "0x801~Later.esp"]);
    assert_eq!(ulf["other_records"], others);
    let why = json!("you chose that this person never changes");
    assert_eq!([&ulf["shape_by"], &ulf["skin_by"]], [&why, &why]);
    assert_eq!(find("0xA23~Skyrim.esm").get("other_records"), None);
    let why = "can follow you, and followers are left out";
    let follower = find("0xA24~Skyrim.esm");
    assert_eq!(
        (&follower["shape_by"], &follower["follows"]),
        (&json!(why), &json!(true))
    );
    assert_eq!(ulf.get("follows"), None);
}

/// What the engine chooses for somebody who is only there once is known before. The names here come
/// from the engine's own code, with this list.
#[test]
fn a_page_names_the_look_that_the_engine_chooses() {
    const UNIQUE: u32 = 0x20;
    let mut game = children(game());
    for id in 0xA10..0xA18 {
        let name = format!("One{id:X}");
        game = npc(game, id, &name, WOMAN | UNIQUE, NORD, &[]);
    }
    for id in 0xA1A..0xA1F {
        let name = format!("One{id:X}");
        game = npc(game, id, &name, MAN | UNIQUE, NORD, &[]);
    }
    let game = npc(game, 0xA20, "Guard", WOMAN, NORD, &[]);
    // The game picks who this is, whatever the record says.
    let picked = [
        base(WOMAN | UNIQUE, TRAITS),
        link("RNAM", NORD),
        link("TPLT", 0xC02),
    ];
    let game = game.list(0xC02, "Women", &[0xA10, 0xA20]);
    let game = game.record("NPC_", 0xC04, "SomeWoman", &picked);
    let setup = Setup::new(
        "a_page_names_the_look_that_the_engine_chooses",
        &[("Skyrim.esm", game.bytes())],
    );
    for dll in ["OBody", "OSkin"] {
        fs::remove_file(setup.0.data().join(format!("SKSE/Plugins/{dll}.dll"))).unwrap();
    }
    for skin in ["Fair", "Pale", "Dark"] {
        setup.texture(&format!("OSkin\\{skin}\\femalebody_1.dds"));
    }
    let men = ["Big", "Thin", "Wide"]
        .map(|name| format!("<Preset name=\"{name}\" set=\"HIMBO Body\">{SLIDER}</Preset>"));
    let men = format!("<SliderPresets>{}</SliderPresets>", men.concat());
    setup.write(
        "CalienteTools/BodySlide/SliderPresets/men.xml",
        men.as_bytes(),
    );
    let dots = [1, 2, 3].map(|n| {
        json!({ "name": n.to_string(), "section": "Dot", "texture": "dot.dds", "area": "Body" })
    });
    setup.texture("actors\\character\\slavetats\\dot.dds");
    setup.write(
        "textures/actors/character/slavetats/dot.json",
        json!(dots).to_string().as_bytes(),
    );
    let rules = json!({ "rules": [
        { "name": "All", "who": {}, "presets": ["*"], "skins": ["*"], "paints": ["*"], "chance": 43 },
        { "name": "More", "who": {}, "paints": ["Dot: 3", "Dot: 2"], "chance": 100 },
    ] });
    let looks = |setup: &Setup| -> Vec<String> {
        let (_, plan) = setup.plan(&rules);
        let npcs = plan["npcs"].as_array().unwrap().iter();
        npcs.map(|npc| {
            let paints = npc["paints"].as_array().unwrap().iter();
            let paints: Vec<_> = paints.map(|paint| paint.as_str().unwrap()).collect();
            let [name, shape, skin] =
                ["name", "shape", "skin"].map(|key| npc[key].as_str().unwrap_or("none"));
            format!("{name}: {shape}, {skin}, {}", paints.join(" + "))
        })
        .collect()
    };
    let all = looks(&setup);
    let expected = [
        "OneA10: Slim, Fair, Dot: 3, by the rule \"More\"",
        "OneA11: Slim, Pale, Dot: 2, by the rule \"More\"",
        "OneA12: Strong, Rough, Dot: 3, by the rule \"More\"",
        "OneA13: Slim, Dark, Dot: 3, by the rule \"All\" + Dot: 2, by the rule \"More\"",
        "OneA14: Slim, Rough, Dot: 3, by the rule \"All\"",
        "OneA15: Slim, Rough, Dot: 3, by the rule \"All\" + Dot: 2, by the rule \"More\"",
        "OneA16: Strong, Fair, Dot: 3, by the rule \"All\" + Dot: 2, by the rule \"More\"",
        "OneA17: Strong, Fair, Dot: 3, by the rule \"All\"",
        "OneA1A: Wide, none, Dot: 2, by the rule \"More\"",
        "OneA1B: Wide, none, Dot: 2, by the rule \"All\" + Dot: 3, by the rule \"More\"",
        "OneA1C: Wide, none, Dot: 3, by the rule \"More\"",
        "OneA1D: Tall, none, Dot: 3, by the rule \"More\"",
        "OneA1E: Wide, none, Dot: 3, by the rule \"More\"",
    ];
    let once: Vec<_> = all.iter().filter(|one| one.starts_with("One")).collect();
    assert_eq!(once, expected.iter().collect::<Vec<_>>());
    let open = "one of Slim, Strong, one of Dark, Fair, Pale, Rough, one of Dot: 1, Dot: 2, Dot: 3, \
                by the rule \"All\", for 43 of 100 + one of Dot: 3, Dot: 2, by the rule \"More\"";
    for name in ["Guard", "SomeWoman"] {
        assert!(all.contains(&format!("{name}: {open}")), "{all:#?}");
    }

    // Another look for one of them is another shape, and nobody else has a new one. The page only
    // offers it where it can do something.
    let mut again = rules.clone();
    again["again"] = json!({ "0xA10~Skyrim.esm": 1, "0xA20~Skyrim.esm": 1 });
    let (_, plan) = setup.plan(&again);
    let npcs = plan["npcs"].as_array().unwrap();
    for (npc, before) in npcs.iter().zip(&all) {
        let (name, shape) = (npc["name"].as_str().unwrap(), npc["shape"].as_str());
        assert_eq!(npc["is_rolled"] == true, name.starts_with("One"), "{npc}");
        let is_same = before.starts_with(&format!("{name}: {},", shape.unwrap()));
        assert_eq!(is_same, name != "OneA10", "{before} {npc}");
    }
    let own = json!({ "rules": [{ "name": "Own", "who": {}, "presets": ["Slim"] }] });
    let (_, plan) = setup.plan(&own);
    assert_eq!(plan["npcs"][0].get("is_rolled"), None);

    // OBody NG and OSkin NG choose in their own way.
    setup.write("SKSE/Plugins/autoBodyAE.dll", b"");
    let first = |setup: &Setup| {
        looks(setup)
            .into_iter()
            .find(|one| one.starts_with("OneA10"))
    };
    let slim = "OneA10: one of Slim, Strong, Fair, Dot: 3, by the rule \"More\"";
    assert_eq!(first(&setup).as_deref(), Some(slim));
    setup.write("SKSE/Plugins/OSkin.dll", b"");
    let none =
        "OneA10: one of Slim, Strong, one of Dark, Fair, Pale, Rough, Dot: 3, by the rule \"More\"";
    assert_eq!(first(&setup).as_deref(), Some(none));
}

/// Most skin mods write over the same files, so Data only has those of one of them.
#[test]
fn a_skin_says_how_large_it_is() {
    let setup = Setup::new("a_skin_says_how_large_it_is", &[]);
    fs::remove_file(setup.0.data().join("SKSE/Plugins/OSkin.dll")).unwrap();
    let empty = |path: PathBuf, size: u64| {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::File::create(&path).unwrap().set_len(size).unwrap();
        path
    };
    // One skin is in the game already, and the other is still where its mod is.
    let women = "textures/actors/character/female";
    let [mut now, mut other] = [String::new(), String::new()];
    for file in ["femalebody_1", "femalehands_1", "femalehead"] {
        let place = format!("{women}/{file}.dds");
        empty(setup.0.data().join(&place), 900_000);
        let from = empty(setup.0.0.join(format!("library/{file}.dds")), 1_200_000);
        now += &format!("Now\t{place}\t\n");
        other += &format!("Other\t{place}\t{}\n", from.display());
    }
    let file = setup.0.0.join("skins.txt");
    fs::write(&file, now + &other).unwrap();
    let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
    program.arg("choices").arg(setup.0.data());
    let output = program.arg("--skins").arg(&file).output().unwrap();
    let choices: Value = serde_json::from_slice(&output.stdout).unwrap();
    let skins = choices["skins"].as_array().unwrap().iter();
    let sizes: Vec<_> = skins
        .map(|skin| (skin["name"].as_str().unwrap(), skin["megabytes"].as_u64()))
        .filter(|(_, size)| size.is_some())
        .collect();
    assert_eq!(sizes, [("Now", Some(2)), ("Other", Some(3))]);
}

#[test]
fn each_skin_mod_is_a_choice() {
    let game = npc(children(game()), 0xA11, "Khaj", WOMAN, CAT, &[]);
    let game = race(game, CAT, "KhajiitRace", false, PERSON);
    let game = race(game, VAMPIRE, "NordRaceVampire", false, PERSON);
    let game = npc(game, 0xA12, "Vamp", WOMAN, VAMPIRE, &[]);
    let plugins = [("Skyrim.esm", game.bytes())];
    let setup = Setup::new("each_skin_mod_is_a_choice", &plugins);
    for pack in ["Fair", "Rough"] {
        fs::remove_dir_all(setup.0.data().join(format!("textures/OSkin/{pack}"))).unwrap();
    }
    let oskin = setup.0.data().join("SKSE/Plugins/OSkin.dll");
    fs::remove_file(&oskin).unwrap();
    let list = setup.0.0.join("skins.txt");
    // The files of a mod, in Data or somewhere else.
    let files = |name: &str, in_data: bool, files: &[&str]| -> String {
        let line = |file: &&str| {
            let from = if in_data {
                String::new()
            } else {
                format!("/library/{name}/{file}")
            };
            format!("{name}\ttextures/Actors/Character/{file}.dds\t{from}\n")
        };
        files.iter().map(line).collect()
    };
    let whole = [
        "Female/FemaleBody_1",
        "female/femalehands_1",
        "female/femalehead",
    ];
    let normal = [
        "female/femalebody_1_msn",
        "female/femalehands_1_msn",
        "nordfemale/femalehead_msn",
    ];
    let of_men = ["male/malebody_1", "male/malehands_1", "male/malehead"];
    let of_cats = [
        "khajiitfemale/femalebody",
        "khajiitfemale/femalehands",
        "khajiitfemale/femalehead",
    ];
    let all = [
        files(
            "Pale",
            false,
            &[
                &whole[..],
                &normal,
                &[
                    "female/femalebody_1_s",
                    "childfemale/femalebody_1",
                    "male/malebody_1",
                ],
            ]
            .concat(),
        ),
        // No part of a skin alone, not even with all of its other kinds.
        files("Face", false, &[&whole[2..], &normal].concat()),
        files("No head", false, &whole[..2]),
        files("No hands", false, &[whole[0], whole[2]]),
        files("Men", false, &of_men),
        files("Cats", false, &of_cats),
        // One of its files is still the one in Data.
        files("Rosy (HD)", false, &whole[..2]) + &files("Rosy (HD)", true, &whole[2..]),
        files("Kids", false, &whole),
        // The same letters for a folder as the one above.
        files("Rosy [HD]", false, &whole),
        files("Now", true, &whole) + &files("Now", false, &of_men),
    ];
    fs::write(&list, all.concat()).unwrap();
    let ask = |what: &str, more: &[&str]| {
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
        program.arg(what).arg(setup.0.data()).arg(setup.0.list());
        let output = program
            .args(more)
            .arg("--skins")
            .arg(&list)
            .output()
            .unwrap();
        let json: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
        (output.status.code(), json)
    };
    let (_, choices) = ask("choices", &[]);
    let skin = |name: &str, sexes: &[&str]| {
        let skin =
            json!({ "name": name, "mod": name, "sexes": sexes, "fits": true, "kind": "other" });
        if name == "Cats" {
            let mut skin = skin;
            skin["kind"] = json!("khajiit");
            skin["by"] = json!(["its files"]);
            return skin;
        }
        skin
    };
    let mut now = skin("Now", &["female", "male"]);
    let expected = json!([
        skin("Pale", &["female"]),
        skin("Men", &["male"]),
        skin("Cats", &["female"]),
        skin("Rosy (HD)", &["female"]),
        skin("Rosy [HD]", &["female"]),
        now.clone(),
    ]);
    assert_eq!(choices["skins"], expected);

    let output = setup.0.0.join("output");
    let output = output.to_str().unwrap();
    let rules = setup.0.0.join("rules.json");
    let write = |rule: Value| {
        fs::write(&rules, rule.to_string()).unwrap();
        let (_, plan) = ask("write", &[rules.to_str().unwrap(), output, "--json"]);
        let list = format!("{output}/SKSE/Plugins/AtriumLooks.txt");
        (plan, fs::read_to_string(list).unwrap())
    };
    let one = |skins: &[&str]| json!({ "rules": [{ "name": "All", "skins": skins }] });
    let needed = |plan: &Value| -> Vec<(String, String)> {
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        let files = plan["files"].as_array().into_iter().flatten();
        files
            .map(|file| (text(&file["to"]), text(&file["from"])))
            .collect()
    };
    let (plan, text) = write(one(&["Pale"]));
    let of = |place: &str| format!("textures\\atrium looks\\pale\\{place}.dds");
    let [body, hands, head] = whole.map(|file| {
        (
            of(&file.to_lowercase().replace('/', "\\")),
            format!("/library/Pale/{file}"),
        )
    });
    // Without the normal map for all three parts it would be that of two skins. Here the head has
    // one for each people.
    let [body_msn, hands_msn, head_msn] = normal.map(|file| {
        (
            of(&file.replace('/', "\\")),
            format!("/library/Pale/{file}"),
        )
    });
    assert_eq!(
        needed(&plan),
        [body, body_msn, hands, hands_msn, head, head_msn]
    );
    assert!(
        !text.contains("_1_s.dds") && !text.contains("child"),
        "{text}"
    );
    let nord = format!(
        "nordfemale\\femalehead_msn.dds\t{}",
        of("nordfemale\\femalehead_msn")
    );
    assert!(lines(&text, "texture").contains(&&*nord), "{text}");
    // Only for women who are no Khajiit, and never for a child.
    assert!(look_of(&text, "A01").2 == ["Pale"] && look_of(&text, "A03").2 == ["Pale"]);
    // A vampire has another head, and it would not fit this body.
    for other in ["A02", "A11", "A12"] {
        assert!(text.contains(&format!("npc\t{other}\t-")), "{text}");
    }
    assert!(!text.contains("npc\tB"), "{text}");

    let shared = format!(
        "orcfemale\\femalebody_1.dds\t{}",
        of("female\\femalebody_1")
    );
    assert!(lines(&text, "texture").contains(&&*shared), "{text}");

    // The file that Data has needs no other place.
    let (plan, _) = write(one(&["Rosy*"]));
    assert_eq!(needed(&plan).len(), 2 + 3);
    let (plan, text) = write(one(&["Rosy (HD)"]));
    assert_eq!(needed(&plan).len(), 2);
    let head = "female\\femalehead.dds\ttextures\\actors\\character\\female\\femalehead.dds";
    assert!(lines(&text, "texture").contains(&head), "{text}");
    assert!(
        text.contains("\ttextures\\atrium looks\\rosy__hd_\\female\\femalebody_1.dds"),
        "{text}"
    );

    // Women wear this one already, and men do not.
    let (plan, text) = write(one(&["Now"]));
    assert_eq!(needed(&plan).len(), 3);
    assert!(!text.contains("female"), "{text}");
    assert_eq!(
        [look_of(&text, "A01").2, look_of(&text, "A02").2],
        [["Now"], ["Now"]]
    );
    fs::write(&list, files("Now", true, &whole)).unwrap();
    now["now"] = json!(true);
    now["sexes"] = json!(["female"]);
    assert_eq!(ask("choices", &[]).1["skins"], json!([now]));
    let everybody = json!({ "everybody": true, "work": false, "rules": [] });
    assert_eq!(lines(&write(everybody.clone()).1, "skin"), [""; 0]);
    let vampire = files(
        "Pale",
        false,
        &[&whole[..], &["female/femaleheadvampire"]].concat(),
    );
    fs::write(&list, vampire).unwrap();
    assert_eq!(look_of(&write(one(&["Pale"])).1, "A12").2, ["Pale"]);
    let of_a_man = [&whole[..], &of_men, &["male/maleheadvampire"]].concat();
    fs::write(&list, files("Pale", false, &of_a_man)).unwrap();
    assert!(write(one(&["Pale"])).1.contains("npc\tA12\t-"));
    // This pack changes no colors of the head.
    let pack = "OSkin\\Oak\\female\\female";
    for part in ["body_1", "head_msn"] {
        setup.texture(&format!("{pack}{part}.dds"));
    }
    assert_eq!(look_of(&write(one(&["Oak"])).1, "A12").2, ["Oak"]);
    fs::remove_dir_all(setup.0.data().join("textures/OSkin/Oak")).unwrap();
    fs::write(
        &list,
        files("Now", true, &whole) + &files("Pale", false, &whole),
    )
    .unwrap();
    assert_eq!(look_of(&write(everybody).1, "A01").2, ["Now", "Pale"]);

    // A pack with the same name counts first.
    setup.texture("OSkin\\Pale\\femalebody_1.dds");
    let skins = ask("choices", &[]).1["skins"].clone();
    let names = skins.as_array().unwrap().iter().map(|skin| &skin["name"]);
    assert_eq!(names.collect::<Vec<_>>(), ["Pale", "Now"]);
    fs::remove_dir_all(setup.0.data().join("textures/OSkin/Pale")).unwrap();

    // Without a page nobody would put the files there, and a line must be whole.
    assert_eq!(ask("write", &[rules.to_str().unwrap(), output]).0, Some(1));
    fs::write(&oskin, b"").unwrap();
    assert_eq!(ask("choices", &[]).1["skins"], json!([]));
    fs::remove_file(&oskin).unwrap();
    fs::write(&list, "Pale\ttextures/a.dds").unwrap();
    assert_eq!(ask("choices", &[]).0, Some(1));
}

/// OBody NG leaves their shape alone too, and OSkin NG gives them a skin.
#[test]
fn old_people_get_no_shape_by_chance() {
    let game = race(children(game()), 0x911, "ElderRace", false, PERSON);
    let game = race(game, 0x912, "ElderRaceVampire", false, PERSON);
    let game = npc(game, 0xA11, "Hilde", WOMAN, 0x911, &[]);
    let game = npc(game, 0xA12, "Elda", WOMAN, 0x911, &[]);
    let game = npc(game, 0xA13, "Vera", WOMAN, 0x912, &[]);
    let setup = full_with("old_people_get_no_shape", game);
    let rule = json!({ "name": "One", "who": { "npcs": ["Elda"] }, "presets": ["Slim"] });
    let (_, plan) = setup.plan(&json!({ "everybody": true, "rules": [rule] }));
    let people = plan["npcs"].as_array().unwrap().iter();
    let of = |name: &str| people.clone().find(|one| one["name"] == name).unwrap();
    let theirs = "old people keep theirs, unless you choose something else";
    for name in ["Hilde", "Vera"] {
        let one = of(name);
        assert_eq!(
            (&one["shape"], &one["shape_by"]),
            (&Value::Null, &json!(theirs))
        );
        let by = one["skin_by"].as_str().unwrap();
        assert!(by.starts_with("by chance, from General"), "{by}");
    }
    assert_eq!(of("Elda")["shape"], "Slim");
    let note = "2 people are old and keep their shape, unless you choose something else";
    let notes = plan["notes"].as_array().unwrap();
    assert!(notes.contains(&json!(note)), "{notes:?}");
    // Left to its own settings.
    let obody = setup
        .0
        .0
        .join("output/SKSE/Plugins/OBody/obody_includes/~Atrium looks.json");
    let obody: Value = serde_json::from_slice(&fs::read(obody).unwrap()).unwrap();
    let named = &obody["npcFormID"]["Skyrim.esm"];
    assert_eq!(named["000A12"], json!(["Slim"]));
    assert!(
        named["000A11"].is_null() && !named["000A01"].is_null(),
        "{named}"
    );

    let (_, plan) = setup.plan(&json!({ "rules": [rule] }));
    assert!(!plan["notes"].to_string().contains("Old people"), "{plan}");
}

/// Nothing here is made for the body UBE, so whoever has it stays as they are.
#[test]
fn the_races_of_ube_stay_as_they_are() {
    let game = race(children(game()), 0x910, "00UBE_NordRace", false, PERSON);
    let game = npc(game, 0xA11, "Runa", WOMAN, 0x910, &[]);
    let setup = full_with("the_races_of_ube_stay_as_they_are", game);
    let rule = json!({ "name": "All", "presets": ["Slim"], "skins": ["Fair"], "paints": ["Leaf"] });
    let named = json!({ "name": "Runa", "who": { "npcs": ["Runa"] }, "presets": ["Slim"] });
    let (_, text, list) = setup.list(json!([rule, named]));
    assert!(list.contains("npc\tA11\t-\n"), "{list}");
    assert!(list.contains("npc\tA01\t0\n"), "{list}");
    assert!(text.contains("1 person has the body UBE."), "{text}");
    let (_, text, _) = full("the_races_of_ube_are_not_there").list(json!([rule]));
    assert!(!text.contains("UBE"), "{text}");
}

#[test]
fn other_tools_for_shapes_are_named() {
    let setup = full("other_tools_for_shapes_are_named");
    setup.write("SKSE/Plugins/AtriumLooks.dll", b"");
    setup.write("SKSE/Plugins/skee64.dll", b"");
    setup.write("SKSE/Plugins/bodychangeng.dll", b"");
    setup.write("SKSE/Plugins/DynamicPhysique.dll", b"");
    let (_, text, _) = setup.list(json!([{ "name": "All", "presets": ["Slim"] }]));
    assert!(
        text.contains("Body Change NG and Dynamic Physique can change"),
        "{text}"
    );
    assert!(!text.contains("1.7"), "{text}");
    // They do not matter without a shape. Paints have a limit of their own.
    let (_, text, _) = setup.list(json!([{ "name": "All", "paints": ["Leaf"] }]));
    assert!(!text.contains("Body Change NG"), "{text}");
    assert!(!text.contains("1.7"), "{text}");
    for (version, is_said) in [("1.6.1170.0", false), ("1.7.104.0", true), ("odd", false)] {
        setup.skyrim(version);
        let rules = json!([{ "name": "All", "paints": ["Leaf"] }]);
        let (_, text, list) = setup.list(rules.clone());
        assert_eq!(text.contains("Skyrim 1.7"), is_said, "{version}: {text}");
        // Nobody is shown with one that the game does not give. The list keeps it for later.
        let (_, plan) = setup.plan(&json!({ "rules": rules }));
        let mut all = plan["npcs"].as_array().unwrap().iter();
        assert_eq!(all.all(|npc| npc["paints"] == json!([])), is_said);
        assert_eq!(text.contains("a tattoo for 0"), is_said, "{text}");
        assert!(list.contains("paint\tLeaf\n"), "{list}");
    }
}

const FOLLOWS: u32 = 0x5C84D;
const CAT: u32 = 0x908;
const VAMPIRE: u32 = 0x909;

/// Whom the user leaves alone gets nothing from us, also not by the settings for other mods.
#[test]
fn people_who_never_change_and_followers_are_left_out() {
    let follower = [link("SNAM", FOLLOWS), text("FULL", "Hulda")];
    let game = npc(children(game()), 0xA11, "Hulda", WOMAN, NORD, &follower);
    let game = game.record("FACT", FOLLOWS, "PotentialFollowerFaction", &[]);
    let setup = full_with("people_who_never_change_and_followers", game);
    let rule = json!({ "name": "All", "presets": ["Slim"], "skins": ["Fair"], "paints": ["Leaf"] });
    let with = |people: Value| json!({ "rules": [rule], "people": people });
    let gets = |list: &str, id: &str| {
        let line = list
            .lines()
            .find(|line| line.starts_with(&format!("npc\t{id}\t")));
        !line.expect(list).ends_with("\t-")
    };

    // Without a word about people, followers are left out.
    let (_, said, list) = setup.list(json!([rule]));
    assert!(!gets(&list, "A11") && gets(&list, "A01"), "{list}");
    let line = "1 person stays as they are, since they can follow you and Followers is off";
    assert!(said.contains(line) && !said.contains("You chose"), "{said}");
    // Nothing is said of her if no rule is about her.
    let men = json!({ "name": "Men", "who": { "sex": "male" }, "presets": ["Slim"] });
    assert!(!setup.list(json!([men])).1.contains("follow you"));
    // What is chosen for one of them alone counts all the same, and nothing else does.
    let who = json!({ "npcs": ["0xA11~Skyrim.esm"] });
    let alone = json!({ "name": "Hulda", "who": who, "presets": ["Slim"] });
    let (_, said, list) = setup.list(json!({ "heights": 5, "rules": [alone, rule] }));
    let line = list.lines().find(|line| line.starts_with("npc\tA11\t"));
    let number = line.and_then(|line| line.split('\t').nth(2)).unwrap();
    let looks: Vec<_> = list.split("\nlook\t").skip(1).collect();
    let look = looks[number.parse::<usize>().expect(&list)];
    let first = look.lines().next().unwrap();
    assert!(!first.ends_with("\t-".repeat(2).as_str()), "{list}");
    let all = look.split("\nplugin").next().unwrap();
    assert!(!all.contains("paints") && !all.contains("height"), "{list}");
    assert!(!said.contains("follow you"), "{said}");
    // OSkin NG does not ask who can follow, so its file names her before the rule with a skin.
    let oskin = fs::read_to_string(setup.output("OSkin")).unwrap();
    let oskin: Value = serde_json::from_str(&oskin).unwrap();
    let stay = &oskin["skinRules"]["Atrium: stay as they are"]["npcFormID"]["Skyrim.esm"];
    assert!(
        stay.as_array().unwrap().contains(&json!("000A11")),
        "{oskin}"
    );
    let (_, said, list) = setup.list(with(json!({ "followers": true })));
    assert!(gets(&list, "A11") && gets(&list, "A01"), "{list}");
    assert!(!said.contains("follow you"), "{said}");

    // A child stays a child, and an ID of a mod that is gone is no fault.
    let never = json!(["0xa01~skyrim.esm", "0xB01~Skyrim.esm", "0x801~Gone.esp"]);
    let people = json!({ "never": never, "followers": true });
    let (_, said, list) = setup.list(with(people.clone()));
    assert!(gets(&list, "A11") && !gets(&list, "A01"), "{list}");
    assert!(gets(&list, "A03") && !list.contains("B01"), "{list}");
    let line = "1 person never changes, as you chose";
    assert!(said.contains(line), "{said}");

    // The settings for the two other mods count for all but them.
    let of_user =
        json!({ "npcFormID": { "Skyrim.esm": { "000A01": ["Other"], "000A11": ["Other"] } } });
    let main = "SKSE/Plugins/OBody_presetDistributionConfig.json";
    setup.write(main, of_user.to_string().as_bytes());
    let (_, said, list) = setup.list(json!({ "rules": [], "people": people }));
    assert!(gets(&list, "A11") && !gets(&list, "A01"), "{said}{list}");
    setup.write(main, b"{}");
    let ids = json!({ "Skyrim.esm": ["A01", "A11"] });
    let skins = json!({ "skinRules": { "A": { "npcFormID": ids, "skins": ["Fair"] } } });
    setup.write(
        "SKSE/Plugins/OSkin_skinDistributionConfig.json",
        skins.to_string().as_bytes(),
    );
    let (_, said, list) = setup.list(json!({ "rules": [], "people": people }));
    assert!(gets(&list, "A11") && !gets(&list, "A01"), "{said}{list}");
}

/// The whole answer is the same before and after a deploy.
#[test]
fn files_that_are_not_deployed_yet_count_as_if_they_were() {
    let game = children(game())
        .record(
            "ARMA",
            0xD01,
            "",
            &[link("RNAM", NORD), text("MOD3", "Clothes\\a.nif")],
        )
        .record(
            "ARMO",
            0xD11,
            "Coat",
            &[field("BOD2", &numbers(&[4, 0])), link("MODL", 0xD01)],
        );
    let setup = full_with("over", game);
    let own = Made::new(LIGHT, &["Skyrim.esm"]);
    let own = npc(own, 0x0100_0812, "Gerda", WOMAN, NORD, &[]);
    let own = npc(own, 0x0100_0813, "Kid", WOMAN, CHILD, &[]);
    let settings = |npc: &str, preset: &str| {
        let who = json!({ "Skyrim.esm": { npc: [preset] } });
        json!({ "npcFormID": who }).to_string().into_bytes()
    };
    let bodygen = "meshes/actors/character/BodyGenData/Skyrim.esm";
    let mix = json!({ "skinMixes": { "Mix": { "base": "Linked" } } }).to_string();
    for (file, bytes) in [
        ("Gerda.esp", own.bytes()),
        (
            "Coats_DISTR.ini",
            b"Item = 0xD11~Skyrim.esm|Anna\n".to_vec(),
        ),
        ("meshes/clothes/a.nif", Mesh { morphs: "", ..BODY }.bytes()),
        (
            "SKSE/Plugins/OBody_presetDistributionConfig.json",
            settings("000A02", "Tall"),
        ),
        (
            "SKSE/Plugins/OBody/obody_includes/More.json",
            settings("000A01", "Strong"),
        ),
        (
            "SKSE/Plugins/OSkin/oskin_packs/Linked.json",
            br#"{"folder": "Far"}"#.to_vec(),
        ),
        (
            "SKSE/Plugins/OSkin/oskin_includes/Mix.json",
            mix.into_bytes(),
        ),
        ("textures/Far/femalebody_1.dds", b"DDS ".to_vec()),
        (
            "SKSE/Plugins/skee64.ini",
            b"[Features]\nbEnableBodyGen=1".to_vec(),
        ),
        (
            &format!("{bodygen}/templates.ini"),
            b"Big=Arms@1.0".to_vec(),
        ),
        (
            &format!("{bodygen}/morphs.ini"),
            b"Skyrim.esm|A03=Big".to_vec(),
        ),
        ("SKSE/Plugins/DynamicPhysique.dll", Vec::new()),
    ] {
        setup.write(file, &bytes);
    }
    let rules = json!([{
        "name": "All", "presets": ["*"], "skins": ["*"], "paints": ["*"]
    }]);
    let deployed = setup.list(rules.clone());
    let (_, text, list) = &deployed;
    for part in [
        "skin\tLinked",
        "skin\tMix",
        "Leaf",
        "Moss",
        "Stone",
        "Sea: Wave",
    ] {
        assert!(list.contains(part), "{part} in {list}");
    }
    let bodygen = "1 person keeps the shape that another mod gives them";
    for part in [bodygen, "Coat: 2", "Dynamic Physique"] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert_eq!(lines(list, "end"), ["5"]);

    // The library names a file only by its content.
    let library = setup.0.0.join("library");
    fs::create_dir(&library).unwrap();
    let data = setup.0.data();
    let (mut folders, mut over) = (vec![data.clone()], String::new());
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let file = entry.unwrap().path();
            let path = file.strip_prefix(&data).unwrap().to_str().unwrap();
            // Of BodySlide, only presets count before their deploy.
            let stays = path.starts_with("CalienteTools") && !path.contains("SliderPresets");
            if file.is_dir() {
                folders.push(file);
            } else if path != "Skyrim.esm" && !stays {
                let place = library.join(over.lines().count().to_string());
                fs::rename(&file, &place).unwrap();
                over += &format!("{path}\t{}\n", place.display());
            }
        }
    }
    let before = setup.list(rules.clone());
    assert_ne!(before.2, deployed.2);
    // These will be gone, or have other content.
    for (file, bytes) in [
        ("OBodyNGWeight.dll", &b""[..]),
        ("OBody/obody_includes/Old.json", b"damaged"),
        ("OSkin/oskin_packs/Old.json", b"damaged"),
    ] {
        setup.write(&format!("SKSE/Plugins/{file}"), bytes);
        over += &format!("skse\\Plugins/{file}\t\n");
    }
    setup.texture("OSkin\\Old\\femalebody_1.dds");
    over += "textures/OSkin/Old/femalebody_1.dds\t\n";
    // Of a body mod that was turned off.
    let bodyslide = "CalienteTools/BodySlide";
    let gone = br#"<SliderPresets><Preset name="Gone" set="CBBE Body"><SetSlider name="Waist" size="big" value="50"/></Preset></SliderPresets>"#;
    setup.write(&format!("{bodyslide}/SliderPresets/Gone.xml"), gone);
    setup.write(&format!("{bodyslide}/SliderPresets/a.xml"), gone);
    over += &format!("{bodyslide}/SliderPresets/Gone.xml\t\n");
    setup.write("Coats_DISTR.ini", b"Item = 0xD11~Skyrim.esm|Celann");
    setup.write("SKSE/Plugins/skee64.ini", b"[Features]\nbEnableBodyGen=0");
    setup.write("Gerda.esp", &Made::new(LIGHT, &["Skyrim.esm"]).bytes());
    fs::write(setup.0.0.join("over.txt"), over).unwrap();
    assert_eq!(setup.list(rules), deployed);
}

/// The page opens the tool that can repair it, at the setting.
#[test]
fn settings_of_racemenu_that_stop_it_are_named() {
    let setup = full("settings_of_racemenu");
    let problems = |ini: &str, rules: Value| -> (i32, Vec<(String, Value)>) {
        setup.write("SKSE/Plugins/skee64.ini", ini.as_bytes());
        let (code, plan) = setup.plan(&rules);
        let all = plan["problems"].as_array().unwrap().iter();
        let all = all.filter(|one| !one["open"].is_null());
        let all = all.map(|one| (one["title"].as_str().unwrap().into(), one["open"].clone()));
        (code, all.collect())
    };
    let shapes = || json!({ "rules": [{ "name": "All", "presets": ["Slim"] }] });
    let paint = |name: &str| json!({ "rules": [{ "name": "All", "paints": [name] }] });
    let setting = |title: &str, at: &str| {
        let open = json!({ "kind": "settings", "at": at });
        (2, vec![(title.to_owned(), open)])
    };
    let nothing = (0, Vec::new());
    let no_shapes = "[Features]\nbEnableBodyMorph=0\nbEnableFaceOverlays=0\n";
    let expected = setting("RaceMenu changes no shapes", "bEnableBodyMorph");
    assert_eq!(problems(no_shapes, shapes()), expected);
    let player = json!({ "rules": [], "player": "Slim" });
    assert_eq!(problems(no_shapes, player), expected);
    // "Leaf" is for the body and the hands, and "Line" for the face.
    assert_eq!(problems(no_shapes, paint("Leaf")), nothing);
    let expected = setting("RaceMenu shows no tattoos on faces", "bEnableFaceOverlays");
    assert_eq!(problems(no_shapes, paint("Line")), expected);
    let expected = setting("RaceMenu shows no tattoos on faces", "bFaceOverlays");
    assert_eq!(
        problems("[Hooks]\nbFaceOverlays=0", paint("Line")),
        expected
    );
    let no_paints = "[Features]\nbEnableOverlays=0\n[Overlays/Hands]\niNumOverlays=0\n";
    let expected = setting("RaceMenu shows no tattoos", "bEnableOverlays");
    assert_eq!(problems(no_paints, paint("Leaf")), expected);
    assert_eq!(problems(no_paints, shapes()), nothing);
    let mut for_nobody = paint("Leaf");
    for_nobody["rules"][0]["who"] = json!({ "npcs": ["Dora"] });
    assert_eq!(problems(no_paints, for_nobody), nothing);
    let no_hands = "[Overlays/Body]\niNumOverlays=1\n[Overlays/Hands]\niNumOverlays=0\n\
        [Overlays/Face]\niNumOverlays=0\n";
    let title = "RaceMenu shows no tattoos on hands";
    let expected = setting(title, "iNumOverlays:Overlays/Hands");
    assert_eq!(problems(no_hands, paint("Leaf")), expected);
}
