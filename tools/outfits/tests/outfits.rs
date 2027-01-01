//! Runs the program on made-up slider sets. `stand_in` takes the place of BodySlide.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

/// A body that is a cube, from the tests of NPC looks.
#[allow(dead_code)]
#[path = "../../looks/tests/setup/cube.rs"]
mod cube;
#[allow(dead_code)]
#[path = "../../looks/tests/setup/mesh.rs"]
mod mesh;

#[allow(dead_code)]
#[path = "../src/blocks.rs"]
mod blocks;
#[allow(dead_code)]
#[path = "../src/nif.rs"]
mod nif;

/// The files of a build as Atrium's library has them: the same files under other names, and nobody
/// may write into them.
struct Library(Vec<(PathBuf, Vec<u8>)>);

impl Library {
    fn of(data: &Data) -> Self {
        let folder = data.0.join("blobs");
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let (mut folders, mut all) = (vec![data.output().join("meshes")], Vec::new());
        while let Some(next) = folders.pop() {
            for entry in fs::read_dir(next).unwrap() {
                let file = entry.unwrap().path();
                if file.is_dir() {
                    folders.push(file);
                    continue;
                }
                let blob = folder.join(all.len().to_string());
                fs::hard_link(&file, &blob).unwrap();
                all.push((blob, fs::read(&file).unwrap()));
            }
        }
        Self(all)
    }

    /// How many files it has, all of them as they were.
    fn is_whole(&self) -> usize {
        for (blob, before) in &self.0 {
            assert!(fs::read(blob).unwrap() == *before);
        }
        self.0.len()
    }

    /// As Atrium keeps them.
    fn protect(&self) {
        for (blob, _) in &self.0 {
            let mut rights = fs::metadata(blob).unwrap().permissions();
            rights.set_readonly(true);
            fs::set_permissions(blob, rights).unwrap();
        }
    }
}

/// A Data folder that goes when the test ends.
struct Data(PathBuf);

impl Drop for Data {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const BODY: &str = "meshes\\actors\\character\\character assets";

fn set(name: &str, path: &str, file: &str) -> String {
    format!(
        "<SliderSet name=\"{name}\"><DataFolder>x</DataFolder><OutputPath>{path}</OutputPath>\
         <OutputFile GenWeights=\"true\">{file}</OutputFile><Slider name=\"Arms\"/></SliderSet>"
    )
}

/// With a slider that no body has.
fn strange(name: &str, path: &str, file: &str) -> String {
    set(name, path, file).replace("Arms", "Fringe")
}

/// One of its three sliders is one of the body.
fn both(name: &str, path: &str, file: &str) -> String {
    let more = "<Slider name=\"Arms\"/><Slider name=\"Fringe\"/><Slider name=\"Hem\"/>";
    set(name, path, file).replace("<Slider name=\"Arms\"/>", more)
}

fn preset(name: &str, group: &str) -> String {
    format!(
        "<Preset name=\"{name}\" set=\"x\"><Group name=\"{group}\"/>\
         <SetSlider name=\"Arms\" size=\"big\" value=\"4\"/></Preset>"
    )
}

/// Has something that this does not build itself.
fn by_body_slide(set: &str) -> String {
    set.replace("<OutputFile ", "<RemovedSlider name=\"x\"/><OutputFile ")
}

fn finish(mut command: Command) -> (i32, String) {
    let output = command.output().unwrap();
    let text = [output.stdout, output.stderr].concat();
    (
        output.status.code().unwrap(),
        String::from_utf8(text).unwrap(),
    )
}

impl Data {
    /// CBBE and 3BA with one preset, as most people have it.
    fn new(test: &str) -> Self {
        // Two tests in one folder only fail if they run at the same moment.
        static ALL: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
        let is_new = ALL.lock().unwrap().insert(test.into());
        assert!(is_new, "Another test has the folder {test} too");
        let data = Self(
            Path::new(env!("CARGO_TARGET_TMPDIR"))
                .join(test)
                .join("Data"),
        );
        // With the output of the last run.
        let _ = fs::remove_dir_all(data.0.parent().unwrap());
        data.sets("CBBE", &[set("CBBE Body", BODY, "femalebody")]);
        data.sets("3BA", &[set("CBBE 3BBB Body Amazing", BODY, "femalebody")]);
        data.presets(&[preset("Mine", "3BA")]);
        data
    }

    fn write(&self, file: &str, text: &str) {
        let file = self.0.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn body_slide(&self, file: &str, text: &str) {
        self.write(&format!("CalienteTools/BodySlide/{file}"), text);
    }

    fn sets(&self, file: &str, sets: &[String]) {
        let text = format!(
            "<SliderSetInfo version=\"1\">{}</SliderSetInfo>",
            sets.concat()
        );
        self.body_slide(&format!("SliderSets/{file}.osp"), &text);
    }

    fn presets(&self, presets: &[String]) {
        let text = format!("<SliderPresets>{}</SliderPresets>", presets.concat());
        self.body_slide("SliderPresets/all.xml", &text);
    }

    fn group(&self, group: &str, members: &[&str]) {
        let members: String = members
            .iter()
            .map(|m| format!("<Member name=\"{m}\"/>"))
            .collect();
        let text =
            format!("<SliderGroups><Group name=\"{group}\">{members}</Group></SliderGroups>");
        self.body_slide(&format!("SliderGroups/{group}.xml"), &text);
    }

    fn command(&self, command: &str) -> Command {
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-outfits"));
        program.arg(command).arg(&self.0);
        program
    }

    fn run(&self, command: &str, more: &[&str]) -> (i32, String) {
        let mut command = self.command(command);
        command.args(more);
        finish(command)
    }

    fn own_groups(&self) -> PathBuf {
        self.0
            .join("CalienteTools/BodySlide/SliderGroups/Atrium build.xml")
    }

    fn output(&self) -> PathBuf {
        self.0.parent().unwrap().join("Body output")
    }

    /// What a page gets.
    fn json(&self) -> String {
        let (_, text) = self.run("plan", &[self.output().to_str().unwrap(), "--json"]);
        text.trim().to_owned()
    }

    /// Why each outfit has to be built, sorted by their names. Nothing for those that do not.
    fn reasons(&self) -> Vec<String> {
        let json = self.json();
        let (_, pieces) = json.split_once("\"pieces\":[").unwrap();
        let (pieces, _) = pieces.split_once(']').unwrap();
        let all = pieces.split("\"why\":\"").skip(1);
        all.map(|rest| rest.split('"').next().unwrap().to_owned())
            .collect()
    }

    /// Why a set was chosen for a mesh with this in its path.
    fn why(&self, name: &str) -> String {
        let text = self.json();
        let choices = text.split_once("\"choices\":").unwrap().1;
        let choice = choices
            .split_once(&format!("\\{name}"))
            .expect("no such choice")
            .1;
        let why = choice.split_once("\"why\":").unwrap().1;
        why.split_once("},\"sets\"").unwrap().0.to_owned()
    }

    /// The file for `--mods`. Each line has a file beside the slider sets, a tab and its mod.
    fn mods(&self, lines: &[&str]) -> String {
        let folder = "CalienteTools/BodySlide/SliderSets/";
        let line = |line: &&str| match line.strip_prefix("../") {
            Some(line) => format!("{}{line}\r\n", folder.replace("SliderSets/", "")),
            None => format!("{folder}{line}\n"),
        };
        let file = self.0.with_file_name("mods");
        fs::write(&file, lines.iter().map(line).collect::<String>()).unwrap();
        file.to_str().unwrap().to_owned()
    }

    /// Builds with the stand-in, which writes down its arguments and makes the meshes in `makes`.
    fn build(&self, makes: &[&str], more: &[&str]) -> (i32, String, String) {
        let _ = fs::remove_dir_all(self.output());
        self.build_again(makes, more)
    }

    /// The same with the meshes of the last build in the output folder.
    fn build_again(&self, makes: &[&str], more: &[&str]) -> (i32, String, String) {
        let (output, calls) = (self.output(), self.output().with_file_name("calls"));
        let _ = fs::remove_file(&calls);
        let makes: Vec<_> = makes
            .iter()
            .map(|m| output.join(m).to_str().unwrap().to_owned())
            .collect();
        let mut command = self.stand_in();
        command.args(more).env("STAND_IN_MAKES", makes.join("\n"));
        let (code, text) = finish(command);
        (code, text, fs::read_to_string(calls).unwrap_or_default())
    }

    /// A build with the stand-in.
    fn stand_in(&self) -> Command {
        let calls = self.output().with_file_name("calls");
        let program = Path::new(env!("CARGO_BIN_EXE_atrium-outfits"))
            .with_file_name("examples")
            .join(format!("stand_in{}", env::consts::EXE_SUFFIX));
        let mut command = self.command("build");
        command.arg(self.output()).arg("--bodyslide").arg(program);
        command
            .env("STAND_IN_CALLS", &calls)
            .env("STAND_IN_CONFIG", calls.with_file_name("config"))
            .env("STAND_IN_MAKES", "");
        command
    }

    /// The members of the group for a body, after a build.
    fn chosen(&self, body: &str) -> Vec<String> {
        let text = fs::read_to_string(self.own_groups()).unwrap();
        let start = format!("<Group name=\"Atrium build {body}\">");
        let Some((_, group)) = text.split_once(&start) else {
            return Vec::new();
        };
        let group = group.split_once("</Group>").unwrap().0;
        let names = group.split('"').skip(1).step_by(2);
        names.map(str::to_owned).collect()
    }
}

#[test]
fn each_mesh_gets_the_set_for_the_installed_body() {
    let data = Data::new("each_mesh");
    data.sets("HIMBO", &[set("HIMBO Body", BODY, "malebody")]);
    data.sets(
        "Armor",
        &[
            set("Iron CBBE", "meshes\\iron", "cuirass"),
            set("Iron BHUNP", "meshes/Iron/", "Cuirass"),
            set("Iron 3BA", "Meshes\\Iron", "Cuirass"),
            set("Iron HIMBO", "meshes\\iron\\m", "cuirass"),
            set("Steel CBBE", "meshes\\steel", "cuirass"),
            set("Silk BHUNP", "meshes\\silk", "robe"),
            strange("Nobody knows", "meshes\\nobody", "robe"),
            strange("Any hat", "meshes\\nobody", "hat"),
            both("Half known", "meshes\\half", "robe"),
            set("From the group", "meshes\\group", "robe"),
        ],
    );
    data.group("BHUNP 3BBB", &["From the group"]);
    data.presets(&[preset("Mine", "3BA"), preset("Strong", "HIMBO")]);

    let (code, text, _) = data.build(&[], &[]);
    assert_eq!(code, 2, "{text}");
    let women = [
        "CBBE 3BBB Body Amazing",
        "Half known",
        "Iron 3BA",
        "Any hat",
        "Nobody knows",
        "Steel CBBE",
    ];
    assert_eq!(data.chosen("3BA"), women);
    assert_eq!(data.chosen("HIMBO"), ["HIMBO Body", "Iron HIMBO"]);
    assert!(
        text.contains("Nobody knows: your shape does not change it, since it was not made for"),
        "{text}"
    );
    assert!(
        text.contains("Half known: its files do not say which body it is for"),
        "{text}"
    );
    // No body matters for it.
    assert!(!text.contains("Any hat: "), "{text}");
    assert!(text.contains("meshes\\silk\\robe: Silk BHUNP"), "{text}");
    assert!(
        text.contains("meshes\\group\\robe: From the group"),
        "{text}"
    );
}

#[test]
fn a_mesh_with_a_twin_for_women_is_for_men() {
    let data = Data::new("twins");
    let rags = |name: &str| set(name, "Meshes\\Prisoner", name);
    let all = ["Rags", "Rags_f", "Hood", "HoodF", "Mask", "Masks"].map(rags);
    data.sets("Rags", &all);
    let women = ["CBBE 3BBB Body Amazing", "HoodF", "Mask", "Masks", "Rags_f"];

    // Without a body for men, theirs stay as they are.
    data.build(&[], &[]);
    assert_eq!(data.chosen("3BA"), women);
    data.sets("HIMBO", &[set("HIMBO Body", BODY, "malebody")]);
    data.build(&[], &[]);
    assert_eq!(data.chosen("3BA"), women);
    assert_eq!(data.chosen("HIMBO"), ["HIMBO Body", "Hood", "Rags"]);
}

#[test]
fn nothing_for_children_is_ever_built() {
    let data = Data::new("children");
    data.sets(
        "Armor",
        &[
            set("Dress CBBE 3BA (Child)", "meshes\\a", "dress"),
            // The same mesh under a harmless name.
            set("Dress 3BA", "meshes\\a", "dress"),
            set("Clothes 3BA", "meshes\\clothes\\childrenclothes", "torso"),
            set("Tunic 3BA", "meshes\\b", "tunic"),
            set("Robe 3BA", "meshes\\c", "robe"),
        ],
    );
    data.sets("Kids", &[set("Shirt 3BA", "meshes\\d", "shirt")]);
    data.group("Teen Outfits", &["Tunic 3BA"]);
    // Not even a choice of the user brings one back.
    data.body_slide(
        "BuildSelection.xml",
        "<BuildSelection><OutputChoice path=\"meshes\\a\\dress\" choice=\"Dress 3BA\"/>\
         </BuildSelection>",
    );
    let (_, text, _) = data.build(&[], &["--body", "3BA", "--preset", "Mine"]);
    assert_eq!(data.chosen("3BA"), ["CBBE 3BBB Body Amazing", "Robe 3BA"]);
    for mesh in ["a\\dress", "childrenclothes\\torso", "b\\tunic", "d\\shirt"] {
        assert!(text.contains(mesh), "{mesh} is not listed: {text}");
    }
}

#[test]
fn one_of_two_bodies_is_taken_if_they_do_not_belong_together() {
    let data = Data::new("two_bodies");
    assert!(data.json().contains("\"automatic\":[null,null]"));
    data.sets(
        "BHUNP",
        &[set("BHUNP 3BBB Advanced Ver 4", BODY, "femalebody")],
    );
    let (code, text) = data.run("plan", &[]);
    assert!(code == 0 && text.contains("3BA: 1 sets"), "{text}");
    let all = "Several bodies are installed. Another one with --body:\n  3BA\n  BHUNP\n";
    assert!(text.contains(all), "{text}");
    // Nothing tells which one.
    let own = "\"automatic\":[{\"name\":\"3BA\",\"why\":null},null]";
    assert!(data.json().contains(own), "{}", data.json());
    // The one of the mod that wins.
    let mods = data.mods(&["CBBE.osp\tCBBE", "3BA.osp\tThree", "bhunp.osp\tHunt"]);
    let (_, text) = data.run("plan", &["--mods", &mods, "--json"]);
    // CBBE is only there because 3BA needs it.
    data.mods(&["3BA.osp\tThree", "bhunp.osp\tHunt", "CBBE.osp\tCBBE"]);
    assert_eq!(data.run("plan", &["--mods", &mods, "--json"]).1, text);
    let own = "{\"name\":\"BHUNP\",\"why\":\"From Hunt, the last of these mods in your list\"}";
    assert!(
        text.contains(own) && text.contains("\"body\":\"BHUNP\""),
        "{text}"
    );

    let (code, text) = data.run("plan", &["--mods", &mods, "--body", "3ba"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("3BA: 1 sets with the preset \"Mine\""),
        "{text}"
    );
    assert_eq!(data.run("plan", &["--body", "Oak"]).0, 1);

    // The mod of that body is gone, and Atrium still has the old answer.
    fs::remove_file(data.0.join("CalienteTools/BodySlide/SliderSets/3BA.osp")).unwrap();
    fs::remove_file(data.0.join("CalienteTools/BodySlide/SliderSets/CBBE.osp")).unwrap();
    let (code, text) = data.run("plan", &["--body", "3BA"]);
    assert!(code == 0 && text.contains("BHUNP: 1 sets"), "{text}");
}

#[test]
fn cbbe_with_physics_is_still_cbbe() {
    let data = Data::new("cbbe_smp");
    fs::remove_file(data.0.join("CalienteTools/BodySlide/SliderSets/3BA.osp")).unwrap();
    let own = ["CBBE Body", "CBBE Body Physics", "CBBE Body SMP (3BBB)"];
    data.sets("CBBE", &own.map(|name| set(name, BODY, "femalebody")));
    data.presets(&[preset("Mine", "CBBE")]);
    let dresses = ["Dress (CBBE 3BA)", "Dress (CBBE SMP 3BBB)"];
    data.sets(
        "Dress",
        &dresses.map(|name| set(name, "meshes\\dress", "dress")),
    );
    data.build(&[], &[]);
    let chosen = data.chosen("CBBE");
    assert!(
        chosen.contains(&dresses[1].to_string()) && chosen.len() == 2,
        "{chosen:?}"
    );
}

#[test]
fn knows_both_shapes_of_coco() {
    let data = Data::new("coco");
    for file in ["CBBE", "3BA"] {
        fs::remove_file(
            data.0
                .join(format!("CalienteTools/BodySlide/SliderSets/{file}.osp")),
        )
        .unwrap();
    }
    data.sets(
        "Dress",
        &[
            set("Dress CBBE 3BBB", "meshes\\dress", "dress"),
            set("Dress UUNP", "meshes\\dress", "dress"),
            // Its maker also makes clothing. That is for the body that it names.
            set("[COCO] Robe CBBE", "meshes\\robe", "robe"),
        ],
    );
    data.presets(&[preset("Mine", "COCO Body"), preset("Other", "HIMBO")]);
    for (name, body, clothing) in [
        (
            "[COCO 3BBB V6]Body_A",
            "COCO (CBBE)",
            &["Dress CBBE 3BBB", "[COCO] Robe CBBE"][..],
        ),
        ("[COCO 3BBB V6]Body_B", "COCO (UNP)", &["Dress UUNP"]),
        (
            "[COCO]3Bsmp_BodyV4_A",
            "COCO (CBBE)",
            &["Dress CBBE 3BBB", "[COCO] Robe CBBE"],
        ),
        ("[COCO]body_B_v3", "COCO (UNP)", &["Dress UUNP"]),
        ("COCO UUNP Body", "COCO (UNP)", &["Dress UUNP"]),
    ] {
        data.sets("COCO", &[set(name, BODY, "femalebody")]);
        data.build(&[], &[]);
        let mut chosen = data.chosen(body);
        chosen.retain(|set| set != name);
        assert_eq!(chosen, clothing, "{name}");
    }

    // With another body, the word means nothing.
    let data = Data::new("coco_clothing");
    data.sets("Suit", &[set("[COCO] Suit B 3BA", "meshes\\suit", "suit")]);
    data.presets(&[preset("Mine", "3BA"), preset("Other", "COCO Body")]);
    let (code, text) = data.run("plan", &[]);
    assert!(
        code == 0 && text.contains("3BA: 2 sets with the preset \"Mine\""),
        "{text}"
    );
}

#[test]
fn says_which_body_it_does_not_know() {
    let data = Data::new("unknown_body");
    data.sets("Oak", &[set("Oak Nude", BODY, "malebody")]);
    data.sets("Armor", &[set("Armor for men", "meshes\\armor", "armor")]);
    let (code, text) = data.run("plan", &[]);
    assert!(
        code == 0
            && text.contains("this body is not known")
            && text.contains("--body:\n  Oak Nude\n"),
        "{text}"
    );
    assert!(data.json().contains("\"unknownBodies\":[\"Oak Nude\"]"));
    // Whoever knows better can say so.
    data.presets(&[preset("Mine", "3BA"), preset("Strong", "HIMBO")]);
    let (_, text) = data.run("plan", &["--body", "HIMBO"]);
    assert!(
        text.contains("HIMBO: 2 sets") && !text.contains("not known"),
        "{text}"
    );
    // That was about the other body. This one is known.
    data.sets("Oak", &[set("SOS Body", BODY, "malebody")]);
    let (_, text) = data.run("plan", &["--body", "HIMBO"]);
    assert!(
        text.contains("SOS: 2 sets") && !text.contains("not known"),
        "{text}"
    );
}

#[test]
fn a_mod_for_many_bodies_does_not_say_which_one_is_installed() {
    let data = Data::new("many_bodies");
    let many = ["Belly CBBE", "Belly 3BA", "BellyTBD", "Belly BHUNP"];
    data.sets("Belly", &many.map(|name| set(name, BODY, "femalebody")));
    let (code, text) = data.run("plan", &[]);
    assert!(code == 0 && text.contains("3BA: 1 sets"), "{text}");
    fs::remove_file(data.0.join("CalienteTools/BodySlide/SliderSets/CBBE.osp")).unwrap();
    fs::remove_file(data.0.join("CalienteTools/BodySlide/SliderSets/3BA.osp")).unwrap();
    assert!(
        data.json()
            .contains("\"installed\":[[\"3BA\",\"BHUNP\",\"TBD\"],[]]")
    );
}

#[test]
fn a_body_without_a_preset_does_not_stop_the_other() {
    let data = Data::new("no_preset");
    data.sets("HIMBO", &[set("HIMBO Body", BODY, "malebody")]);
    let body = format!("{}/femalebody", BODY.replace('\\', "/"));
    let men = body.replace("female", "male");
    let meshes = [&body, &men].map(|mesh| [format!("{mesh}_0.nif"), format!("{mesh}_1.nif")]);
    let meshes: Vec<_> = meshes.iter().flatten().map(String::as_str).collect();
    let (code, text, calls) = data.build(&meshes, &[]);
    assert_eq!(code, 0, "{text}");
    let plain = "HIMBO: 1 sets with the preset \"Plain body\"";
    assert!(text.contains(plain), "{text}");
    let why = "  HIMBO: no preset fits this body, so it keeps its default shape\n";
    assert!(text.contains(why), "{text}");
    assert_eq!(calls.matches("-gbuild").count(), 2);
    // The stand-in writes down what the last one was built with: a preset, but without sliders.
    let shape = fs::read_to_string(data.output().with_file_name("shape")).unwrap();
    let empty = shape.contains("<Preset name=\"Atrium build\">") && !shape.contains("<SetSlider");
    assert!(empty, "{shape}");
    assert!(data.json().starts_with("{\"needed\":false,"));

    // With a preset, it gets that shape.
    data.presets(&[preset("Mine", "3BA"), preset("His", "HIMBO")]);
    let (_, text, calls) = data.build_again(&meshes, &[]);
    assert!(!text.contains("plain shape"), "{text}");
    assert_eq!(calls.matches("-gbuild").count(), 1);
}

#[test]
fn finds_the_preset() {
    let data = Data::new("presets");
    let all = [
        preset("- Zeroed Sliders -", "CBBE"),
        preset("Slim", "3BA"),
        preset("Strong", "CBBE Bodies"),
        preset("Other", "BHUNP 3BBB"),
    ];
    data.presets(&all);
    let (code, text) = data.run("plan", &[]);
    let others = "Other presets for --preset:\n  - Zeroed Sliders -\n  Strong\n";
    assert!(
        code == 0 && text.contains("preset \"Slim\"") && text.contains(others),
        "{text}"
    );
    assert!(
        data.run("plan", &["--preset", "Strong"])
            .1
            .contains("preset \"Strong\"")
    );
    // It is for another body.
    assert!(
        data.run("plan", &["--preset", "Other"])
            .1
            .contains("preset \"Slim\"")
    );

    let last = |name: &str| {
        let text =
            format!("<BodySlideConfig><SelectedPreset>{name}</SelectedPreset></BodySlideConfig>");
        data.body_slide("BodySlide.xml", &text);
    };
    last("Strong");
    assert!(data.run("plan", &[]).1.contains("preset \"Strong\""));
    // BodySlide saves the first one in its list also if nobody has chosen it.
    last("- Zeroed Sliders -");
    assert!(data.run("plan", &[]).1.contains("preset \"Slim\""));
    last("Slim");

    // These add their shape to the mesh in the game, so with one in the mesh it would be there twice.
    // That counts more than a choice from before, which a page can still have.
    for mod_ in ["OBody.dll", "autoBodyAE.dll", "AtriumLooks.dll"] {
        let file = format!("SKSE/Plugins/{mod_}");
        data.write(&file, "");
        for old in [
            &[][..],
            &["--preset", "Strong"],
            &["--preset", "3BA=Strong"],
        ] {
            let (_, text) = data.run("plan", old);
            let zeroed = text.contains("preset \"- Zeroed Sliders -\"");
            assert!(zeroed, "{mod_} {old:?}: {text}");
        }
        fs::remove_file(data.0.join(file)).unwrap();
    }
    assert!(data.run("plan", &[]).1.contains("preset \"Slim\""));
    data.write("SKSE/Plugins/AtriumLooks.dll", "");
    let why = "\"why\":\"Shapes are applied in the game\"}";
    assert!(data.json().contains(why), "{}", data.json());
    data.presets(&all[1..]);
    assert!(data.json().contains(why), "{}", data.json());
    let (code, text) = data.run("plan", &["--preset", "Strong"]);
    let plain = code == 0 && text.contains("preset \"Plain body\"");
    assert!(plain && !text.contains("fits this body"), "{text}");

    // Many makers save one without a shape, and BodySlide leaves out what nobody has moved.
    let empty = "<Preset name=\"0 Sliders\" set=\"x\"><Group name=\"3BA\"/></Preset>".to_owned();
    data.presets(&[empty.clone(), preset("Slim", "3BA")]);
    assert!(data.run("plan", &[]).1.contains("preset \"0 Sliders\""));
    fs::remove_file(data.0.join("SKSE/Plugins/AtriumLooks.dll")).unwrap();
    data.body_slide("BodySlide.xml", "");
    assert!(data.run("plan", &[]).1.contains("preset \"Slim\""));
    // If there is no other, that is no question.
    data.presets(&[empty, all[0].clone()]);
    let (code, text) = data.run("plan", &[]);
    assert!(code == 0 && text.contains("preset \"0 Sliders\""), "{text}");
}

#[test]
fn clothes_get_the_shape_that_was_made_for_them() {
    let data = Data::new("pairs");
    let hands = r"meshes\actors\character\character assets";
    data.sets(
        "more",
        &[
            set("Dress", r"meshes\dress", "dress"),
            set("Hands", hands, "femalehands"),
        ],
    );
    let worn = preset("Curvy (Outfit)", "3BA").replace("\"4\"", "\"9\"");
    data.presets(&[worn, preset("Curvy", "3BA"), preset("Slim", "3BA")]);
    let json = data.json();
    let both = r#""presets":["Curvy","Slim"],"from":{},"pairs":{"Curvy":"Curvy (Outfit)"}"#;
    assert!(json.contains(both), "{json}");

    let meshes = [
        "meshes/dress/dress_0.nif",
        "meshes/dress/dress_1.nif",
        "meshes/actors/character/character assets/femalehands_0.nif",
        "meshes/actors/character/character assets/femalehands_1.nif",
        "meshes/actors/character/character assets/femalebody_0.nif",
        "meshes/actors/character/character assets/femalebody_1.nif",
    ];
    let (_, text, calls) = data.build(&meshes, &[]);
    assert_eq!(calls.matches("-gbuild").count(), 2, "{text}");
    let bare = ["CBBE 3BBB Body Amazing", "Hands"];
    let mut own = data.chosen("3BA");
    own.sort();
    assert_eq!(own, bare);
    assert_eq!(data.chosen("3BA clothes"), ["Dress"]);
    let shape = || fs::read_to_string(data.output().with_file_name("shape")).unwrap();
    assert!(shape().contains("value=\"9\""), "{}", shape());
    assert!(data.json().starts_with("{\"needed\":false,"));

    // Whoever wants one shape for everything can have it.
    for (name, value) in [("Curvy (Outfit)", "9"), ("Slim", "4")] {
        let (_, text, calls) = data.build(&meshes, &["--preset", name]);
        assert_eq!(calls.matches("-gbuild").count(), 1, "{text}");
        assert!(shape().contains(&format!("value=\"{value}\"")), "{name}");
        assert!(text.contains(&format!("preset \"{name}\"")), "{text}");
    }
    // It was the last one in BodySlide, since clothes are built last.
    let last = "<BodySlideConfig><SelectedPreset>Curvy (Outfit)</SelectedPreset></BodySlideConfig>";
    data.presets(&[
        preset("Curvy (Outfit)", "3BA"),
        preset("Curvy", "3BA"),
        preset("A", "3BA"),
    ]);
    data.body_slide("BodySlide.xml", last);
    let (_, text) = data.run("plan", &[]);
    assert!(text.contains("preset \"Curvy\""), "{text}");
    // The game adds its own shape to clothes too, so these must not have one either.
    for file in ["OBody.dll", "autoBodyAE.dll", "AtriumLooks.dll"] {
        let file = format!("SKSE/Plugins/{file}");
        data.write(&file, "");
        let (_, json) = data.run("plan", &["--json", "--preset", "Curvy"]);
        let plain = json.contains("\"preset\":\"Plain body\"") && json.contains("\"pairs\":{}");
        assert!(plain, "{file}: {json}");
        fs::remove_file(data.0.join(file)).unwrap();
    }
    // They only belong together if they are from one mod.
    data.presets(&[preset("Curvy", "3BA")]);
    let other = format!(
        "<SliderPresets>{}</SliderPresets>",
        preset("Curvy Outfit", "3BA")
    );
    data.body_slide("SliderPresets/other.xml", &other);
    let mods = data.mods(&["../SliderPresets/other.xml\tOther"]);
    let (_, json) = data.run("plan", &["--json", "--mods", &mods]);
    assert!(json.contains("\"pairs\":{}"), "{json}");
}

#[test]
fn a_choice_in_bodyslide_counts_between_equals() {
    let data = Data::new("equals");
    data.sets(
        "Armor",
        &[
            set("Hide 3BA", "meshes\\hide", "cuirass"),
            set("Hide 3BA (Physics)", "meshes\\hide", "cuirass"),
            set("Hide CBBE", "meshes\\hide", "cuirass"),
        ],
    );
    let choose = |name: &str| {
        let text = format!(
            "<BuildSelection><OutputChoice path=\"Meshes\\Hide\\cuirass\" choice=\"{name}\"/>\
             </BuildSelection>"
        );
        data.body_slide("BuildSelection.xml", &text);
        data.build(&[], &[]);
        (data.chosen("3BA").pop().unwrap(), data.why("hide"))
    };
    let last = "\"Last used in BodySlide\"";
    assert_eq!(
        choose("Hide 3BA (Physics)"),
        ("Hide 3BA (Physics)".into(), last.into())
    );
    data.body_slide("BuildSelection.xml", "");
    let (_, text) = data.run("plan", &[]);
    let why = "Several sets for one mesh. Another one with --set:\n  \
               Hide 3BA: or Hide 3BA (Physics)\n";
    assert!(text.contains(why), "{text}");
    // From the time before 3BA was installed.
    assert_eq!(choose("Hide CBBE"), ("Hide 3BA".into(), "null".into()));
}

#[test]
fn the_user_can_take_another_set_for_a_mesh() {
    let data = Data::new("sets");
    let hide = |name: &str| set(name, "meshes\\hide", "cuirass");
    data.sets("Armor", &[hide("Hide 3BA (Physics)"), hide("Hide 3BA")]);
    data.sets("Refit", &[hide("Better Hide 3BA"), hide("Hide CBBE")]);
    let mods = data.mods(&["cbbe.osp\tCBBE", "refit.osp\tRefit", "armor.osp\tArmor"]);
    let build = |more: &[&str]| {
        let more = [&["--mods", &mods][..], more].concat();
        data.build(&[], &more);
        let (_, text) = data.run("plan", &[&more[..], &["--json"]].concat());
        let choices = text.split_once("\"choices\":").unwrap().1;
        let choices = choices.split_once(",\"types\"").unwrap().0;
        (data.chosen("3BA").pop().unwrap(), choices.to_owned())
    };
    let list = |chosen: &str, own: &str, why: &str| {
        let why = if why.is_empty() {
            "null".into()
        } else {
            format!("\"{why}\"")
        };
        format!(
            "[{{\"mesh\":\"meshes\\\\hide\\\\cuirass\",\"chosen\":\"{chosen}\",\
             \"automatic\":{{\"name\":\"{own}\",\"why\":{why}}},\
             \"sets\":[\"Hide 3BA (Physics)\",\"Hide 3BA\",\"Better Hide 3BA\"],\
             \"versions\":[\"Hide 3BA (Physics)\",\"Hide 3BA\",\"Better Hide 3BA\"],\
             \"from\":{{\"Hide 3BA (Physics)\":\"Armor\",\"Hide 3BA\":\"Armor\",\
             \"Better Hide 3BA\":\"Refit\"}},\"shapes\":{{}},\"part\":\"body\"}}]"
        )
    };
    let (own, better) = ("Hide 3BA", "Better Hide 3BA");
    assert_eq!(build(&[]), (own.into(), list(own, own, "")));
    let answer = build(&["--set", better, "--set", "Gone"]);
    assert_eq!(answer, (better.into(), list(better, own, "")));
    // One for a body that only fits as well, as long as there is a better one, does not count.
    assert_eq!(build(&["--set", "Hide CBBE"]).0, own);
    // The mod that wins, also if it is the first in BodySlide's list.
    data.mods(&["cbbe.osp\tCBBE", "armor.osp\tArmor", "refit.osp\tRefit"]);
    let why = "From Refit, the last of these mods in your list";
    assert_eq!(build(&[]), (better.into(), list(better, better, why)));
    assert_eq!(build(&["--set", own]), (own.into(), list(own, better, why)));

    // The mesh that a version starts from, for a picture of it. Only if it is there.
    let source = "</DataFolder><SourceFile>Hide.nif</SourceFile>";
    let hide = |name: &str| hide(name).replace("</DataFolder>", source);
    let other = hide("Hide 3BA").replace(">x<", ">gone<");
    data.sets("Armor", &[hide("Hide 3BA (Physics)"), other]);
    data.body_slide("ShapeData/x/Hide.nif", "a mesh");
    let shapes = "\"shapes\":{\"Hide 3BA (Physics)\":\
                  \"CalienteTools\\\\BodySlide\\\\ShapeData\\\\x\\\\Hide.nif\"}";
    let (_, choices) = build(&[]);
    assert!(choices.contains(shapes), "{choices}");
    // Also for an outfit itself, as long as no mesh of it is finished.
    let shape = || {
        let more = ["--set", "Hide 3BA (Physics)", "--json"];
        let (_, text) = data.run("plan", &more);
        let own = text.split_once("\"shape\":\"").map(|(_, own)| own);
        own.map(|own| own.split_once('"').unwrap().0.to_owned())
    };
    let file = "CalienteTools\\\\BodySlide\\\\ShapeData\\\\x\\\\Hide.nif";
    assert_eq!(shape().as_deref(), Some(file));
    data.write("meshes/hide/cuirass_1.nif", "finished");
    assert_eq!(shape(), None);
}

#[test]
fn clothing_that_moves_is_only_taken_with_the_mod_for_it() {
    let data = Data::new("physics");
    let cape = |name: &str, source: &str| {
        let file = format!("</DataFolder><SourceFile>{source}.nif</SourceFile>");
        by_body_slide(&set(name, "meshes\\cape", "cape").replace("</DataFolder>", &file))
    };
    let shapes = data.0.join("CalienteTools/BodySlide/ShapeData/x");
    fs::create_dir_all(&shapes).unwrap();
    // The name of the set says nothing, only the mesh does.
    let physics = "HDT Skinned Mesh Physics Object";
    fs::write(shapes.join("Moves.nif"), mesh(&["Cape", physics])).unwrap();
    fs::write(shapes.join("Stiff.nif"), mesh(&["Cape", "HDT Belly"])).unwrap();
    let (moves, stiff) = (cape("Cape 3BA", "Moves"), cape("Cape 3BA Plain", "Stiff"));
    let long = |source: &str| cape("Cape 3BA Long", source);
    data.sets("Cape", &[moves.clone(), stiff.clone()]);
    let chosen = || {
        data.build(&[], &[]);
        (
            data.chosen("3BA").pop().unwrap(),
            data.why("\\cape\\\\cape"),
        )
    };
    let without = "\"Without physics, since that needs Faster HDT-SMP\"";
    assert_eq!(chosen(), ("Cape 3BA Plain".into(), without.into()));
    data.write("SKSE/Plugins/hdtSMP64.dll", "");
    let both = |source: &str| {
        data.sets("Cape", &[long(source), cape("Cape 3BA", source)]);
        assert_eq!(chosen(), ("Cape 3BA".into(), "null".into()), "{source}");
    };
    // Nothing to choose between, whether or not they move.
    both("Stiff");
    fs::remove_file(data.0.join("SKSE/Plugins/hdtSMP64.dll")).unwrap();
    both("Moves");
    data.write("SKSE/Plugins/hdtSMP64.dll", "");
    data.sets("Cape", &[moves.clone(), stiff.clone()]);
    let with = "\"With physics, since Faster HDT-SMP is installed\"";
    assert_eq!(chosen(), ("Cape 3BA".into(), with.into()));
    // Between two that move it still does not know which one is right.
    data.sets("Cape", &[long("Moves"), stiff, moves]);
    assert_eq!(chosen(), ("Cape 3BA".into(), "null".into()));
}

#[test]
fn a_rule_is_for_all_clothes_with_versions() {
    let data = Data::new("rules");
    let robe = |name: &str| {
        let file = format!("</DataFolder><SourceFile>{name}.nif</SourceFile>");
        by_body_slide(&set(name, "meshes\\robe", "robe").replace("</DataFolder>", &file))
    };
    let (plain, moves, skimpy) = ("Robe 3BA", "Robe 3BA (HDT)", "Robe 3BA Skimpy");
    data.sets("Robe", &[plain, moves, skimpy].map(robe));
    let boots = |name: &str| set(name, "meshes\\boots", "boots");
    data.sets("Boots", &["Boots 3BA", "Boots 3BA No Heels"].map(boots));
    // The body has versions too, but it is no clothing.
    let body = |name: &str| set(name, BODY, "femalebody");
    let bodies = ["CBBE 3BBB Body", "CBBE 3BBB Body Physics"];
    data.sets("3BA", &bodies.map(body));
    let shapes = data.0.join("CalienteTools/BodySlide/ShapeData/x");
    fs::create_dir_all(&shapes).unwrap();
    for (name, own) in [(plain, "Lace"), (moves, "Rope"), (skimpy, "Strap")] {
        fs::write(shapes.join(format!("{name}.nif")), mesh(&["Robe", own])).unwrap();
    }
    data.write("SKSE/Plugins/hdtSMP64.dll", "");
    fs::create_dir_all(data.0.join("meshes/robe")).unwrap();
    let installed = data.0.join("meshes/robe/robe_1.nif");
    fs::write(installed, mesh(&["Robe", "Lace"])).unwrap();

    let chosen = |more: &[&str]| {
        data.build(&[], more);
        let [body, boots, robe] = &data.chosen("3BA")[..] else {
            panic!("three sets");
        };
        assert_eq!(body, "CBBE 3BBB Body", "{more:?}");
        (boots.to_owned(), robe.to_owned())
    };
    let is = |boots: &str, robe: &str| (boots.to_owned(), robe.to_owned());
    let boots = "Boots 3BA";
    // Without a rule it is the one that is installed.
    assert_eq!(chosen(&[]), is(boots, plain));
    assert!(data.why("\\robe").contains("The installed version"));
    let json = data.json();
    let count = "\"types\":{\"physics\":1,\"skimpy\":1,\"heels\":1},\"fsmp\":true,";
    assert!(json.contains(count), "{json}");

    assert_eq!(chosen(&["--prefer", "physics"]), is(boots, moves));
    assert_eq!(chosen(&["--prefer", "skimpy"]), is(boots, skimpy));
    let both = ["--prefer", "skimpy", "--prefer", "physics"];
    assert_eq!(chosen(&both), is(boots, moves), "physics comes first");
    let flat = ["--prefer", "no-heels", "--prefer", "no-physics"];
    assert_eq!(chosen(&flat), is("Boots 3BA No Heels", plain));
    // What the user says of one outfit counts more than a rule, and a rule more than BodySlide.
    let one = ["--prefer", "physics", "--set", skimpy];
    assert_eq!(chosen(&one), is(boots, skimpy));
    let choice = format!(
        "<BuildSelection><OutputChoice path=\"meshes\\robe\\robe\" choice=\"{skimpy}\"/></BuildSelection>"
    );
    data.body_slide("BuildSelection.xml", &choice);
    assert_eq!(chosen(&[]), is(boots, skimpy));
    assert_eq!(chosen(&["--prefer", "no-skimpy"]), is(boots, plain));
    assert_eq!(chosen(&["--prefer", "physics"]), is(boots, moves));
    let (_, text) = data.run("plan", &["--prefer", "physics", "--json"]);
    let why = format!("\"name\":\"{moves}\",\"why\":\"Chosen by your rules in General\"");
    assert!(text.contains(&why), "{text}");

    let (code, text) = data.run("plan", &["--prefer", "red"]);
    assert!(
        code == 1 && text.contains("The type red is not known"),
        "{text}"
    );
}

#[test]
fn without_the_mod_for_physics_no_installed_version_needs_it() {
    let data = Data::new("no_fsmp");
    let robe = |name: &str| {
        let file = format!("</DataFolder><SourceFile>{name}.nif</SourceFile>");
        by_body_slide(&set(name, "meshes\\robe", "robe").replace("</DataFolder>", &file))
    };
    let (plain, moves) = ("Robe 3BA", "Robe 3BA SMP");
    data.sets("Robe", &[plain, moves].map(robe));
    fs::create_dir_all(data.0.join("meshes/robe")).unwrap();
    fs::create_dir_all(data.0.join("CalienteTools/BodySlide/ShapeData/x")).unwrap();
    let physics = "HDT Skinned Mesh Physics Object";
    for (file, own) in [
        (
            format!("CalienteTools/BodySlide/ShapeData/x/{plain}.nif"),
            "Lace",
        ),
        (
            format!("CalienteTools/BodySlide/ShapeData/x/{moves}.nif"),
            physics,
        ),
        ("meshes/robe/robe_1.nif".into(), physics),
    ] {
        fs::write(data.0.join(file), mesh(&["Robe", own])).unwrap();
    }
    let chosen = || {
        data.build(&[], &[]);
        data.chosen("3BA").pop().unwrap()
    };
    assert_eq!(chosen(), plain);
    data.write("SKSE/Plugins/hdtSMP64.dll", "");
    assert_eq!(chosen(), moves);
}

#[test]
fn a_version_without_its_files_is_only_taken_if_there_is_no_other() {
    let data = Data::new("gone");
    let robe = |name: &str, source: &str| {
        let file = format!("</DataFolder><SourceFile>{source}.nif</SourceFile>");
        set(name, "meshes\\robe", "cuirass").replace("</DataFolder>", &file)
    };
    data.body_slide("ShapeData/x/There.nif", "");
    let chosen = |sets: &[String]| {
        data.sets("Robe", sets);
        let json = data.json();
        let (own, _) = json
            .split_once("\",\"mesh\":\"meshes\\\\robe\\\\cuirass\"")
            .unwrap();
        own.rsplit('"').next().unwrap().to_owned()
    };
    let gone = robe("Robe 3BA", "Gone");
    let sets = [gone.clone(), robe("Robe 3BA Long", "There")];
    assert_eq!(chosen(&sets), "Robe 3BA Long");
    // Then there is nothing to choose, and the user is not told that there is.
    assert!(data.json().contains("\"choices\":[]"));
    assert_eq!(
        chosen(&[gone.clone(), robe("Robe CBBE", "There")]),
        "Robe CBBE"
    );
    // Never one for a body that is not there.
    assert_eq!(
        chosen(&[gone.clone(), robe("Robe BHUNP", "There")]),
        "Robe 3BA"
    );
    // So the list says what is wrong with it.
    assert_eq!(chosen(&[gone]), "Robe 3BA");
    // The body is not replaced by the one that it was made from.
    let body = |name: &str, source: &str| {
        robe(name, source)
            .replace("meshes\\robe", BODY)
            .replace(">cuirass<", ">femalebody<")
    };
    data.sets("CBBE", &[body("CBBE Body", "There")]);
    data.sets("3BA", &[body("CBBE 3BBB Body Amazing", "Gone")]);
    data.sets("Robe", &[]);
    let own = "\"pieces\":[{\"set\":\"CBBE 3BBB Body Amazing\",";
    assert!(data.json().contains(own));
}

#[test]
fn a_shape_that_the_user_installed_comes_before_the_one_of_the_body() {
    let data = Data::new("own_shape");
    data.presets(&[]);
    let file = |file: &str, presets: &[String]| {
        let text = format!("<SliderPresets>{}</SliderPresets>", presets.concat());
        data.body_slide(&format!("SliderPresets/{file}.xml"), &text);
    };
    let shape = |name: &str| preset(name, "3BA");
    file("CBBE", &[preset("A Curvy", "CBBE")]);
    file(
        "Body",
        &[
            preset("- Zeroed Sliders -", "3BA"),
            shape("Body"),
            shape("Amazing"),
        ],
    );
    let mods = data.mods(&[
        "cbbe.osp\tCBBE",
        "3BA.osp\t3BA \"One\"",
        "../SliderPresets/CBBE.xml\tCBBE",
        "../SliderPresets/Body.xml\t3BA \"One\"",
        "../SliderPresets/Mine.xml\tShapes",
        "../SliderPresets/Zero.xml\tZero",
    ]);
    let plan = |more: &[&str]| {
        let output = data.output();
        let own = [output.to_str().unwrap(), "--json", "--mods", &mods];
        let (_, text) = data.run("plan", &[&own, more].concat());
        let (_, text) = text.split_once("\"preset\":").unwrap();
        text.split_once(",\"presets\"").unwrap().0.to_owned()
    };
    let is = |name: &str, own: &str, why: &str| {
        format!("\"{name}\",\"automatic\":{{\"name\":\"{own}\",\"why\":\"{why}\"}}")
    };
    let body = "Comes with the body";
    // The one for this very body, and by name.
    assert_eq!(plan(&[]), is("Amazing", "Amazing", body));
    file("Zero", &[preset("Another zeroed", "3BA")]);
    assert_eq!(plan(&[]), is("Amazing", "Amazing", body));
    file(
        "Mine",
        &[shape("Slim"), shape("Round"), preset("Old", "CBBE")],
    );
    let why = "From Shapes";
    assert_eq!(plan(&[]), is("Round", "Round", why));
    assert_eq!(plan(&["--preset", "Body"]), is("Body", "Round", why));
    let last = "<BodySlideConfig><SelectedPreset>Slim</SelectedPreset></BodySlideConfig>";
    data.body_slide("BodySlide.xml", last);
    assert_eq!(plan(&[]), is("Slim", "Slim", "Last used in BodySlide"));
    // One of the body is most likely only the first in its list.
    data.body_slide("BodySlide.xml", &last.replace("Slim", "Body"));
    assert_eq!(plan(&[]), is("Round", "Round", why));

    // Another preset does not change the shape of everybody after a build, but it can be chosen.
    let body = format!("{}/femalebody", BODY.replace('\\', "/"));
    let meshes = [format!("{body}_0.nif"), format!("{body}_1.nif")];
    let meshes = meshes.each_ref().map(String::as_str);
    assert_eq!(
        data.build(&meshes, &["--mods", &mods, "--preset", "Slim"])
            .0,
        0
    );
    file("Mine", &[shape("Slim"), shape("Round"), shape("A new one")]);
    assert_eq!(plan(&[]), is("Round", "Round", why));
    file("Mine", &[shape("Slim"), shape("B")]);
    assert_eq!(plan(&[]), is("B", "B", why));
    // That is noted also if nothing had to be built.
    let (code, text, calls) = data.build_again(&[], &["--mods", &mods, "--preset", "Slim"]);
    assert!(code == 0 && calls.is_empty(), "{text}");
    file("Mine", &[shape("Slim"), shape("B"), shape("A")]);
    assert_eq!(plan(&[]), is("B", "B", why));
}

#[test]
fn an_add_on_is_built_with_its_set() {
    let data = Data::new("add_on");
    let add_on = |name: &str, file: &str| {
        set(name, BODY, file)
            .replace("SliderSet ", "SliderSetAddOn ")
            .replace("</SliderSet>", "</SliderSetAddOn>")
            .replace(
                "<DataFolder>",
                "<BaseProject ProjectName=\"CBBE 3BBB Body Amazing\"/><DataFolder>",
            )
    };
    // Its name comes first, so it would win if it counted.
    let sets = [
        add_on("3BA Add-on", "femalebody"),
        add_on("3BA Other mesh", "other"),
    ];
    data.sets("0 first", &sets);
    data.build(&[], &[]);
    assert_eq!(
        data.chosen("3BA"),
        ["CBBE 3BBB Body Amazing", "3BA Other mesh"]
    );
    // The same for clothing, which no other set makes.
    let more = add_on("3BA More", "iron").replace("CBBE 3BBB Body Amazing", "3BA Iron");
    data.sets("0 first", &[more, set("3BA Iron", BODY, "iron")]);
    let (_, text, _) = data.build(&[], &[]);
    assert_eq!(data.chosen("3BA"), ["CBBE 3BBB Body Amazing", "3BA Iron"]);
    assert!(!text.contains("fits as well as"), "{text}");
}

#[test]
fn runs_bodyslide_and_checks_every_mesh() {
    let data = Data::new("runs");
    let shoes = set("Shoes, red &amp; blue 3BA", "meshes\\shoes", "shoes");
    data.sets("Shoes", &[shoes.replace("\"true\"", "\"False\"")]);
    let body = "meshes/actors/character/character assets/femalebody";
    let (slim, heavy) = (format!("{body}_0.nif"), format!("{body}_1.nif"));

    let (code, text, calls) = data.build(&[&slim, &heavy, "meshes/shoes/shoes.nif"], &[]);
    assert_eq!(code, 0, "{text}");
    let calls: Vec<_> = calls.lines().collect();
    assert_eq!(calls[..3], ["-gbuild", "Atrium build 3BA", "-p"]);
    assert!(
        calls[3].ends_with("Atrium preset.xml?Atrium build"),
        "{calls:?}"
    );
    assert!(
        calls[4] == "-t" && calls[5].ends_with("Body output"),
        "{calls:?}"
    );
    assert_eq!(calls[6..], ["-tri", "-q"]);
    let written = fs::read_to_string(data.own_groups()).unwrap();
    assert!(
        written.contains("\"Shoes, red &amp; blue 3BA\""),
        "{written}"
    );
    let all = "All meshes are built.";
    assert!(text.contains(all), "{text}");
    let (_, text) = data.run("plan", &[data.output().to_str().unwrap()]);
    assert!(text.contains("A new build is not needed."), "{text}");
    // Atrium reads this, so there must be nothing else.
    for _ in 0..2 {
        let (_, text, _) =
            data.build_again(&[&slim, &heavy, "meshes/shoes/shoes.nif"], &["--json"]);
        assert!(
            text.starts_with("{\"needed\":false,") && text.lines().count() == 1,
            "{text}"
        );
        fs::remove_file(data.output().join(&slim)).unwrap();
    }
    let (_, text) = data.run("plan", &[data.output().to_str().unwrap()]);
    assert!(text.contains("A new build is needed."), "{text}");

    let (code, text, _) = data.build(&[&slim, "meshes/shoes/shoes.nif"], &[]);
    assert_eq!(code, 2);
    assert!(
        text.contains("without giving a reason. Build again. ")
            && text.contains("6.1 or newer:\n  CBBE 3BBB Body Amazing\n"),
        "{text}"
    );
}

#[test]
fn its_own_group_file_is_the_only_one_that_it_writes() {
    let data = Data::new("own_file");
    data.sets("Armor", &[strange("Plain robe", "meshes\\robe", "robe")]);
    data.build(&[], &[]);
    // Its own groups name 3BA, but they are no proof that the robe is for 3BA.
    let (_, text, _) = data.build(&[], &[]);
    assert!(
        text.contains("Plain robe: your shape does not change it, since it was not made for"),
        "{text}"
    );

    fs::write(data.own_groups(), "<SliderGroups/>").unwrap();
    let (code, text, calls) = data.build(&[], &[]);
    assert!(
        code == 1 && calls.is_empty() && text.contains("It was not changed"),
        "{text}"
    );
    assert_eq!(
        fs::read_to_string(data.own_groups()).unwrap(),
        "<SliderGroups/>"
    );
}

#[test]
fn says_what_is_wrong() {
    let data = Data::new("wrong");
    assert_eq!(data.run("plan", &["--oak"]).0, 1);
    assert_eq!(data.run("build", &[]).0, 1);
    let output = data.0.parent().unwrap().join("Output");
    let (code, text) = data.run("build", &[output.to_str().unwrap()]);
    let why = "Not built. Only BodySlide can build these. Install ";
    assert!(code == 2 && text.contains(why), "{text}");

    // A name in old Windows text cannot be written into a group file that BodySlide would match.
    let file = data.0.join("CalienteTools/BodySlide/SliderSets/Old.osp");
    let old = set("R?stung 3BA", "meshes\\old", "old").into_bytes();
    fs::write(
        file,
        old.iter()
            .map(|b| if *b == b'?' { 0xfc } else { *b })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(data.run("plan", &[]).1.contains("the name cannot be read"));

    fs::remove_dir_all(data.0.join("CalienteTools")).unwrap();
    assert!(data.run("plan", &[]).1.contains("There are no slider sets"));
}

/// The body and two pieces of clothing, each with its shapes in a folder of its own.
fn with_clothing(test: &str) -> (Data, [&'static str; 4]) {
    let data = Data::new(test);
    for (name, path) in [("Iron 3BA", "iron"), ("Silk 3BA", "silk")] {
        let set =
            set(name, &format!("meshes\\{path}"), "robe").replace(">x<", &format!(">{path}<"));
        data.sets(name, &[set.replace("\"true\"", "\"false\"")]);
        data.body_slide(&format!("ShapeData/{path}/robe.osd"), "sliders");
    }
    let meshes = [
        "meshes/actors/character/character assets/femalebody_0.nif",
        "meshes/actors/character/character assets/femalebody_1.nif",
        "meshes/iron/robe.nif",
        "meshes/silk/robe.nif",
    ];
    (data, meshes)
}

#[test]
fn damaged_files_of_its_own_do_not_stop_it() {
    let (data, all) = with_clothing("own_damaged");
    assert_eq!(data.build(&all, &[]).0, 0);
    let record = data.output().join("Atrium build.txt");
    let whole = fs::read(&record).unwrap();
    // Such as after the computer went off.
    let zeros = vec![0; whole.len()];
    let broken = [&whole[..whole.len() - 40], &[0xff, 0xfe, b'\n']].concat();
    for (damaged, groups) in [(&zeros, &zeros[..]), (&broken, &[])] {
        fs::write(&record, damaged).unwrap();
        fs::write(data.own_groups(), groups).unwrap();
        assert!(data.json().starts_with("{\"needed\":true,"));
        let (code, text, _) = data.build_again(&all, &[]);
        assert_eq!(code, 0, "{text}");
        assert_eq!(fs::read(&record).unwrap(), whole);
    }
    assert!(!data.output().join("Atrium build.txt.new").exists());
}

#[test]
fn a_name_that_windows_does_not_allow_stops_no_other() {
    let (data, all) = with_clothing("names");
    let wrong = ["What?", "a\0b", "a|b", "a*"].map(|file| set(file, "meshes\\wrong", file));
    data.sets("Wrong", &wrong);
    let (code, text, _) = data.build(&all, &[]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(
        data.chosen("3BA"),
        ["CBBE 3BBB Body Amazing", "Iron 3BA", "Silk 3BA"]
    );
    assert!(
        text.contains("the name cannot be read") && text.contains("What?"),
        "{text}"
    );
    let folder = set("Odd 3BA", "meshes\\odd", "robe").replace(">x<", ">a\0b<");
    data.sets("Wrong", &[folder]);
    assert!(data.json().contains("\"changed\":1}"));
}

#[test]
fn builds_only_what_has_changed() {
    let (data, all) = with_clothing("changed");
    assert!(data.json().starts_with("{\"needed\":true,"));
    assert_eq!(data.build(&all, &[]).0, 0);
    let (body, iron, silk) = ("CBBE 3BBB Body Amazing", "Iron 3BA", "Silk 3BA");
    assert_eq!(data.chosen("3BA"), [body, iron, silk]);

    let record = data.output().join("Atrium build.txt");
    let same = || {
        assert!(data.json().starts_with("{\"needed\":false,"));
        let before = fs::metadata(&record).unwrap().modified().unwrap();
        let (code, text, calls) = data.build_again(&all, &[]);
        assert!(code == 0 && calls.is_empty(), "{text}");
        assert!(text.contains("Nothing has changed since the last build."));
        // Atrium would take a new file for a new output.
        assert_eq!(fs::metadata(&record).unwrap().modified().unwrap(), before);
    };
    let changed = |sets: &[&str]| {
        let json = data.json();
        let count = format!("\"changed\":{}}}", sets.len());
        assert!(
            json.starts_with("{\"needed\":true,") && json.contains(&count),
            "{json}"
        );
        assert_eq!(data.build_again(&all, &[]).0, 0);
        assert_eq!(data.chosen("3BA"), sets);
        same();
    };
    same();
    data.body_slide("ShapeData/iron/robe.osd", "other sliders");
    changed(&[iron]);
    data.body_slide(
        "BuildSelection.xml",
        "<BuildSelection><ZapChoice project=\"Silk 3BA\" zap=\"Belt\" choice=\"true\"/></BuildSelection>",
    );
    changed(&[silk]);
    fs::remove_file(data.output().join(all[1])).unwrap();
    changed(&[body]);
    let mine = preset("Mine", "3BA").replace("\"4\"", "\"5\"");
    data.presets(std::slice::from_ref(&mine));
    changed(&[body, iron, silk]);
    data.presets(&[preset("Another", "BHUNP"), mine]);
    same();
    // Each file with presets ends with its last one.
    let other = format!(
        "<SliderPresets>{}</SliderPresets>",
        preset("Third", "BHUNP")
    );
    data.body_slide("SliderPresets/zz.xml", &other);
    same();

    // A shape can take its sliders from more folders.
    let more = "<Shape target=\"Iron\" DataFolder=\"iron;belt\">Iron</Shape><Slider ";
    let plain = set(iron, "meshes\\iron", "robe").replace("\"true\"", "\"0\"");
    let plain = plain.replace(">x<", ">iron<").replace("<Slider ", more);
    data.sets(iron, std::slice::from_ref(&plain));
    changed(&[iron]);
    data.body_slide("ShapeData/belt/belt.osd", "sliders");
    changed(&[iron]);
    let legs = plain.replace("name=\"Arms\"", "name=\"Legs\"");
    data.sets(iron, std::slice::from_ref(&legs));
    changed(&[iron]);
    data.sets(iron, &[legs.replace(">Iron</Shape>", ">Other</Shape>")]);
    changed(&[iron]);

    // Clothing that takes sliders from another set changes with it.
    let base = set(silk, "meshes\\silk", "robe").replace("\"true\"", "\"false\"");
    let base = base.replace(
        "<DataFolder>",
        "<BaseProject ProjectName=\"Iron 3BA\"/><DataFolder>",
    );
    data.sets(silk, &[base]);
    changed(&[silk]);
    data.body_slide("ShapeData/iron/robe.osd", "sliders once more");
    changed(&[iron, silk]);
    // Nobody can tell which clothing an add-on changes.
    let add_on = set("More sliders", BODY, "femalebody").replace("SliderSet", "SliderSetAddOn");
    let link = "<BaseProject ProjectName=\"CBBE 3BBB Body Amazing\"/><DataFolder>";
    data.sets("More", &[add_on.replace("<DataFolder>", link)]);
    changed(&[body, iron, silk]);
}

#[test]
fn a_build_without_enough_room_does_not_start() {
    let (data, [body, second, ..]) = with_clothing("room");
    let all = [
        body,
        second,
        "meshes/belt/belt_0.nif",
        "meshes/belt/belt_1.nif",
    ];
    let shapes = |bytes| data.body_slide("ShapeData/belt/belt.nif", &"a".repeat(bytes));
    for name in ["Iron 3BA", "Silk 3BA"] {
        data.sets(name, &[]);
    }
    let source = "<SourceFile>belt.nif</SourceFile><OutputPath>";
    let belt = set("Belt 3BA", "meshes\\belt", "belt").replace("<OutputPath>", source);
    let moves =
        "<Slider name=\"Arms\"><Data name=\"a\" target=\"Belt\">belt.osd\\a</Data></Slider>";
    let belt = belt.replace("<Slider name=\"Arms\"/>", moves);
    data.sets("Belt 3BA", &[belt.replace(">x<", ">belt<")]);
    shapes(1000);
    // What moves one point takes 14 bytes there, and 8 in the morphs.
    data.body_slide("ShapeData/belt/belt.osd", &"a".repeat(700));
    // One mesh for each weight. The body has no file here.
    let (code, text, calls) = data.build(&all, &["--free", "2399"]);
    assert_eq!((code, &*calls), (1, ""), "{text}");
    assert!(text.contains("the drive only has 0.0 GB free"), "{text}");
    assert!(!data.own_groups().exists() && !data.output().exists());
    let (code, text, _) = data.build(&all, &["--free", "2400"]);
    assert_eq!(code, 0, "{text}");
    // Nothing to build needs nothing, and neither does what stays as it is.
    assert_eq!(data.build_again(&all, &["--free", "0"]).0, 0);
    shapes(500);
    let before = fs::read(data.output().join(all[2])).unwrap();
    assert_eq!(data.build_again(&all, &["--free", "1399"]).0, 1);
    assert_eq!(fs::read(data.output().join(all[2])).unwrap(), before);
    let (code, text, _) = data.build_again(&all, &["--free", "1400"]);
    assert_eq!(code, 0, "{text}");
    let (code, text, _) = data.build_again(&all, &["--free", "much"]);
    assert_eq!((code, &*text), (1, "much is not a number of bytes.\n"));
}

#[test]
fn old_meshes_go_and_nothing_else() {
    let (data, all) = with_clothing("old");
    let output = data.output();
    data.sets("Wool", &[set("Wool 3BA", "Meshes\\Wool", "Robe")]);
    let wool = ["meshes/Wool/Robe_0.nif", "meshes/Wool/Robe_1.nif"];
    assert_eq!(data.build(&[&all[..], &wool].concat(), &[]).0, 0);
    if cfg!(any(windows, target_os = "macos")) {
        assert!(data.json().starts_with("{\"needed\":false,"));
    }
    data.sets("Wool", &[]);
    data.build_again(&all, &[]);
    assert!(wool.iter().all(|mesh| !output.join(mesh).exists()));

    for file in [
        "meshes/iron/robe.tri",
        "meshes/iron/mine.nif",
        "meshes/other.nif",
    ] {
        fs::write(output.join(file), "").unwrap();
    }
    fs::remove_file(
        data.0
            .join("CalienteTools/BodySlide/SliderSets/Iron 3BA.osp"),
    )
    .unwrap();
    assert!(data.json().starts_with("{\"needed\":true,"));
    let (code, text, calls) = data.build_again(&all, &[]);
    assert!(code == 0 && calls.is_empty(), "{text}");
    assert!(!output.join("meshes/iron/robe.nif").exists());
    assert!(!output.join("meshes/iron/robe.tri").exists());
    for file in [
        "meshes/iron/mine.nif",
        "meshes/other.nif",
        "meshes/silk/robe.nif",
    ] {
        assert!(output.join(file).exists(), "{file}");
    }
    assert!(data.json().starts_with("{\"needed\":false,"));

    // A changed record must not reach files outside of the output folder.
    let outside = output.with_file_name("outside.nif");
    fs::write(&outside, "").unwrap();
    let record = output.join("Atrium build.txt");
    let text = fs::read_to_string(&record).unwrap() + "0 built 1 ..\\outside\n";
    fs::write(&record, text).unwrap();
    data.build_again(&all, &[]);
    assert!(outside.exists());

    // Without a body nobody wears any of it, although Atrium still has the old answer.
    for file in ["3BA", "CBBE"] {
        data.sets(file, &[]);
    }
    assert!(output.join("meshes/silk/robe.nif").exists());
    let (code, text, calls) = data.build_again(&[], &["--body", "3BA"]);
    assert!(code == 0 && calls.is_empty(), "{text}");
    assert!(!output.join("meshes/silk/robe.nif").exists());
    assert!(output.join("meshes/other.nif").exists());
    // Atrium can still have a mod with the old ones, and only a build that goes well removes that.
    let (code, text, calls) = data.build_again(&[], &["--body", "3BA"]);
    assert!(code == 0 && calls.is_empty(), "{text}");
}

#[test]
fn what_cannot_be_built_does_not_ask_for_a_build_forever() {
    let (data, all) = with_clothing("failed");
    let (code, text, _) = data.build(&all[..3], &[]);
    assert!(
        code == 2 && text.contains("6.1 or newer:\n  Silk 3BA\n"),
        "{text}"
    );
    let failed = "\"failed\":[{\"set\":\"Silk 3BA\",\"why\":null}]";
    let json = data.json();
    assert!(
        json.starts_with("{\"needed\":false,") && json.contains(failed),
        "{json}"
    );
    let log = "[#Log 1]\nError: Failed to build 'Silk 3BA': old\n[#Log 2]\n\
               Error: Failed to build 'Silk 3BA': Unable to load input nif: robe.nif\n";
    data.body_slide("Log_BS.txt", log);
    let why = "\"why\":\"Unable to load input nif: robe.nif\"";
    assert!(data.json().contains(why), "{}", data.json());
    // But whoever builds again gets another try.
    let (code, text, _) = data.build_again(&[], &[]);
    let why = "look for an update:\n  Silk 3BA\n  BodySlide: Unable to load input nif: robe.nif\n";
    assert!(code == 2 && text.contains(why), "{text}");
    assert!(!text.contains("6.1"), "the version is not at fault: {text}");
    assert_eq!(data.chosen("3BA"), ["Silk 3BA"]);
    assert!(data.json().starts_with("{\"needed\":false,"));
    assert_eq!(data.build_again(&all, &[]).0, 0);
    assert!(data.json().contains("\"failed\":[]"));

    // If nothing at all was written, the sets are not at fault. But if BodySlide gave a reason, a
    // later plan says it too.
    let fails = |failed: &str| {
        let json = data.json();
        assert!(
            json.starts_with("{\"needed\":true,")
                && json.contains(&format!("\"failed\":[{failed}]")),
            "{json}"
        );
    };
    data.body_slide("Log_BS.txt", "");
    assert_eq!(data.build(&[], &[]).0, 2);
    fails("");
    data.body_slide("Log_BS.txt", log);
    fails("{\"set\":\"Silk 3BA\",\"why\":\"Unable to load input nif: robe.nif\"}");
    // The build itself says it once.
    let (_, text, _) = data.build_again(&[], &["--json"]);
    assert_eq!(text.matches("{\"set\":\"Silk 3BA\",\"why\":").count(), 1);
    // The same with half a mesh.
    let log = "Error: Failed to build 'CBBE 3BBB Body Amazing': No space\n";
    data.body_slide("Log_BS.txt", log);
    assert_eq!(data.build(&all[..1], &[]).0, 2);
    assert!(!data.output().join(all[0]).exists());
    fails("{\"set\":\"CBBE 3BBB Body Amazing\",\"why\":\"No space\"}");
    // With another shape, nobody has tried it yet.
    data.presets(&[preset("Other", "3BA")]);
    fails("");
}

#[test]
fn a_page_can_read_everything() {
    let data = Data::new("page");
    data.sets(
        "Silk",
        &[set(
            "Silk \"BHUNP\"".replace('"', "&quot;").as_str(),
            "meshes\\silk",
            "robe",
        )],
    );
    data.sets("Plain", &[strange("Plain", "meshes\\a", "robe")]);
    let rest = "\"unknownBodies\":[],\"mods\":{},\"noFiles\":null,\"children\":[],\"twice\":[],\"unreadable\":[]}";
    let (code, text) = data.run("plan", &["--json"]);
    assert_eq!(code, 0);
    let expected = [
        "{\"needed\":null,",
        "\"installed\":[[\"3BA\"],[]],",
        "\"automatic\":[null,null],",
        "\"builds\":[{\"body\":\"3BA\",\"preset\":\"Mine\",",
        "\"automatic\":{\"name\":\"Mine\",\"why\":\"The only preset for this body\"},",
        "\"presets\":[\"Mine\"],\"from\":{},\"pairs\":{},\"sizes\":{},\"kinds\":{},\"sets\":2,\"changed\":null}],",
        "\"choices\":[],\"types\":{\"physics\":0,\"skimpy\":0,\"heels\":0},\"fsmp\":false,\"failed\":[],\"causes\":[],",
        "\"guessed\":[{\"set\":\"Plain\",\"why\":\"your shape does not change it, since it was not made for your body\",",
        "\"mesh\":\"meshes\\\\a\\\\robe\",\"part\":\"body\"}],",
        "\"through\":[],",
        "\"without\":[{\"mesh\":\"meshes\\\\silk\\\\robe\",\"sets\":[\"Silk \\\"BHUNP\\\"\"],\"part\":\"body\"}],",
        "\"withoutGame\":[],\"left\":[],",
        "\"pieces\":[{\"set\":\"CBBE 3BBB Body Amazing\",",
        "\"mesh\":\"meshes\\\\actors\\\\character\\\\character assets\\\\femalebody\",\"mod\":null,\"body\":\"3BA\",\"part\":\"body\"},",
        "{\"set\":\"Plain\",\"mesh\":\"meshes\\\\a\\\\robe\",\"mod\":null,\"body\":\"3BA\",\"part\":\"body\"}],",
        "\"bodySlide\":0,",
        rest,
    ];
    assert_eq!(text.trim(), expected.concat());

    data.presets(&[preset("A", "3BA"), preset("B", "3BA")]);
    // After an answer, the page can still offer the others.
    let (code, text) = data.run("plan", &["--json", "--preset", "B"]);
    let answer = "\"preset\":\"B\",\"automatic\":{\"name\":\"A\",\
                  \"why\":\"The first preset for this body\"},\
                  \"presets\":[\"A\",\"B\"]";
    assert!(code == 0 && text.contains(answer), "{text}");
    // An answer does not change which bodies there are, so the page sees if it is an old one.
    let (_, text) = data.run("plan", &["--json", "--body", "CBBE"]);
    assert!(text.contains("\"installed\":[[\"3BA\"],[]]"), "{text}");
}

#[test]
fn what_the_user_leaves_out_stays_as_its_mod_made_it() {
    let data = Data::new("leave");
    let robe = |name: &str| set(name, "meshes\\robe", "cuirass");
    data.sets("Robe", &[robe("Robe 3BA"), robe("Robe 3BA HDT")]);
    let all = [
        "meshes/actors/character/character assets/femalebody_0.nif",
        "meshes/actors/character/character assets/femalebody_1.nif",
        "meshes/robe/cuirass_0.nif",
        "meshes/robe/cuirass_1.nif",
    ];
    assert_eq!(data.build(&all, &[]).0, 0);
    let built = data.output().join(all[3]);
    assert!(built.exists());

    // Then nothing of it is left that wins over the mod.
    let leave = ["--leave", "Meshes\\Robe\\cuirass"];
    let (code, text, calls) = data.build_again(&[], &leave);
    assert!(code == 0 && calls.is_empty() && !built.exists(), "{text}");
    let (_, text) = data.run("plan", &["--json", leave[0], leave[1]]);
    // In the spelling of the answer, or a page would not find it again.
    let left = "\"left\":[{\"mesh\":\"Meshes\\\\Robe\\\\cuirass\",\
                \"sets\":[\"Robe 3BA\",\"Robe 3BA HDT\"],\
                \"mod\":null,\"bare\":true,\"part\":\"body\"}]";
    assert!(
        text.contains(left) && text.contains("\"choices\":[]"),
        "{text}"
    );
    // The one that would be built comes first, with its mod.
    let robes = ["Robe BHUNP", "Robe 3BA", "Robe 3BA HDT"].map(robe);
    data.sets("Robe", &robes);
    let mods = data.mods(&["robe.osp\tRobes"]);
    let list = data.0.with_file_name("answers");
    let answers = "leave\tmeshes\\Robe\\cuirass\r\nset\tRobe 3BA HDT\n";
    fs::write(&list, answers).unwrap();
    let list = list.to_str().unwrap();
    let more = ["--json", "--mods", &mods, "--answers", list];
    let (_, text) = data.run("plan", &more);
    let left =
        "\"sets\":[\"Robe 3BA HDT\",\"Robe BHUNP\",\"Robe 3BA\"],\"mod\":\"Robes\",\"bare\":true,";
    assert!(text.contains(left), "{text}");
    // With a mesh of the mod there is something to see, also if it is in an archive.
    let is_bare = |bare: bool| {
        let (_, text) = data.run("plan", &more);
        assert!(text.contains(&format!("\"bare\":{bare},")), "{text}");
    };
    let packed = data.0.join("Robes.bsa");
    let inside = [("meshes\\robe\\cuirass_1.nif", Vec::new())];
    fs::write(&packed, mesh::archive(3, &inside)).unwrap();
    is_bare(false);
    fs::remove_file(packed).unwrap();
    is_bare(true);
    data.write("meshes/robe/cuirass_0.nif", "");
    is_bare(false);
    // One that has nothing for the body any more can come back too.
    data.sets("Robe", &[robe("Robe BHUNP")]);
    let (_, text) = data.run("plan", &more);
    let left = "\"sets\":[\"Robe BHUNP\"],\"mod\":\"Robes\"";
    assert!(
        text.contains(left) && text.contains("\"without\":[]"),
        "{text}"
    );
    fs::write(list, "robe\n").unwrap();
    let (code, text) = data.run("plan", &more);
    assert!(code == 1 && text.contains("not known: robe"), "{text}");
    data.sets("Robe", &[robe("Robe 3BA"), robe("Robe 3BA HDT")]);
    // Without the answer it comes back.
    assert!(data.json().starts_with("{\"needed\":true,"));
    assert_eq!(data.build_again(&all, &[]).0, 0);
    assert!(built.exists());
}

#[test]
fn says_if_clothing_cannot_follow_the_shape() {
    let data = Data::new("stiff");
    let with = |name: &str, files: &[&str], more: &str| {
        let files = files
            .iter()
            .map(|file| format!("<Data target=\"Robe\">{file}</Data>"));
        let slider = format!(
            "<Slider name=\"Arms\">{}</Slider>",
            files.collect::<String>()
        );
        let set = set(name, &format!("meshes\\{name}"), "cuirass");
        set.replace("<Slider name=\"Arms\"/>", &(slider + more))
    };
    let base = "<BaseProject ProjectName=\"CBBE 3BBB Body Amazing\"/>";
    data.sets(
        "Robe",
        &[
            with(
                "Good 3BA",
                &["Robe.osd\\RobeArms", "Gone.osd\\RobeLegs"],
                "",
            ),
            with("Old 3BA", &["Gone.bsd", "Robe Arms.BSD"], ""),
            with(
                "Stiff 3BA",
                &["Gone.osd\\RobeArms", "Gone.osd/RobeLegs"],
                "",
            ),
            with("Stiff too 3BA", &["Gone.osd/RobeArms"], ""),
            // This one is not built at all, and the user hears that instead.
            with("Gone 3BA", &["Gone.osd/RobeArms"], "").replace(
                "</DataFolder>",
                "</DataFolder><SourceFile>Gone.nif</SourceFile>",
            ),
            with("With a base 3BA", &["Gone.osd\\RobeArms"], base),
            // No shape of a person moves a cow.
            with("Cow", &["Gone.bsd"], "").replace("meshes\\", "meshes\\actors\\"),
        ],
    );
    data.body_slide("ShapeData/x/Robe.osd", "");
    data.body_slide("ShapeData/x/Robe Arms.BSD", "");
    let (_, text) = data.run("plan", &[]);
    let (_, found) = text.split_once("look at them in the game:\n").expect(&text);
    let why = "its slider files are missing, so its shape cannot change";
    let expected = format!("  Stiff 3BA: {why}\n  Stiff too 3BA: {why}\n");
    assert_eq!(found, expected);
}

#[test]
fn men_and_women_get_their_own_clothing() {
    let data = Data::new("men");
    data.sets("HIMBO", &[set("HIMBO Body", BODY, "malebody")]);
    data.presets(&[preset("Mine", "3BA"), preset("Strong", "HIMBO")]);
    data.sets(
        "Armor",
        &[
            set("Hands", BODY, "malehands"),
            set("Female Robe", "meshes\\robe", "body"),
            set("Maleficent", "meshes\\dress", "dress"),
            set("Tunic", "meshes\\tunic\\m", "tunic"),
            set("Boots", "meshes\\boots", "boots"),
            set("Cow", "meshes\\actors\\cow", "cow"),
        ],
    );
    data.build(&[], &[]);
    assert_eq!(data.chosen("HIMBO"), ["HIMBO Body", "Hands", "Tunic"]);
    let women = [
        "CBBE 3BBB Body Amazing",
        "Cow",
        "Boots",
        "Maleficent",
        "Female Robe",
    ];
    assert_eq!(data.chosen("3BA"), women);
    // A cow has the same shape with every body.
    assert!(!data.run("plan", &[]).1.contains("Cow"));

    for file in ["CBBE", "3BA"] {
        let file = format!("CalienteTools/BodySlide/SliderSets/{file}.osp");
        fs::remove_file(data.0.join(file)).unwrap();
    }
    let (_, text, _) = data.build(&[], &[]);
    assert!(
        !data.chosen("HIMBO").contains(&"Female Robe".into()),
        "{text}"
    );
}

#[test]
fn what_is_inside_a_set_tells_the_body_too() {
    let data = Data::new("inside");
    let inside = |name: &str, more: &str| {
        strange(name, &format!("meshes\\{name}"), "robe")
            .replace("<Slider ", &format!("{more}<Slider "))
    };
    data.sets(
        "Armor",
        &[
            inside(
                "a",
                "<ReferenceInfo ProjectName=\"UBE SE 2.0 Release Body\"/>",
            ),
            inside("b", "<Shape target=\"BHUNP\">Body</Shape>"),
            inside("c", "<Shape target=\"Body\">CBBE</Shape>"),
            inside("d", "<Shape target=\"Robe\">Robe</Shape>"),
            inside("e", "<SourceFile>Robe UBE.nif</SourceFile>"),
            inside("f", "").replace(">x<", ">Robe BHUNP<"),
            // As the first versions of BodySlide wrote it.
            inside("g", "<BaseShapeName>BHUNP</BaseShapeName>"),
            inside("h", "")
                .replace(">x<", ">Robe BHUNP<")
                .replace("DataFolder", "SetFolder"),
        ],
    );
    let (_, text, _) = data.build(&[], &[]);
    assert_eq!(data.chosen("3BA"), ["CBBE 3BBB Body Amazing", "c", "d"]);
    assert!(
        text.contains("  d: your shape does not change it") && !text.contains("  c: "),
        "{text}"
    );
}

/// Most older clothing has no body in its name, but it has the sliders of its body.
#[test]
fn sliders_tell_the_body_if_no_name_does() {
    let data = Data::new("sliders");
    let with = |set: String, sliders: &[&str]| {
        let all = sliders.iter().map(|s| format!("<Slider name=\"{s}\"/>"));
        set.replace("<Slider name=\"Arms\"/>", &all.collect::<String>())
    };
    // One that only hides a part does not count, so "x" is not one of the body.
    let women = ["Arms", "Breasts", "Waist", "x\" zap=\"true"];
    let ten = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    let women = [&women[..], &ten].concat();
    let men = ["Arms", "Chest", "Belt", "Neck"];
    let robe =
        |name: &str, sliders: &[&str]| with(set(name, &format!("meshes\\{name}"), "robe"), sliders);
    let bodies = |woman: &str| {
        let woman = with(set(woman, BODY, "femalebody"), &women);
        data.sets("CBBE", &[woman]);
        let man = with(set("HIMBO Body", BODY, "malebody"), &men);
        data.sets("HIMBO", &[man]);
    };
    fs::remove_file(data.0.join("CalienteTools/BodySlide/SliderSets/3BA.osp")).unwrap();
    bodies("CBBE Body");
    data.sets(
        "Armor",
        &[
            robe("a", &["Waist", "Breasts"]),
            robe("b", &["Chest", "Belt", "Arms"]),
            // Both have this one.
            robe("c", &["Arms"]),
            robe("d", &["Breasts", "x", "y"]),
            robe("e", &["Belt", "x", "y"]),
            robe("f", &["Waist", "x"]),
            robe("g", &["Waist", "1\" zap=\"true", "2\" zap=\"true"]),
            robe("h", &[]),
            // Only the sliders of the body itself count, so "y" is not one of them.
            robe("i CBBE", &["y"]),
            // Of two for the same mesh, the one with the sliders of the body is better.
            robe("j", &["x", "y"]),
            with(
                set("j of the body", "meshes\\j", "robe"),
                &["Arms", "Waist"],
            ),
            // But one that says so itself is better still.
            robe("k", &["Arms", "Waist"]),
            set("k for CBBE", "meshes\\k", "robe"),
            // Many sliders say more than a name, but a few do not.
            robe("l GangMen", &ten),
            robe("m Men", &ten[1..]),
            // Both have one of them, and only the men have the other.
            robe("n", &["Arms", "Chest"]),
            // No shape moves feet, so there is nothing to look at.
            strange("o", "meshes\\shop", "sandals"),
        ],
    );
    data.presets(&[
        preset("Mine", "CBBE"),
        preset("Strong", "HIMBO"),
        preset("Other", "BHUNP"),
    ]);
    let such = |text: &str, why: &str| -> String {
        let sets = "abcdefgh".chars();
        sets.filter(|c| text.contains(&format!("  {c}: {why}")))
            .collect()
    };
    let unsure = |text: &str| such(text, "its files do not say");
    let (_, text, _) = data.build(&[], &[]);
    let women = [
        "a",
        "CBBE Body",
        "c",
        "d",
        "e",
        "f",
        "g",
        "h",
        "i CBBE",
        "j of the body",
        "k for CBBE",
        "l GangMen",
        "o",
    ];
    assert_eq!(data.chosen("CBBE"), women, "{text}");
    assert_eq!(data.chosen("HIMBO"), ["HIMBO Body", "b", "m Men", "n"]);
    assert_eq!(unsure(&text), "d", "{text}");
    // They have nothing that the shape could move.
    assert_eq!(such(&text, "your shape does not change it"), "eh", "{text}");
    assert!(!text.contains("  o: "), "{text}");

    // BHUNP has the sliders of CBBE too, so they do not tell which of the two it is.
    bodies("BHUNP Body");
    let (_, text, _) = data.build(&[], &[]);
    assert_eq!(
        data.chosen("HIMBO"),
        ["HIMBO Body", "b", "m Men", "n"],
        "{text}"
    );
    assert_eq!(unsure(&text), "acdfg", "{text}");
}

#[test]
fn no_set_writes_outside_of_the_output_folder() {
    let data = Data::new("outside");
    let paths = ["..\\..\\outside", "meshes/../../outside", "C:\\outside"];
    data.sets(
        "Bad",
        &paths.map(|path| set(&format!("{path} 3BA"), path, "robe")),
    );
    let (_, text, _) = data.build(&[], &[]);
    assert_eq!(data.chosen("3BA"), ["CBBE 3BBB Body Amazing"]);
    for path in paths {
        assert!(text.contains(&format!("  {path} 3BA")), "{text}");
    }
}

/// A mesh of Skyrim Special Edition with these names and no shapes.
fn mesh(names: &[&str]) -> Vec<u8> {
    let mut mesh = b"Gamebryo File Format, Version 20.2.0.7\n".to_vec();
    mesh.extend([7, 0, 2, 20, 1, 12, 0, 0, 0, 0, 0, 0, 0, 100, 0, 0, 0]);
    mesh.extend([0, 0, 0, 0, 0]);
    mesh.extend((names.len() as u32).to_le_bytes());
    mesh.extend([0; 4]);
    for name in names {
        mesh.extend((name.len() as u32).to_le_bytes());
        mesh.extend(name.as_bytes());
    }
    // No groups, and one root.
    mesh.extend([0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
    mesh
}

type Moves<'a> = &'a [(u16, [f32; 3])];

/// A file for sliders: how far each one moves which points.
fn sliders(all: &[(&str, Moves)]) -> Vec<u8> {
    let mut file = b"\0DSO\x01\0\0\0".to_vec();
    file.extend((all.len() as u32).to_le_bytes());
    for (name, points) in all {
        file.push(name.len() as u8);
        file.extend(name.as_bytes());
        file.extend((points.len() as u16).to_le_bytes());
        for (at, far) in *points {
            file.extend(at.to_le_bytes());
            file.extend(far.iter().flat_map(|n| n.to_le_bytes()));
        }
    }
    file
}

#[test]
fn says_how_much_slimmer_or_fuller_a_shape_is() {
    let data = Data::new("size");
    let slider = |name: &str, more: &str, shapes: &[&str]| {
        let of = |shape: &&str| {
            format!(
                "<Data name=\"{shape}{name}\" target=\"{shape}\">Body.osd\\{shape}{name}</Data>"
            )
        };
        let shapes: String = shapes.iter().map(of).collect();
        format!("<Slider name=\"{name}\" {more}>{shapes}</Slider>")
    };
    let all = [
        slider("Wide", "small=\"0\" big=\"0\"", &["Hands", "Body"]),
        slider(
            "Turned",
            "small=\"100\" big=\"100\" invert=\"true\"",
            &["Body"],
        ),
        slider("Usual", "small=\"50\" big=\"50\"", &["Body"]),
        slider("Cut", "small=\"0\" big=\"0\" zap=\"true\"", &["Body"]),
        slider("No file", "small=\"0\" big=\"0\"", &["Gone"]),
    ];
    let with = |set: String, sliders: &str| {
        let source = "</DataFolder><SourceFile>Body.nif</SourceFile>";
        let set = set.replace("</DataFolder>", source);
        set.replace("<Slider name=\"Arms\"/>", sliders)
    };
    let body = set("CBBE 3BBB Body Amazing", BODY, "femalebody");
    let robe = slider("Wide", "small=\"0\" big=\"0\"", &["Body"]);
    let robe = robe.replace("BodyWide", "BodyRobe");
    let robe = with(set("Robe 3BA", "meshes\\robe", "a"), &robe);
    // Another one with the name of the body, in the same file, says nothing about it.
    let other = robe.replace("Robe 3BA", "CBBE 3BBB Body Amazing");
    data.sets("3BA", &[with(body, &all.concat()), robe, other]);
    let shapes = data.0.join("CalienteTools/BodySlide/ShapeData/x");
    fs::create_dir_all(&shapes).unwrap();
    let nif = mesh::Mesh {
        surface: &cube::cube(),
        ..mesh::BODY
    };
    fs::write(shapes.join("Body.nif"), nif.bytes()).unwrap();
    // The lower corners go to the left and to the right.
    let wide = [0, 1, 2, 3].map(|at| (at, [if at % 2 == 0 { -1.0 } else { 1.0 }, 0.0, 0.0]));
    let all = [
        ("BodyWide", &wide[..]),
        ("BodyTurned", &wide),
        ("BodyUsual", &wide),
        ("BodyRobe", &[(0, [9.0, 9.0, 9.0])]),
        ("BodyCut", &wide),
        ("HandsWide", &[(0, [9.0, 9.0, 9.0])]),
    ];
    fs::write(shapes.join("Body.osd"), sliders(&all)).unwrap();

    let preset = |name: &str, body: &str, all: &[(&str, &str, f32)]| {
        let all = all.iter().map(|(slider, size, value)| {
            format!("<SetSlider name=\"{slider}\" size=\"{size}\" value=\"{value}\"/>")
        });
        let all: String = all.collect();
        format!("<Preset name=\"{name}\" set=\"x\"><Group name=\"{body}\"/>{all}</Preset>")
    };
    data.presets(&[
        preset("Both", "3BA", &[("Wide", "both", 100.0)]),
        // BodySlide only sees the first one with this name.
        preset("Both", "3BA", &[("Wide", "both", 10.0)]),
        preset("Heavy", "3BA", &[("Wide", "big", 100.0)]),
        preset(
            "Narrow",
            "3BA",
            &[("Wide", "small", -50.0), ("Wide", "big", -50.0)],
        ),
        preset("Turned", "3BA", &[("Turned", "both", 0.0)]),
        preset("Less", "3BA", &[("Usual", "both", 0.0)]),
        preset("Cut", "3BA", &[("Cut", "both", 100.0)]),
        preset("Damaged", "3BA", &[("Wide", "both", 1e30)]),
        preset("Other", "3BA", &[("Unknown", "both", 100.0)]),
        preset("Plain", "3BA", &[]),
        preset("My athlete", "3BA", &[("Wide", "both", 100.0)]),
    ]);
    let about = |what: &str| {
        let json = data.json();
        let (_, about) = json.split_once(&format!("\"{what}\":{{")).unwrap();
        about.split_once('}').unwrap().0.to_owned()
    };
    let sizes = || about("sizes");
    // Without a preset, the cube is half as wide again below.
    let expected = "\"Both\":46,\"Heavy\":46,\"Less\":-23,\"My athlete\":46,\"Narrow\":-23,\"Plain\":0,\"Turned\":46";
    let found = sizes();
    let mut found: Vec<_> = found.split(',').collect();
    found.sort_unstable();
    assert_eq!(found.join(","), expected);
    // The words of NPC looks: by the name, or by how the body changes. Without a shape there is none.
    let kinds = about("kinds");
    assert!(kinds.contains("\"My athlete\":\"Athletic · Toned\""));
    assert!(
        kinds.contains("\"Both\":") && !kinds.contains("Plain"),
        "{kinds}"
    );
    // No figure can be made of a few boxes, so the window draws a plain dummy from these outlines. A cube has no limbs,
    // so it has none.
    let names = ["Plain", "Both", "Narrow", "Damaged", "Other", "Cut"];
    let shown = |names: &[&str]| {
        let list = data.0.join("shapes.txt");
        let names: String = names.iter().map(|name| format!("3BA\t{name}\n")).collect();
        fs::write(&list, names).unwrap();
        let [pictures, models] = ["figures", "figure"].map(|what| {
            let output = data.output();
            let files = [&output, &list].map(|file| file.to_str().unwrap());
            let (code, text) = data.run(what, &files);
            assert_eq!(code, 0, "{text}");
            text.trim().to_owned()
        });
        assert_eq!(pictures, models);
        pictures
    };
    assert_eq!(shown(&names), "[{},{},{},{},{},{}]");
    let limbs = cube::body();
    let body = mesh::Mesh {
        surface: &limbs,
        ..mesh::BODY
    };
    fs::write(shapes.join("Body.nif"), body.bytes()).unwrap();
    let drawn = shown(&names);
    // Only somebody heavy has all of this one, and without a weight that is who it shows.
    let weights = ["Heavy", "Heavy\t100", "Heavy\t50", "Heavy\t0", "Plain"];
    let [usual, heavy, middle, slim, plain] = weights.map(|name| shown(&[name]));
    assert_eq!([&usual, &slim], [&heavy, &plain]);
    assert!(middle != slim && middle != heavy);
    let forms: Vec<_> = drawn.split("{\"form\":").collect();
    // How high the first and the last ring of the trunk are, their middle, and how far they go to the right.
    let trunk = |at: usize| {
        let form = forms[at + 1].strip_prefix("[[[").unwrap();
        let rings: Vec<_> = form.split_once("]]").unwrap().0.split("],[").collect();
        assert_eq!(rings.len(), 19);
        [rings[0], rings[18]].map(|ring| ring.splitn(5, ',').take(4).collect::<Vec<_>>().join(","))
    };
    // Without a preset it is wider below already, and the sliders of the others start from there.
    assert_eq!(trunk(0), ["975,0,0,51", "525,0,0,74"]);
    assert_eq!(trunk(1), ["975,0,0,54", "525,0,0,123"]);
    assert_eq!(trunk(2), ["975,0,0,50", "525,0,0,50"]);
    assert!(
        forms.len() == 4 && drawn.ends_with("},{},{},{}]"),
        "{drawn}"
    );
    fs::write(shapes.join("Body.nif"), nif.bytes()).unwrap();

    // Somebody may have a preset with the same name for another body.
    let men = [preset("Heavy", "HIMBO", &[("Belly", "both", 100.0)])];
    let men = format!("<SliderPresets>{}</SliderPresets>", men.concat());
    data.body_slide("SliderPresets/a men.xml", &men);
    assert!(sizes().contains("\"Heavy\":46"));
    // A damaged file is no fault. It is only a hint.
    fs::write(shapes.join("Body.osd"), &sliders(&all)[..40]).unwrap();
    assert_eq!(sizes(), "");
}

type Shape<'a> = (&'a str, bool, &'a [[f32; 3]], &'a [u16]);

/// A mesh with these shapes: a name, whether it has bones, points and triangles. One called "Skin"
/// is a part of the body.
fn clothes(shapes: &[Shape]) -> Vec<u8> {
    let numbers = mesh::numbers;
    let shorts = |all: &[u16]| all.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>();
    let mut blocks = Vec::new();
    for (name, (_, bones, points, triangles)) in shapes.iter().enumerate() {
        let (count, corners) = (points.len() as u16, triangles.len() as u16 / 3);
        // Four numbers for each point, of which the first three are its place.
        let packed = points.iter().flat_map(|point| {
            let [x, y, z] = point.map(f32::to_bits);
            numbers(&[x, y, z, 7])
        });
        let packed: Vec<_> = packed.collect();
        let about = [4, 0, 0, 0, 0, 0x10, 0, 0];
        let look = blocks.len() as u32 + 1;
        let next = look + 1;
        // One more thing that belongs to it, and what does not matter here.
        let mut shape = [numbers(&[name as u32, 1, 9]), vec![0; 4 + 4 + 52 + 4 + 16]].concat();
        shape.extend(numbers(&[if *bones { next } else { u32::MAX }, look, 0]));
        let look = (3, numbers(&[if shapes[name].0 == "Skin" { 5 } else { 0 }]));
        shape.extend([&about[..], &shorts(&[corners, count])].concat());
        let length = numbers(&[packed.len() as u32]);
        if !bones {
            shape.extend([length, packed, shorts(triangles)].concat());
            blocks.extend([(0, shape), look]);
            continue;
        }
        shape.extend(numbers(&[0]));
        let head = [numbers(&[1]), length, numbers(&[16]), about.to_vec()].concat();
        let mut part = [head, packed, shorts(&[count, corners, 1, 0, 4, 0])].concat();
        // The bones of each point. Then the triangles by its own numbers, which do not count.
        part.extend([vec![0, 1], vec![0; points.len() * 16], vec![1]].concat());
        part.extend([shorts(&vec![9; triangles.len()]), vec![0; 1 + 2 + 8]].concat());
        part.extend(shorts(triangles));
        let bones = numbers(&[0, next + 1, 0, 0]);
        blocks.extend([(0, shape), look, (1, bones), (2, part)]);
    }
    let text = |text: &str| [&numbers(&[text.len() as u32]), text.as_bytes()].concat();
    let mut file = b"Gamebryo File Format, Version 20.2.0.7\n".to_vec();
    file.extend([7, 0, 2, 20, 1, 12, 0, 0, 0]);
    file.extend([numbers(&[blocks.len() as u32, 100]), vec![1, 0, 1, 0, 1, 0]].concat());
    let look = "BSLightingShaderProperty";
    let kinds = ["BSTriShape", "NiSkinInstance", "NiSkinPartition", look];
    file.extend([shorts(&[4]), kinds.map(text).concat()].concat());
    file.extend(blocks.iter().flat_map(|(kind, _)| shorts(&[*kind])));
    file.extend(blocks.iter().flat_map(|(_, b)| numbers(&[b.len() as u32])));
    file.extend(numbers(&[shapes.len() as u32, 99]));
    file.extend(shapes.iter().flat_map(|(name, ..)| text(name)));
    file.extend(numbers(&[0]));
    file.extend(blocks.iter().flat_map(|(_, block)| block));
    file.extend(numbers(&[1, 0]));
    file
}

#[test]
fn shows_an_outfit_in_its_shape_before_the_build() {
    let data = Data::new("before the build");
    let slider = |name: &str, more: &str, moves: &[(&str, &str)]| {
        let of = |(shape, file): &(&str, &str)| {
            let name = file.rsplit(['\\', '/']).next().unwrap();
            format!("<Data name=\"{name}\" target=\"{shape}\">{file}</Data>")
        };
        let moves: String = moves.iter().map(of).collect();
        format!("<Slider name=\"{name}\" {more}>{moves}</Slider>")
    };
    let all = [
        // The mesh has another name for it than the set.
        "<Shape target=\"Robe\">Cloth:0</Shape><Shape target=\"Belt\">Belt</Shape>".into(),
        slider(
            "Arms",
            "small=\"0\" big=\"0\"",
            &[("Robe", "Robe.osd\\RobeArms"), ("Belt", "Belt Arms.bsd")],
        ),
        slider(
            "Turned",
            "small=\"100\" big=\"75\" invert=\"true\"",
            &[("Robe", "Robe.osd/RobeTurned")],
        ),
        slider(
            "Always",
            "small=\"100\" big=\"100\" zap=\"true\" hidden=\"true\"",
            &[("Robe", "Robe.osd\\RobeAlways")],
        ),
        slider(
            "Hidden",
            "small=\"0\" big=\"0\" zap=\"true\" hidden=\"true\"",
            &[("Robe", "Robe.osd\\RobeHidden")],
        ),
        slider(
            "No Belt",
            "small=\"0\" big=\"0\" zap=\"true\"",
            &[("Belt", "Robe.osd\\NoBelt")],
        ),
        slider(
            "Texture",
            "small=\"0\" big=\"100\" uv=\"true\"",
            &[("Belt", "Robe.osd\\Texture")],
        ),
    ];
    let robe = |name: &str| {
        let source = format!("</DataFolder><SourceFile>{name}.nif</SourceFile>");
        let set = set(&format!("{name} 3BA"), "meshes\\robe", name);
        let set = set.replace("</DataFolder>", &source);
        set.replace("<Slider name=\"Arms\"/>", &all.concat())
    };
    data.sets("Robes", &[robe("Silk"), robe("Gone"), robe("Old")]);
    // 200 for somebody heavy.
    let own = preset("Mine", "3BA").replace("\"4\"", "\"200\"");
    data.presets(&[own.replace(
        "</Preset>",
        "<SetSlider name=\"Arms\" size=\"small\" value=\"9\"/></Preset>",
    )]);
    let shapes = data.0.join("CalienteTools/BodySlide/ShapeData/x");
    fs::create_dir_all(&shapes).unwrap();
    let points = |x: f32| [0., 1., 2., 3., 4.].map(|n| [n + x, 5., n]);
    let (robe, belt) = (points(0.), points(20.));
    let triangles = [0, 1, 2, 1, 2, 3, 2, 3, 4];
    let source = clothes(&[
        ("Cloth:0", true, &robe, &triangles),
        ("Belt", false, &belt, &triangles),
        ("Unknown", false, &belt, &triangles),
    ]);
    fs::write(shapes.join("Silk.nif"), &source).unwrap();
    let mut old = source.clone();
    let version = old.windows(4).position(|four| four == [100, 0, 0, 0]);
    old[version.unwrap()] = 99;
    fs::write(shapes.join("Old.nif"), old).unwrap();
    let far = [1., 0., 0.];
    let all: [(&str, Moves); 6] = [
        ("RobeArms", &[(1, [0., 3., 0.]), (90, far)]),
        ("RobeTurned", &[(2, [0., 0., 4.])]),
        ("RobeAlways", &[(0, far), (3, [0.; 3])]),
        ("RobeHidden", &[(4, far)]),
        ("NoBelt", &[(3, far), (4, far)]),
        ("Texture", &[(0, far)]),
    ];
    fs::write(shapes.join("Robe.osd"), sliders(&all)).unwrap();
    // The older kind of file, for one slider.
    let one = mesh::numbers(&[1, 0, 0.5_f32.to_bits(), 0, 0]);
    fs::write(shapes.join("Belt Arms.bsd"), one).unwrap();

    let file = data.0.with_file_name("shown.nif");
    let shown = |mesh: &str, more: &[&str]| {
        let _ = fs::remove_file(&file);
        let (output, file) = (data.output(), file.to_str().unwrap());
        let plain = [output.to_str().unwrap(), mesh, file];
        assert_eq!(data.run("shape", &[&plain, more].concat()), (0, "".into()));
        fs::read(file).ok()
    };
    // The first point is cut off, and so is every triangle with it.
    let mut new = robe;
    new[1] = [1., 5. + 6., 1.];
    new[2] = [2., 5., 2. + 1.];
    new[0] = new[1];
    let cut = [1, 1, 1, 1, 2, 3, 2, 3, 4];
    let mut wide = belt;
    wide[0][0] += 1.;
    let expected = clothes(&[
        ("Cloth:0", true, &new, &cut),
        ("Belt", false, &wide, &triangles),
        ("Unknown", false, &belt, &triangles),
    ]);
    assert!(shown("meshes/robe/silk", &[]) == Some(expected));
    // Without the belt's end, as the user wants it.
    let list = data.0.with_file_name("answers");
    fs::write(&list, "off\tSilk 3BA\tNo Belt\n").unwrap();
    wide[3] = wide[0];
    wide[4] = wide[0];
    let expected = clothes(&[
        ("Cloth:0", true, &new, &cut),
        ("Belt", false, &wide, &[0, 1, 2, 0, 0, 0, 0, 0, 0]),
        ("Unknown", false, &belt, &triangles),
    ]);
    let answers = ["--answers", list.to_str().unwrap()];
    assert!(shown("meshes\\robe\\Silk", &answers) == Some(expected));
    // Nothing tells how these will look.
    for mesh in ["Gone", "Old", "Unknown"] {
        assert_eq!(shown(&format!("meshes\\robe\\{mesh}"), &[]), None);
    }
    // A build is not one step closer.
    assert!(!data.output().exists());
}

/// `tests/made` has bent plates with a seam, on bones and without, a slider for their texture and parts
/// that are off. What they become is from the code of BodySlide itself, see the README.
#[test]
fn builds_the_same_as_bodyslide_without_it() {
    let data = Data::new("made");
    let made = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/made");
    let read = |file: &str| fs::read(made.join(file)).unwrap();
    let own = String::from_utf8(read("robe.osp")).unwrap();
    // The body is one of them too.
    let body = own.replace("Robe 3BA", "CBBE 3BBB Body Amazing");
    let body = body.replace("meshes\\robe", BODY);
    data.body_slide(
        "SliderSets/3BA.osp",
        &body.replace(">robe<", ">femalebody<"),
    );
    data.body_slide("SliderSets/robe.osp", &own);
    // Its belt keeps its light, its robe has seams, and nobody sees its pouch.
    let cape = String::from_utf8(read("cape.osp")).unwrap();
    data.body_slide("SliderSets/cape.osp", &cape);
    let shapes = data.0.join("CalienteTools/BodySlide/ShapeData/x");
    fs::create_dir_all(&shapes).unwrap();
    for file in ["robe.nif", "robe.osd"] {
        fs::write(shapes.join(file), read(file)).unwrap();
    }
    let values = [
        ("Wide", "small", 30),
        ("Wide", "big", 80),
        ("Tall", "small", 40),
    ];
    let values = values.map(|(slider, size, value)| {
        format!("<SetSlider name=\"{slider}\" size=\"{size}\" value=\"{value}\"/>")
    });
    let values = values.concat() + "</Preset>";
    data.presets(&[preset("Mine", "3BA").replace("</Preset>", &values)]);
    let off = "<BuildSelection><ZapChoice project=\"Robe 3BA\" zap=\"No Pouch\" choice=\"true\"/>\
               </BuildSelection>";
    data.body_slide("BuildSelection.xml", off);

    let output = data.output();
    let build = |more: &[&str]| data.run("build", &[&[output.to_str().unwrap()], more].concat());
    let tree = |file: &[u8]| blocks::Nif::read(file).unwrap().tree();
    let check = || {
        let built = |file: &str| fs::read(output.join("meshes/robe").join(file)).unwrap();
        for file in ["robe_0.nif", "robe_1.nif", "cape_0.nif", "cape_1.nif"] {
            assert!(tree(&built(file)) == tree(&read(file)), "{file}");
        }
        for file in ["robe.tri", "cape.tri"] {
            assert!(built(file) == read(file), "{file}");
        }
    };
    let (code, text) = build(&[]);
    assert!(
        code == 0 && text.contains("All meshes are built."),
        "{text}"
    );
    check();
    // Nothing for BodySlide is left there.
    assert!(!data.own_groups().exists());
    assert!(build(&[]).1.contains("Nothing has changed"));

    // Only BodySlide can make this one, and it is not there. All others are built.
    let odd = by_body_slide(&own).replace("Robe 3BA", "Odd 3BA");
    data.body_slide("SliderSets/odd.osp", &odd.replace(">robe<", ">odd<"));
    fs::remove_dir_all(&output).unwrap();
    let (code, text) = build(&["--json"]);
    let why = "\"causes\":[{\"why\":\"Only BodySlide can build these.\"";
    assert!(
        code == 2 && text.contains(why) && text.contains("\"bodySlide\":0,"),
        "{text}"
    );
    check();
    // It is there now, and the user is asked before it starts.
    data.body_slide("BodySlide.exe", "");
    let (code, text) = build(&["--json", "--alone"]);
    let is_new = text.starts_with("{\"needed\":true,") && text.contains("\"bodySlide\":1,");
    assert!(
        code == 0 && is_new && text.contains("\"failed\":[]"),
        "{text}"
    );
    check();
    let all = ["meshes/robe/odd_0.nif", "meshes/robe/odd_1.nif"];
    let (code, text, calls) = data.build(&all, &[]);
    assert!(code == 0 && calls.contains("-gbuild"), "{text}");
    assert_eq!(data.chosen("3BA"), ["Odd 3BA"]);

    // The library can have all these files too. A build, also by BodySlide, makes new ones.
    let every = [&all[..], &["meshes/robe/odd.tri"]].concat();
    assert_eq!(data.build(&every, &[]).0, 0);
    let built = |file: &str| fs::read(output.join("meshes/robe").join(file)).unwrap();
    for protected in [false, true] {
        let library = Library::of(&data);
        if protected {
            library.protect();
        }
        let before = built("robe_1.nif");
        let value = if protected { "90" } else { "70" };
        data.presets(&[preset("Mine", "3BA").replace("</Preset>", &values.replace("80", value))]);
        let mut command = data.stand_in();
        let other = data.0.join("other.nif");
        fs::write(&other, value).unwrap();
        let makes = every
            .iter()
            .map(|file| output.join(file).display().to_string());
        let makes = makes.collect::<Vec<_>>().join("\n");
        command
            .env("STAND_IN_MAKES", makes)
            .env("STAND_IN_MESH", other);
        let (code, text) = finish(command);
        assert_eq!(code, 0, "{text}");
        assert!(built("robe_1.nif") != before);
        assert!(built("odd_0.nif") == value.as_bytes() && built("odd.tri") == value.as_bytes());
        // The body, the robe, the cape and the odd one.
        assert_eq!(library.is_whole(), 12);
    }
    // What goes only loses its name there.
    let library = Library::of(&data);
    library.protect();
    for file in ["robe", "cape", "odd"] {
        data.sets(file, &[]);
    }
    assert_eq!(build(&[]).0, 0);
    assert!(!output.join("meshes/robe/robe_0.nif").exists());
    assert_eq!(library.is_whole(), 12);
}

#[test]
fn puts_skin_that_comes_through_back_below_the_clothes() {
    let data = Data::new("through");
    let slider = |name: &str, more: &str| {
        format!(
            "<Slider name=\"{name}\" {more}><Data name=\"{name}\" target=\"Skin\">Dress.osd\\{name}</Data></Slider>"
        )
    };
    let sliders_of = [
        "<Shape target=\"Skin\">Skin</Shape>".into(),
        slider("Arms", "small=\"0\" big=\"0\""),
        slider(
            "Cut",
            "small=\"100\" big=\"100\" zap=\"true\" hidden=\"true\"",
        ),
    ];
    let dress = set("Dress 3BA", "meshes\\dress", "dress");
    let dress = dress.replace(
        "</DataFolder>",
        "</DataFolder><SourceFile>Dress.nif</SourceFile>",
    );
    let dress = by_body_slide(&dress);
    data.sets(
        "Dress",
        &[dress.replace("<Slider name=\"Arms\"/>", &sliders_of.concat())],
    );
    let shapes = data.0.join("CalienteTools/BodySlide/ShapeData/x");
    fs::create_dir_all(&shapes).unwrap();
    let plate = |half: f32, front: f32| {
        [(half, 89.), (-half, 89.), (half, 109.), (-half, 109.)].map(|(x, z)| [x, front, z])
    };
    let (corners, cloth) = ([0, 1, 2, 2, 1, 3], plate(20., 5.5));
    let mesh = |skin: &[[f32; 3]], own: &[u16]| {
        clothes(&[
            ("Skin", true, skin, own),
            ("Cloth", false, &cloth, &corners),
        ])
    };
    // The first point of the skin is cut off, so the others have other numbers afterwards.
    let start = [&[[0., 0., 50.]], &plate(5., 5.)[..]].concat();
    fs::write(
        shapes.join("Dress.nif"),
        mesh(&start, &corners.map(|at| at + 1)),
    )
    .unwrap();
    // The shape moves the skin by one, but not the cloth, which is only half of that above it.
    let far = [0., 25., 0.];
    let moves: Moves = &[(1, far), (2, far), (3, far), (4, far)];
    let cut: Moves = &[(0, far)];
    fs::write(
        shapes.join("Dress.osd"),
        sliders(&[("Arms", moves), ("Cut", cut)]),
    )
    .unwrap();

    let found = |text: &str| {
        let (_, all) = text.split_once("\"through\":[").unwrap();
        all.split_once(']').unwrap().0.to_owned()
    };
    let expected = |size: u32| {
        format!(
            "{{\"set\":\"Dress 3BA\",\"mesh\":\"meshes\\\\dress\\\\dress\",\
             \"size\":{size},\"where\":\"chest\",\"part\":\"body\"}}"
        )
    };
    let all = [
        "meshes/actors/character/character assets/femalebody_0.nif",
        "meshes/actors/character/character assets/femalebody_1.nif",
        "meshes/dress/dress_0.nif",
        "meshes/dress/dress_1.nif",
    ];
    let new = data.0.with_file_name("new.nif");
    // Only the heavy one is moved.
    let build = |mesh: &[u8]| {
        let _ = fs::remove_dir_all(data.output());
        fs::write(&new, mesh).unwrap();
        let mut command = data.stand_in();
        command
            .arg("--json")
            .env("STAND_IN_MESH", &new)
            .env("STAND_IN_MAKES", lines(&data.output(), &all));
        let (code, text) = finish(command);
        assert_eq!(code, 0, "{text}");
        assert_eq!(found(&data.json()), found(&text));
        found(&text)
    };
    let built = |at: usize| fs::read(data.output().join(all[at])).unwrap();
    let (comes_through, mended) = (
        mesh(&plate(5., 6.), &corners),
        mesh(&plate(5., 5.3), &corners),
    );
    assert_eq!(build(&comes_through), expected(0));
    assert!(built(3) == mended);
    // Nothing comes through there, and nobody wears a body.
    assert!(built(2) == comes_through && built(1) == comes_through);
    assert_eq!(
        fs::read_dir(data.output().join("meshes/dress"))
            .unwrap()
            .count(),
        2
    );

    // This is not the mesh that it knows, so it stays as it is.
    let other = mesh(&plate(6., 6.), &corners);
    assert_eq!(build(&other), expected(408));
    assert!(built(3) == other);
    // It says nothing about another shape, and in that one all is well.
    let library = Library::of(&data);
    library.protect();
    data.presets(&[preset("Mine", "3BA").replace("\"4\"", "\"1\"")]);
    assert_eq!(found(&data.json()), "");
    assert_eq!(build(&comes_through), "");
    data.presets(&[preset("Mine", "3BA")]);
    assert_eq!(build(&comes_through), expected(0));
    assert!(built(3) == mended);
    assert_eq!(library.is_whole(), 4);
}

#[test]
fn says_if_the_clothes_of_the_game_itself_have_no_version() {
    let data = Data::new("game");
    data.sets("HIMBO", &[set("HIMBO Body", BODY, "malebody")]);
    // This one only wears what is in its own folder.
    let ube = "meshes\\!UBE\\Body";
    data.sets("UBE", &[set("UBE Body", ube, "femalebody_tangent")]);
    let found = || {
        let json = data.json();
        let (_, bodies) = json.split_once("\"withoutGame\":[").unwrap();
        let (bodies, _) = bodies.split_once(']').unwrap();
        let names = bodies.split('"').skip(1).step_by(2);
        names.map(str::to_owned).collect::<Vec<_>>()
    };
    assert!(found().is_empty());
    let clothes = |start: usize| {
        let of = move |at| {
            [
                format!("meshes\\clothes\\farm{at}\\outfit"),
                format!("meshes\\armor\\{at}\\cuirass"),
            ]
        };
        let both = (start..start + 10).flat_map(of);
        let mut all: Vec<_> = both
            .flat_map(|m| [format!("{m}f_1.nif"), format!("{m}m_1.nif")])
            .collect();
        // None of these counts.
        all.extend((start..start + 50).flat_map(|at| {
            [
                format!("meshes\\clothes\\childrenclothes\\{at}\\outfitf_1.nif"),
                format!("meshes\\clothes\\1stperson{at}\\outfitf_1.nif"),
                format!("meshes\\clutter\\{at}\\outfitf_1.nif"),
                format!("meshes\\clothes\\hat{at}\\outfitf.nif"),
            ]
        }));
        all
    };
    for (file, start) in [("Skyrim - Meshes0.bsa", 0), ("skyrim - meshes1.BSA", 10)] {
        let clothes = clothes(start);
        let files: Vec<_> = clothes
            .iter()
            .map(|name| (name.as_str(), Vec::new()))
            .collect();
        fs::write(data.0.join(file), mesh::archive(3, &files)).unwrap();
    }
    // It has no names inside, or is none at all.
    fs::write(data.0.join("Skyrim - Meshes2.bsa"), "BSA").unwrap();
    assert_eq!(found(), ["3BA", "HIMBO"]);

    // Of 40 for women, 4 are enough to see that somebody thought of them.
    let robe = |at: usize| {
        set(
            &format!("Farm {at} 3BA"),
            &format!("Meshes\\Clothes\\farm{at}"),
            "OutfitF",
        )
    };
    data.sets("Farm", &[robe(0), robe(1), robe(2)]);
    assert_eq!(found(), ["3BA", "HIMBO"]);
    data.sets("Farm", &[robe(0), robe(1), robe(2), robe(15)]);
    assert_eq!(found(), ["HIMBO"]);
    let (_, text) = data.run("plan", &[]);
    assert!(
        text.contains("The clothes of the game") && text.contains("outfits\":\n  HIMBO\n"),
        "{text}"
    );
    // A mod can also have them without files for BodySlide.
    for at in 0..4 {
        data.write(&format!("meshes/armor/{at}/cuirassm_1.nif"), "");
    }
    assert!(found().is_empty());
    // What the user left out is not missing.
    data.sets("Farm", &[robe(0), robe(1), robe(2), robe(15)]);
    let (_, text) = data.run("plan", &["--leave", "meshes\\clothes\\farm1\\outfitf"]);
    assert!(!text.contains("The clothes of the game"), "{text}");
}

/// One with a skin that names these parts of the body.
fn mesh_with(parts: &[u8], names: &[&str]) -> Vec<u8> {
    let mut skin = vec![0; 16];
    skin.extend([parts.len() as u8, 0, 0, 0]);
    skin.extend(parts.iter().flat_map(|part| [1, 1, *part, 0]));
    let mut mesh = b"Gamebryo File Format, Version 20.2.0.7\n".to_vec();
    mesh.extend([7, 0, 2, 20, 1, 12, 0, 0, 0, 2, 0, 0, 0, 100, 0, 0, 0]);
    mesh.extend([0, 0, 0, 2, 0]);
    for kind in ["NiNode", "BSDismemberSkinInstance"] {
        mesh.extend([kind.len() as u8, 0, 0, 0]);
        mesh.extend(kind.as_bytes());
    }
    // The node has five bytes, and the kind of the skin has the bit for something else.
    mesh.extend([0, 0, 1, 128, 5, 0, 0, 0, skin.len() as u8, 0, 0, 0]);
    mesh.extend([names.len() as u8, 0, 0, 0, 0, 0, 0, 0]);
    for name in names {
        mesh.extend([name.len() as u8, 0, 0, 0]);
        mesh.extend(name.as_bytes());
    }
    mesh.extend([0; 4]);
    mesh.extend([[33; 5].to_vec(), skin, vec![1, 0, 0, 0, 0, 0, 0, 0]].concat());
    mesh
}

#[test]
fn says_what_a_built_mesh_has_lost() {
    let data = Data::new("lost");
    data.sets("Robe", &[set("Robe 3BA", "meshes\\robe", "cuirass")]);
    let of_mod = data.0.join("meshes/robe/cuirass_1.nif");
    data.write("meshes/robe/cuirass_1.nif", "");
    let (hand, arm) = ("NPC L Hand [LHnd]", "NPC R Forearm [RLar]");
    let foot = "NPC L Foot [Lft ]";
    // It says that it has legs, but it has no bones for them.
    fs::write(
        &of_mod,
        mesh_with(&[32, 33, 34, 37, 38], &[hand, arm, foot]),
    )
    .unwrap();
    let all = [
        "meshes/actors/character/character assets/femalebody_0.nif",
        "meshes/actors/character/character assets/femalebody_1.nif",
        "meshes/robe/cuirass_0.nif",
        "meshes/robe/cuirass_1.nif",
    ];
    let new = data.0.with_file_name("new.nif");
    let build = |mesh: Vec<u8>, more: &[&str]| {
        fs::write(&new, mesh).unwrap();
        let mut command = data.stand_in();
        command
            .args(more)
            .env("STAND_IN_MESH", &new)
            .env("STAND_IN_MAKES", lines(&data.output(), &all));
        finish(command)
    };
    let found = |text: &str| {
        let (_, found) = text.split_once("mesh lacks ").unwrap_or_default();
        found.split(',').next().unwrap().to_owned()
    };
    // Its arms only belong to another part now, and the bones say that they are there.
    let (code, text) = build(mesh_with(&[32], &[arm]), &[]);
    assert_eq!((code, &*found(&text)), (0, "hands and feet"), "{text}");
    assert!(
        text.contains("look at them in the game:\n  Robe 3BA: the new mesh lacks hands"),
        "{text}"
    );
    // It is still known later, and `--json` says it once in both commands.
    let json = data.json();
    let why = "{\"set\":\"Robe 3BA\",\"why\":\"the new mesh lacks hands and feet, which the one of its mod has\",\
               \"mesh\":\"meshes\\\\robe\\\\cuirass\",\"part\":\"body\"}";
    assert_eq!(json.matches(why).count(), 1, "{json}");
    assert_eq!(
        build(mesh_with(&[32], &[arm]), &["--json"])
            .1
            .matches(why)
            .count(),
        1
    );

    // Then ours is in the Data folder, and the one of the mod somewhere else.
    let below = data.0.with_file_name("below.nif");
    fs::rename(&of_mod, &below).unwrap();
    fs::copy(&new, &of_mod).unwrap();
    let list = data.0.with_file_name("list");
    let line = format!("meshes/robe/cuirass_1.nif\t{}\n", below.display());
    fs::write(&list, line).unwrap();
    let list = ["--beneath", list.to_str().unwrap()];
    let changed = set("Robe 3BA", "meshes\\robe", "cuirass").replace("Arms", "Legs");
    data.sets("Robe", &[changed]);
    let (_, text) = build(mesh_with(&[32, 33], &[arm, hand]), &list);
    assert_eq!(found(&text), "feet", "{text}");
    // What is no longer built is forgotten.
    let leave = ["--leave", "meshes\\robe\\cuirass"];
    build(Vec::new(), &[&leave[..], &list].concat());
    let state = fs::read_to_string(data.output().join("Atrium build.txt")).unwrap();
    assert!(!state.contains("lost: "), "{state}");
    // A part without its bones is still there, and arms that were no part of their own are not missed.
    fs::write(&below, mesh_with(&[33, 37], &[hand, arm, foot])).unwrap();
    let (_, text) = build(mesh_with(&[32, 37], &[hand]), &list);
    assert_eq!(found(&text), "", "{text}");
    // A new version of the mod repairs it.
    data.sets("Robe", &[set("Robe 3BA", "meshes\\robe", "cuirass")]);
    let (_, text) = build(mesh_with(&[32, 33, 37], &[arm, hand, foot]), &list);
    assert_eq!(found(&text), "", "{text}");
    assert!(!data.json().contains("has no "), "{}", data.json());
}

#[test]
fn says_which_cloth_cannot_move() {
    let data = Data::new("cannot_move");
    data.write("SKSE/Plugins/hdtSMP64.dll", "");
    let new = data.0.with_file_name("new.nif");
    let all = [
        "meshes/actors/character/character assets/femalebody_0.nif",
        "meshes/actors/character/character assets/femalebody_1.nif",
        "meshes/robe/cuirass_0.nif",
        "meshes/robe/cuirass_1.nif",
    ];
    // It is built again after a change of its sliders.
    let build = |names: &[&str], slider: &str| {
        let robe = set("Robe 3BA", "meshes\\robe", "cuirass").replace("Arms", slider);
        data.sets("Robe", &[robe]);
        fs::write(&new, mesh(names)).unwrap();
        let mut command = data.stand_in();
        command
            .env("STAND_IN_MESH", &new)
            .env("STAND_IN_MAKES", lines(&data.output(), &all));
        let (code, text) = finish(command);
        assert_eq!(code, 0, "{text}");
        text
    };
    let why = "its physics file Robe.xml is missing, so nothing on it moves in the game. Reinstall its mod";
    // The body has the same mesh here, but it is not built again.
    let robe = format!("{{\"set\":\"Robe 3BA\",\"why\":\"{why}\"");
    let says = || data.json().contains(&robe);

    let mark = "HDT Skinned Mesh Physics Object";
    let file = "Data\\SKSE/Plugins\\Physics\\Robe.xml";
    let text = build(&["Robe", file, mark], "Arms");
    assert!(text.contains(why), "{text}");
    assert!(says());
    // It can come later, and go again.
    let loose = "SKSE/Plugins/Physics/Robe.xml";
    data.write(loose, "<system/>");
    assert!(!says());
    fs::remove_file(data.0.join(loose)).unwrap();
    assert!(says());
    // The game also finds it in an archive.
    let archive = |name: &str| mesh::archive(3, &[(name, Vec::new())]);
    let packed = data.0.join("Robe.bsa");
    fs::write(&packed, archive("skse\\other\\robe.xml")).unwrap();
    assert!(says());
    fs::write(&packed, archive("SKSE\\Plugins\\Physics\\Robe.xml")).unwrap();
    assert!(!says());
    fs::remove_file(&packed).unwrap();
    // Without the mod for it, nothing moves, and that is said once for all.
    let fsmp = data.0.join("SKSE/Plugins/hdtSMP64.dll");
    fs::remove_file(&fsmp).unwrap();
    assert!(!says());
    fs::write(&fsmp, "").unwrap();
    assert!(says());
    // A name alone is no link to a file, and a link can lack one.
    build(&["Robe", file], "Legs");
    assert!(!says());
    build(&["Robe", file, mark], "Hips");
    assert!(says());
    build(&["Robe", ".xm", "é.xml.bak", mark], "Belly");
    assert!(!says());
}

#[test]
fn builds_the_version_that_is_installed() {
    let data = Data::new("installed");
    let slides = data.0.join("CalienteTools/BodySlide");
    let versions = [
        ("3BA Body", vec!["3BA", "Spine", "Neck"]),
        (
            "3BA NeverNude",
            vec!["3BA", "Spine", "Neck", "Bra", "Panty"],
        ),
        (
            "3BA NeverNude Physics",
            vec!["3BA", "Spine", "Neck", "Bra", "Panty", "Physics"],
        ),
    ];
    fs::create_dir_all(slides.join("ShapeData/x")).unwrap();
    for (name, names) in &versions {
        fs::write(slides.join(format!("ShapeData/x/{name}.nif")), mesh(names)).unwrap();
    }
    let sets = versions.each_ref().map(|(name, _)| {
        let source = format!("</DataFolder><SourceFile>{name}.nif</SourceFile>");
        let folder = BODY.replace("meshes", "Meshes");
        by_body_slide(&set(name, &folder, "FemaleBody").replace("</DataFolder>", &source))
    });
    data.sets("3BA", &sets);
    let body = data.0.join(BODY.replace('\\', "/"));
    fs::create_dir_all(&body).unwrap();
    let installed = |names: &[&str]| {
        fs::write(body.join("femalebody_1.nif"), mesh(names)).unwrap();
        data.build(&[], &[]);
        (data.chosen("3BA"), data.why("FemaleBody") == "null")
    };
    // BodySlide adds this name to what it builds.
    for (name, names) in &versions {
        let built = [&names[..], &["BODYTRI"]].concat();
        assert_eq!(installed(&built), (vec![name.to_string()], false));
    }
    let first = vec![versions[0].0.to_owned()];
    let foreign = ["3BA", "a", "b", "c", "d", "e"];
    assert_eq!(installed(&foreign), (first.clone(), true), "another mod");
    assert!(installed(&["3BA", "Spine", "Neck", "Bra"]).1, "between two");

    // A choice in BodySlide counts more.
    let path = format!("{BODY}\\femalebody");
    let choice = format!(
        "<BuildSelection><OutputChoice path=\"{path}\" choice=\"3BA NeverNude\"/></BuildSelection>"
    );
    data.body_slide("BuildSelection.xml", &choice);
    assert_eq!(installed(&["3BA", "Spine", "Neck"]).0, ["3BA NeverNude"]);

    // Atrium knows what is below the mesh of the last build.
    data.body_slide("BuildSelection.xml", "");
    let (list, own) = (body.join("list"), body.join("own.nif"));
    let below = |file: &str| {
        let line = format!("{}/FemaleBody_1.nif\t{file}\r\n", BODY.replace('\\', "/"));
        fs::write(&list, line).unwrap();
        let list = ["--beneath", list.to_str().unwrap()];
        data.build(&[], &list);
        let text = data.run("plan", &[&list[..], &["--json"]].concat()).1;
        (data.chosen("3BA"), text.contains("\"why\":null},\"sets\""))
    };
    // Another mod with a body does not replace it, but later clothing without a mesh counts.
    let hide = |name: &str| set(name, "meshes\\hide", "cuirass");
    data.sets(
        "Slider",
        &[set("3BA with a belt", BODY, "femalebody"), hide("Hide 3BA")],
    );
    let shapes = mesh(&["Hide", "Spine", "Neck"]);
    fs::write(slides.join("ShapeData/x/Hide.nif"), &shapes).unwrap();
    data.write("meshes/hide/cuirass_1.nif", "");
    fs::write(data.0.join("meshes/hide/cuirass_1.nif"), &shapes).unwrap();
    let source = "</DataFolder><SourceFile>Hide.nif</SourceFile>";
    data.sets(
        "Armor",
        &[hide("Old Hide 3BA").replace("</DataFolder>", source)],
    );
    fs::write(body.join("femalebody_1.nif"), mesh(&versions[1].1)).unwrap();
    let mods = data.mods(&["armor.osp\tArmor", "3BA.osp\t3BA", "slider.osp\tSlider"]);
    data.build(&[], &["--mods", &mods]);
    assert_eq!(data.chosen("3BA"), ["3BA NeverNude", "Hide 3BA"]);
    data.sets("Slider", &[]);
    data.sets("Armor", &[]);

    fs::write(&own, mesh(&versions[2].1)).unwrap();
    let physics = vec![versions[2].0.to_owned()];
    assert_eq!(below(own.to_str().unwrap()), (physics, false));
    assert_eq!(below(""), (first, true), "no mod has this mesh");
}

/// Files of the stand-in, one in each line.
fn lines(folder: &Path, files: &[&str]) -> String {
    let files = files
        .iter()
        .map(|file| folder.join(file).to_str().unwrap().to_owned());
    files.collect::<Vec<_>>().join("\n")
}

#[test]
fn a_build_can_be_stopped_and_goes_on_later() {
    let (data, all) = with_clothing("stopped");
    data.body_slide("Config.xml", "<Config/>");
    let output = data.output();
    let (calls, progress) = (
        output.with_file_name("calls"),
        output.join("Atrium progress.txt"),
    );
    let _ = fs::remove_file(&calls);
    let _ = fs::remove_dir_all(&output);
    let whole = output.with_file_name("whole.nif");
    fs::write(&whole, mesh(&["Body"])).unwrap();
    let mut command = data.stand_in();
    command
        .env("STAND_IN_FIRST", lines(&output, &all[..3]))
        .env("STAND_IN_MESH", &whole);
    command.arg("--until-closed").env("STAND_IN_WAITS", "60");
    command.stdin(Stdio::piped()).stderr(Stdio::piped());
    let mut build = command.spawn().unwrap();
    let start = Instant::now();
    while fs::read_to_string(&progress).unwrap_or_default() != "2 3" {
        assert!(start.elapsed() < Duration::from_secs(30));
        thread::sleep(Duration::from_millis(20));
    }
    assert!(build.try_wait().unwrap().is_none());
    // It was just writing this one.
    let half = output.join(all[2]);
    fs::write(&half, &mesh(&["Body"])[..70]).unwrap();
    drop(build.stdin.take());
    let ended = build.wait_with_output().unwrap();
    let said = String::from_utf8(ended.stderr).unwrap();
    assert!(said.contains("The build was stopped."), "{said}");
    assert!(start.elapsed() < Duration::from_secs(40));
    // Half of it is worse than none.
    assert!(!half.exists() && output.join(all[1]).exists());
    // Everything around it is as before.
    let config = data.0.join("CalienteTools/BodySlide/Config.xml");
    assert!(!config.with_file_name("Atrium preset.xml").exists() && !progress.exists());
    assert_eq!(fs::read_to_string(config).unwrap(), "<Config/>");

    // What was finished stays, and the next build only does the rest.
    let json = data.json();
    let rest = json.starts_with("{\"needed\":true,") && json.contains("\"changed\":2}");
    assert!(rest && json.contains("\"failed\":[]"), "{json}");
    assert_eq!(data.reasons(), ["stopped", "stopped"]);
    assert_eq!(data.build_again(&all[2..], &[]).0, 0);
    assert_eq!(data.chosen("3BA"), ["Iron 3BA", "Silk 3BA"]);
    assert!(!progress.exists());
}

#[test]
fn says_why_an_outfit_has_to_be_built() {
    let (data, all) = with_clothing("to_build");
    let shapes = |value: u8| {
        let mine = preset("Mine", "3BA").replace("\"4\"", &format!("\"{value}\""));
        data.presets(&[mine]);
    };
    shapes(4);
    let _ = fs::remove_dir_all(data.output());
    assert_eq!(data.reasons(), ["new"; 3]);
    assert_eq!(data.build(&all, &[]).0, 0);
    assert!(data.reasons().is_empty());

    // One is new, one is another one now, and somebody deleted the mesh of the third.
    data.sets("More", &[set("Wool 3BA", "meshes\\wool", "robe")]);
    let slides = data.0.join("CalienteTools/BodySlide/SliderSets");
    for file in fs::read_dir(&slides).unwrap() {
        let file = file.unwrap().path();
        let text = fs::read_to_string(&file).unwrap();
        let (before, silk) = text.split_once("Silk 3BA").unwrap_or((&text, ""));
        let silk = silk.replacen("Arms", "Legs", 1);
        if !silk.is_empty() {
            fs::write(file, format!("{before}Silk 3BA{silk}")).unwrap();
        }
    }
    fs::remove_file(data.output().join(all[0])).unwrap();
    assert_eq!(data.reasons(), ["gone", "changed", "new"]);
    // With another shape, that is the reason for all that were built before.
    shapes(5);
    assert_eq!(data.reasons(), ["shape", "shape", "shape", "new"]);
}

#[test]
fn the_progress_counts_over_all_bodies() {
    let data = Data::new("progress");
    data.sets("HIMBO", &[set("HIMBO Body", BODY, "malebody")]);
    let output = data.output();
    let _ = fs::remove_dir_all(&output);
    let folder = BODY.replace('\\', "/");
    let meshes = ["femalebody_0", "femalebody_1", "malebody_0", "malebody_1"];
    let meshes = meshes.map(|mesh| format!("{folder}/{mesh}.nif"));
    let all = lines(&output, &meshes.each_ref().map(String::as_str));
    let mut command = data.stand_in();
    command
        .env("STAND_IN_FIRST", all)
        .env("STAND_IN_WAITS", "1")
        .stdout(Stdio::null());
    let mut build = command.spawn().unwrap();
    let mut seen = Vec::new();
    while build.try_wait().unwrap().is_none() {
        let now = fs::read_to_string(output.join("Atrium progress.txt")).unwrap_or_default();
        if !now.is_empty() && seen.last() != Some(&now) {
            seen.push(now);
        }
        thread::sleep(Duration::from_millis(10));
    }
    seen.retain(|now| now != "0 2");
    assert_eq!(seen, ["1 2", "2 2"]);
}

#[test]
fn a_mesh_from_a_moment_ago_is_not_a_new_one() {
    let (data, all) = with_clothing("moment");
    let there = || all.map(|file| data.output().join(file).exists());
    assert_eq!(data.build(&all, &[]).0, 0);
    // Another shape for all, and BodySlide says nothing about the last one.
    let other = |value: &str| data.presets(&[preset("Mine", "3BA").replace("\"4\"", value)]);
    other("\"5\"");
    assert_eq!(data.build_again(&all[..3], &[]).0, 2);
    assert!(data.json().contains("\"failed\":[{\"set\":\"Silk 3BA\","));
    // The old one has the old shape, so it does not stay.
    assert_eq!(there(), [true, true, true, false]);
    // If BodySlide does nothing at all, what is there stays until it works again.
    other("\"6\"");
    assert_eq!(data.build_again(&[], &[]).0, 2);
    assert_eq!(there(), [true, true, true, false]);
    assert!(data.json().contains("\"changed\":3}"), "{}", data.json());
}

#[test]
fn a_file_without_its_end_is_named_and_not_half_built() {
    let (data, all) = with_clothing("cut");
    let sets = [
        set("Fur 3BA", "meshes\\fur", "robe"),
        set("Wool 3BA", "meshes\\wool", "robe"),
    ];
    data.sets("Coats", &sets);
    let (_, text, _) = data.build(&all, &[]);
    assert!(
        text.contains("5 sets") && !text.contains("Coats.osp"),
        "{text}"
    );
    for cut in [
        &format!("<SliderSetInfo version=\"1\">{}", sets.concat()),
        "",
    ] {
        data.body_slide("SliderSets/Coats.osp", cut);
        let (_, text, _) = data.build(&all, &[]);
        assert!(
            text.contains("3 sets") && text.contains("Coats.osp"),
            "{text}"
        );
    }
    // One in which the user deleted all of them is whole.
    data.sets("Coats", &[]);
    let (_, text, _) = data.build(&all, &[]);
    assert!(!text.contains("Coats.osp"), "{text}");
}

#[test]
fn body_slide_never_gets_a_damaged_mesh() {
    let (data, all) = with_clothing("damaged");
    let source = "</DataFolder><SourceFile>robe.nif</SourceFile>";
    let iron = set("Iron 3BA", "meshes\\iron", "robe").replace("</DataFolder>", source);
    let iron = iron
        .replace(">x<", ">iron<")
        .replace("\"true\"", "\"false\"");
    data.sets("Iron 3BA", &[by_body_slide(&iron)]);
    let file = data
        .0
        .join("CalienteTools/BodySlide/ShapeData/iron/robe.nif");
    let whole = mesh(&["Body"]);
    fs::write(&file, &whole).unwrap();
    assert_eq!(data.build(&all, &[]).0, 0);
    let iron = data.output().join(all[2]);
    assert!(iron.exists());

    fs::write(&file, &whole[..whole.len() - 1]).unwrap();
    // There is nothing else to do, so BodySlide does not even start.
    let (code, _, calls) = data.build_again(&all, &[]);
    assert_eq!((code, &*calls), (2, ""));
    assert!(!iron.exists());
    let json = data.json();
    let cause = "\"causes\":[{\"why\":\"A mod has a damaged file.\"";
    assert!(
        json.contains(cause) && json.contains("\"changed\":0}"),
        "{json}"
    );
    // With others to build, it only gets these.
    data.presets(&[preset("Other", "3BA")]);
    assert_eq!(data.build_again(&all[..2], &[]).0, 2);
    assert_eq!(data.chosen("3BA"), ["CBBE 3BBB Body Amazing", "Silk 3BA"]);
    // The mod was installed again.
    fs::write(&file, &whole).unwrap();
    assert_eq!(data.build_again(&all[2..], &[]).0, 0);
    assert_eq!(data.chosen("3BA"), ["Iron 3BA", "Silk 3BA"]);
}

#[test]
fn half_a_mesh_does_not_count_and_does_not_stay() {
    let (data, all) = with_clothing("half");
    let output = data.output();
    fs::create_dir_all(&output).unwrap();
    let half = output.with_file_name("half.nif");
    let build = |bytes: &[u8]| {
        fs::write(&half, bytes).unwrap();
        let mut command = data.stand_in();
        command
            .env("STAND_IN_MESH", &half)
            .env("STAND_IN_MAKES", lines(&output, &all));
        finish(command).0
    };
    let whole = mesh(&["Body"]);
    // The drive is full, for example.
    assert_eq!(build(&whole[..whole.len() - 1]), 2);
    assert!(!output.join(all[2]).exists());
    assert_eq!(build(&whole), 0);
    assert!(output.join(all[2]).exists());
    data.sets("Iron 3BA", &[]);
    assert_eq!(build(&whole), 0);
    assert!(!output.join(all[2]).exists());
}

/// With OBody NG it would keep one shape in the game, and nobody would know why.
#[test]
fn a_mesh_without_its_morphs_does_not_count() {
    let (data, all) = with_clothing("morphs");
    let output = data.output();
    fs::create_dir_all(&output).unwrap();
    let linked = output.with_file_name("linked.nif");
    fs::write(&linked, mesh(&["BODYTRI", "Body", "iron\\robe.tri"])).unwrap();
    let body = all[0].replace("_0.nif", ".tri");
    let [iron, silk] = [all[2], all[3]].map(|mesh| mesh.replace(".nif", ".tri"));
    let build = |more: &[&str]| {
        let mut command = data.stand_in();
        command
            .env("STAND_IN_MESH", &linked)
            .env("STAND_IN_MAKES", lines(&output, &[&all, more].concat()));
        finish(command)
    };
    let log = "x\nFailed to create TRI file to 'meshes/Iron\\robe.tri'!\ny";
    data.body_slide("Log_BS.txt", log);
    let (code, text) = build(&[&body, &silk]);
    assert_eq!(code, 2, "{text}");
    let why = "The new meshes could not be saved. Free up space on the drive or allow BodySlide in \
               your antivirus, then build again:\n  Iron 3BA\n  BodySlide: Failed to create";
    assert!(text.contains(why), "{text}");
    assert!(!output.join(all[2]).exists() && output.join(all[3]).exists());
    // Only that one again. An old file with morphs does not count: it can be for another body.
    fs::write(output.join(&iron), "old").unwrap();
    assert_eq!(build(&[]).0, 2);
    assert_eq!(data.chosen("3BA"), ["Iron 3BA"]);
    assert_eq!(build(&[&iron]).0, 0);

    // Some sets say that they have none, and the mesh of the mod can have such a link of its own.
    let iron = "CalienteTools/BodySlide/SliderSets/Iron 3BA.osp";
    let set = fs::read_to_string(data.0.join(iron)).unwrap();
    let set = set.replace("<OutputFile ", "<OutputFile PreventMorphFile=\"true\" ");
    data.write(iron, &set);
    fs::write(
        data.0
            .join("CalienteTools/BodySlide/ShapeData/iron/robe.osd"),
        "new one",
    )
    .unwrap();
    let (code, text) = build(&[]);
    assert_eq!(
        (code, data.chosen("3BA")),
        (0, vec!["Iron 3BA".into()]),
        "{text}"
    );
}

/// BodySlide does not write over a file that has something else in it than morphs.
#[test]
fn an_empty_file_does_not_stay_in_the_way_of_morphs() {
    let (data, all) = with_clothing("left_over");
    assert_eq!(data.build(&all, &[]).0, 0);
    let mesh = data.output().join(all[2]);
    let morphs = mesh.with_extension("tri");
    let of_a_head = "FRTRI003";
    for (inside, stays) in [
        ("", false),
        ("\0\0\0\0\0", false),
        ("PIRT", true),
        (of_a_head, true),
    ] {
        fs::write(&morphs, inside).unwrap();
        fs::remove_file(&mesh).unwrap();
        assert_eq!(data.build_again(&all[2..3], &[]).0, 0);
        assert_eq!(morphs.exists(), stays, "{inside:?}");
    }
}

#[test]
fn says_each_reason_once_and_what_to_do() {
    let data = Data::new("reasons");
    let of = |name: &str| {
        let source = format!("</DataFolder><SourceFile>{name}.nif</SourceFile>");
        let set = set(&format!("{name} 3BA"), &format!("meshes\\{name}"), "robe");
        by_body_slide(&set.replace("</DataFolder>", &source))
    };
    data.body_slide("BodySlide.exe", "");
    data.sets("Armor", &["Iron", "Steel", "Hide"].map(of));
    data.sets("Robes", &["Silk", "Wool", "Fur"].map(of));
    let whole = mesh(&["Body"]);
    let shapes = data.0.join("CalienteTools/BodySlide/ShapeData/x");
    fs::create_dir_all(&shapes).unwrap();
    for name in ["Steel", "Silk", "Wool", "Fur"] {
        fs::write(shapes.join(format!("{name}.nif")), &whole).unwrap();
    }
    fs::write(shapes.join("Fur.nif"), &whole[..whole.len() - 3]).unwrap();
    // Windows does not care about upper and lower case.
    let output = data.output().display().to_string().to_uppercase();
    let output = output.replace('/', "\\");
    let said = [
        ("Iron", "Entrada: Iron.nif"),
        ("Hide", "Entrada: Hide.nif"),
        ("Steel", "Something odd"),
        ("Silk", &format!("No: {output}/meshes\\Silk\\robe_1.nif")),
        ("Fur", "Entrada: Fur.nif"),
    ];
    let line = |(name, why): (&str, &str)| format!("Failed to build '{name} 3BA': {why}\n");
    let log = said.map(line).concat();
    let mods = data.mods(&["cbbe.osp\tCBBE", "armor.osp\tArmor 1.2", "robes.osp\tRobes"]);
    let body = format!("{}/femalebody", BODY.replace('\\', "/"));
    let meshes = [format!("{body}_0.nif"), format!("{body}_1.nif")];
    let meshes = meshes.each_ref().map(String::as_str);
    assert_eq!(data.build(&meshes, &["--mods", &mods]).0, 2);
    data.body_slide("Log_BS.txt", &log);
    let own = data.output();
    let plan = |more: &[&str]| {
        data.run("plan", &[&[own.to_str().unwrap()], more].concat())
            .1
    };
    let text = plan(&["--mods", &mods, "--json"]);
    let output = output.replace('\\', "\\\\");
    let expected = [
        "\"failed\":[{\"set\":\"Hide 3BA\",\"why\":\"Entrada: Hide.nif\"},",
        "{\"set\":\"Iron 3BA\",\"why\":\"Entrada: Iron.nif\"},",
        "{\"set\":\"Fur 3BA\",\"why\":\"Entrada: Fur.nif\"},",
        "{\"set\":\"Silk 3BA\",",
        &format!("\"why\":\"No: {output}/meshes\\\\Silk\\\\robe_1.nif\"}},"),
        "{\"set\":\"Steel 3BA\",\"why\":\"Something odd\"},{\"set\":\"Wool 3BA\",\"why\":null}],",
        "\"causes\":[{\"why\":\"Armor 1.2 is missing BodySlide files.\",",
        "\"fix\":\"Reinstall it, and select the BodySlide files if its installer asks.\",",
        "\"mod\":\"Armor 1.2\",\"sets\":[\"Hide 3BA\",\"Iron 3BA\"]},",
        "{\"why\":\"Robes has a damaged file.\",\"fix\":\"Download it again and reinstall it.\",",
        "\"mod\":\"Robes\",\"sets\":[\"Fur 3BA\"]},",
        "{\"why\":\"The new meshes could not be saved.\",\"fix\":\"Free up space on the drive or allow ",
        "BodySlide in your antivirus, then build again.\",\"mod\":null,\"sets\":[\"Silk 3BA\"]},",
        "{\"why\":\"BodySlide cannot read the files of Armor 1.2.\",\"fix\":\"Reinstall the mod, ",
        "or look for an update.\",\"mod\":\"Armor 1.2\",\"sets\":[\"Steel 3BA\"]},",
        "{\"why\":\"BodySlide stopped without giving a reason.\",\"fix\":\"Build again. ",
        "If it keeps failing, reinstall BodySlide 6.1 or newer.\",",
        "\"mod\":null,\"sets\":[\"Wool 3BA\"]}],",
    ];
    assert!(text.contains(&expected.concat()), "{text}");
    // Without Atrium the mods have no names.
    let text = plan(&[]);
    let why = "Not built. A mod is missing BodySlide files. Reinstall it, and select the \
               BodySlide files if its installer asks:\n  Hide 3BA\n  Iron 3BA\n  BodySlide: Entrada: Hide.nif\n";
    assert!(text.contains(why), "{text}");
}

#[test]
fn bodyslide_does_not_ask_for_the_game() {
    let data = Data::new("not_asked");
    let slides = data.0.join("CalienteTools/BodySlide");
    let file = slides.join("Config.xml");
    let seen = || {
        data.build(&[], &[]);
        assert!(!slides.join("Config.xml.atrium").exists());
        fs::read_to_string(data.output().with_file_name("config")).unwrap()
    };
    // Without a file, and as it comes with BodySlide.
    assert_eq!(seen(), "<Config><TargetGame>4</TargetGame></Config>");
    assert!(!file.exists());
    let new = "<Config>\n    <!-- 4 = SKYRIMSE -->\n    <TargetGame>-1</TargetGame>\n    <LogLevel>3</LogLevel></Config>";
    data.body_slide("Config.xml", new);
    let library = data.0.join("library.xml");
    fs::hard_link(&file, &library).unwrap();
    let settings = seen();
    assert!(
        settings.contains("<TargetGame>4<") && !settings.contains("-1"),
        "{settings}"
    );
    assert!(settings.contains("<LogLevel>3</LogLevel>"));
    assert_eq!(fs::read_to_string(&library).unwrap(), new);
    fs::write(&library, "<Config/>").unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "<Config/>",
        "still the same file"
    );

    // A build that was stopped does not cost the settings.
    data.body_slide("Config.xml", "<Config><TargetGame>4</TargetGame></Config>");
    data.body_slide("Config.xml.atrium", new);
    seen();
    assert_eq!(fs::read_to_string(&file).unwrap(), new);

    // It reads the sets in the Data folder, as this program does.
    let other = "<Config><TargetGame>4</TargetGame><ProjectPath>C:\\Other</ProjectPath></Config>";
    data.body_slide("Config.xml", other);
    assert_eq!(seen(), "<Config><TargetGame>4</TargetGame></Config>");
    assert_eq!(fs::read_to_string(&file).unwrap(), other);

    let chosen = "<Config><TargetGame>6</TargetGame></Config>";
    data.body_slide("Config.xml", chosen);
    assert_eq!(seen(), chosen);
    assert_eq!(fs::read_to_string(&file).unwrap(), chosen);
}

#[test]
fn names_clothing_that_has_no_files_for_bodyslide() {
    let data = Data::new("no_files");
    let ube = set("UBE Body Male", "Meshes\\!UBE\\Body", "malebody_tangent");
    data.sets("Armor", &[set("Iron CBBE", "Meshes\\Iron", "Body"), ube]);
    let ube = preset("Male", "UBE");
    data.presets(&[preset("Mine", "3BA"), ube.clone()]);
    let write = |file: &str, names: &[&str]| {
        data.write(file, "");
        fs::write(data.0.join(file), mesh(names)).unwrap();
    };
    let body = ["NPC Pelvis [Pelv]", "NPC Spine1 [Spn1]", "SkirtFBone01"];
    let more = |name| [&body[..], &[name]].concat();
    write("Meshes/Iron/Body_1.nif", &body);
    write("Meshes/Robe/Long_1.NIF", &body);
    write("Meshes/Robe/Long_0.nif", &body);
    // Many names, so that the start of the file is not enough.
    let long = "x".repeat(90_000);
    write("Meshes/Robe/Rich_1.nif", &more(&long));
    write(
        "Meshes/Robe/Hood_1.nif",
        &["NPC Head [Head]", "NPC Spine2 [Spn2]"],
    );
    write("Meshes/Robe/1stPersonLong_1.nif", &body);
    write("Meshes/Robe/Follows_1.nif", &more("BODYTRI"));
    write("Meshes/Robe/Tunic_1.nif", &more("ChildBody"));
    write("Meshes/Children/Robe_1.nif", &body);
    write("Meshes/Robe/m/Long_1.nif", &body);
    write("Meshes/Robe/Shirt_1.nif", &more("MaleUnderwearBody"));
    write(
        "Meshes/Actors/Character/FaceGenData/FaceGeom/a_1.nif",
        &body,
    );
    data.write("Meshes/Robe/Broken_1.nif", "Gamebryo");

    // Without a folder for its notes, it does not look at all meshes.
    let (_, text) = data.run("plan", &["--json"]);
    assert!(text.contains("\"noFiles\":null"));
    let women = ["Meshes\\\\Robe\\\\Long", "Meshes\\\\Robe\\\\Rich"];
    let found = |women: &[&str]| {
        let (_, text, _) = data.build(&[], &["--json"]);
        let list = format!("\"noFiles\":[\"{}\"]", women.join("\",\""));
        assert!(text.to_lowercase().contains(&list.to_lowercase()), "{text}");
    };
    found(&women);
    let (_, text, _) = data.build(&[], &[]);
    assert!(text.contains("These do not follow the body:\n"), "{text}");

    // With a body for men, their clothing counts too.
    data.sets("HIMBO", &[set("HIMBO Body", BODY, "malebody")]);
    data.presets(&[preset("Mine", "3BA"), preset("His", "HIMBO"), ube]);
    let men = ["Meshes\\\\Robe\\\\Shirt", "Meshes\\\\Robe\\\\m\\\\Long"];
    found(&[women, men].concat());
    let noted = |women: &[&str]| {
        let list = format!("\"noFiles\":[\"{}\"]", women.join("\",\""));
        let json = data.json();
        assert!(json.to_lowercase().contains(&list.to_lowercase()), "{json}");
    };
    noted(&[women, men].concat());
    fs::remove_file(data.0.join("Meshes/Robe/Shirt_1.nif")).unwrap();
    data.sets("Rich", &[set("Rich 3BA", "Meshes\\Robe", "Rich")]);
    noted(&[women[0], men[1]]);
}

#[test]
fn ube_stands_beside_the_other_body() {
    let data = Data::new("ube");
    let ube =
        |name: &str, path: &str, file: &str| set(name, &format!("meshes\\!UBE\\{path}"), file);
    let sets = [
        ube("UBE SE 2.0 Release Body", "Body", "femalebody_tangent"),
        ube("UBE SE 2.0 Release Body Male", "Body", "malebody_tangent"),
        ube("Silk", "Silk", "robe"),
        ube("Silk for him", "Silk\\m", "robe"),
        set("Silk 3BA", "meshes\\Silk", "robe"),
    ];
    data.sets("UBE", &sets);
    let mut presets = vec![
        preset("Mine", "3BA"),
        preset("Hers", "UBE"),
        preset("Male Shape", "UBE"),
    ];
    data.presets(&presets);
    let (code, text, _) = data.build(&[], &[]);
    assert!(
        text.contains("3BA: 2 sets with the preset \"Mine\""),
        "{text}"
    );
    assert!(
        text.contains("UBE: 2 sets with the preset \"Hers\""),
        "{text}"
    );
    let men = "UBE (men): 2 sets with the preset \"Male Shape\"";
    assert!(text.contains(men), "{text}");
    // Only a group says whose it is.
    let group = "<Group name=\"UBE\"/><Group name=\"men\"/>";
    let his = preset("Strong", "UBE").replace("<Group name=\"UBE\"/>", group);
    data.presets(&[&presets[..2], &[his]].concat());
    let (_, plan) = data.run("plan", &[]);
    assert!(
        plan.contains(&men.replace("Male Shape", "Strong")),
        "{plan}"
    );
    assert!(plan.contains("2 sets with the preset \"Hers\""), "{plan}");
    data.presets(&presets);
    assert!(!text.contains("Which"), "{code} {text}");
    assert_eq!(data.chosen("UBE"), ["UBE SE 2.0 Release Body", "Silk"]);
    assert_eq!(
        data.chosen("UBE (men)"),
        ["UBE SE 2.0 Release Body Male", "Silk for him"]
    );
    let json = data.json();
    for (set, body) in [
        ("Silk", "UBE"),
        ("Silk for him", "UBE (men)"),
        ("Silk 3BA", "3BA"),
    ] {
        let piece = json
            .split("{\"set\":")
            .find(|one| one.starts_with(&format!("\"{set}\",\"mesh\"")));
        let its = format!("\"body\":\"{body}\"");
        assert!(piece.is_some_and(|one| one.contains(&its)), "{set} {json}");
    }

    // A preset for women is none for men, but the one without a shape is for both.
    data.presets(&presets[..2]);
    let (_, text) = data.run("plan", &[]);
    assert!(
        text.contains("  UBE (men): no preset fits this body"),
        "{text}"
    );
    data.write("SKSE/Plugins/OBody.dll", "");
    presets.push(preset("UBE Zeroed", "UBE"));
    presets.push(preset("3BA Zeroed", "3BA"));
    data.presets(&presets);
    let (_, text) = data.run("plan", &[]);
    assert_eq!(text.matches("preset \"UBE Zeroed\"").count(), 2, "{text}");

    // The name of the file does not matter, only its folder.
    let other = ube("UBE Body", "Body", "femalebody");
    let tube = set("Tube top 3BA", "meshes\\Tube", "top");
    data.sets("UBE", &[&sets[2..], &[other, tube]].concat());
    let (code, text, _) = data.build(&[], &[]);
    assert_eq!(data.chosen("UBE"), ["UBE Body", "Silk"], "{code} {text}");
    assert!(data.chosen("3BA").contains(&"Tube top 3BA".into()));

    // Without the body, nobody can wear its clothing. One for children is none.
    let child = ube("UBE Child", "Body", "femalebody_tangent");
    data.sets("UBE", &[&sets[2..], &[child]].concat());
    let (_, text) = data.run("plan", &[]);
    assert!(
        !text.contains("UBE:") && text.contains("not made for a body that is installed"),
        "{text}"
    );
}

#[test]
fn a_reference_is_only_built_if_there_is_nothing_else() {
    let data = Data::new("reference");
    let reference = set("HIMBO Ref - Merged Body", BODY, "malebody");
    let body = set("HIMBO Vanilla Body", BODY, "malebody");
    data.presets(&[preset("Mine", "3BA"), preset("His", "HIMBO")]);
    data.sets("HIMBO", &[reference.clone(), body]);
    let (_, text, _) = data.build(&[], &[]);
    assert_eq!(data.chosen("HIMBO"), ["HIMBO Vanilla Body"]);
    assert!(!text.contains("fits as well as"), "{text}");
    let other = set("HIMBO A Reference", BODY, "malebody");
    data.sets(
        "HIMBO",
        &[other, set("HIMBO Vanilla Body", BODY, "malebody")],
    );
    data.build(&[], &[]);
    assert_eq!(data.chosen("HIMBO"), ["HIMBO Vanilla Body"]);
    data.sets("HIMBO", &[reference]);
    data.build(&[], &[]);
    assert_eq!(data.chosen("HIMBO"), ["HIMBO Ref - Merged Body"]);
}

#[test]
fn starts_the_bodyslide_in_the_data_folder() {
    let data = Data::new("program");
    let (calls, output) = (data.output().with_file_name("calls"), data.output());
    let start = || {
        let _ = fs::remove_file(&calls);
        let mut command = data.command("build");
        command.arg(&output).env("STAND_IN_CALLS", &calls);
        command.env("STAND_IN_CONFIG", calls.with_file_name("config"));
        command.env("STAND_IN_MAKES", "");
        finish(command)
    };
    let (code, text) = start();
    assert!(code == 2 && text.contains("Only BodySlide can"), "{text}");
    let stand_in = Path::new(env!("CARGO_BIN_EXE_atrium-outfits"))
        .with_file_name("examples")
        .join(format!("stand_in{}", env::consts::EXE_SUFFIX));
    // As it is called since version 6.
    let program = data.0.join("CalienteTools/BodySlide/BodySlide.exe");
    fs::copy(stand_in, &program).unwrap();
    start();
    assert!(calls.exists());
    // One that is left from before does not matter.
    let old = program.with_file_name("BodySlide x64.exe");
    fs::write(&old, "broken").unwrap();
    start();
    assert!(calls.exists());
    // Another one, if the user names it.
    fs::write(&program, "broken").unwrap();
    assert!(data.build(&[], &[]).2.contains("-gbuild"));

    // An old one is not even started. The version is where Windows has it.
    let version = |major: u8, minor: u8| {
        let mark = [0xbd, 0x04, 0xef, 0xfe, 0, 0, 1, 0];
        [&b"MZ"[..], &mark, &[minor, 0, major, 0, 0, 0, 2, 0]].concat()
    };
    for (major, minor, fine) in [(5, 7, false), (6, 0, false), (6, 1, true), (7, 0, true)] {
        fs::write(&program, version(major, minor)).unwrap();
        // It only matters if it has to start.
        assert_eq!(data.run("plan", &[]).0, 0);
        let (_, text) = start();
        assert_eq!(!text.contains("Only BodySlide can"), fine, "{text}");
    }
    fs::rename(&program, &old).unwrap();
    fs::write(&old, version(5, 7)).unwrap();
    assert!(start().1.contains("Only BodySlide can"));
}

#[test]
fn what_bodyslide_saves_does_not_reach_the_library() {
    let data = Data::new("saves");
    let last = "<BodySlideConfig><SelectedPreset>Mine</SelectedPreset></BodySlideConfig>";
    data.body_slide("BodySlide.xml", last);
    let file = data.0.join("CalienteTools/BodySlide/BodySlide.xml");
    let library = data.0.with_file_name("library.xml");
    let _ = fs::remove_file(&library);
    fs::hard_link(&file, &library).unwrap();
    data.build(&[], &[]);
    let saved = fs::read_to_string(&file).unwrap();
    assert!(
        saved.starts_with(last) && saved.ends_with("<!-- saved -->"),
        "{saved}"
    );
    assert_eq!(fs::read_to_string(&library).unwrap(), last);
    assert!(!file.with_file_name("BodySlide.xml.atrium").exists());

    // Write-protected, it stays as it is, and the build goes on.
    let mut rights = fs::metadata(&file).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&file, rights.clone()).unwrap();
    assert!(data.build(&[], &[]).2.contains("-gbuild"));
    assert_eq!(fs::read_to_string(&file).unwrap(), saved);

    // The same for the others that it writes to, and for the one that we write.
    for name in [
        "BuildSelection.xml",
        "Log_BS.txt",
        "SliderGroups/Atrium build.xml",
    ] {
        let file = file.with_file_name(name);
        let before = fs::read_to_string(&file).unwrap_or_default();
        let _ = fs::remove_file(&library);
        fs::write(&file, &before).unwrap();
        fs::hard_link(&file, &library).unwrap();
        data.build(&[], &[]);
        fs::write(&file, "changed").unwrap();
        assert_eq!(fs::read_to_string(&library).unwrap(), before, "{name}");
        fs::remove_file(&file).unwrap();
    }
    #[allow(clippy::permissions_set_readonly_false)]
    rights.set_readonly(false);
    fs::set_permissions(&file, rights).unwrap();
}

#[test]
fn a_reason_names_the_real_folder() {
    let data = Data::new("real_folder");
    data.sets("Silk", &[set("Silk 3BA", "meshes\\silk", "robe")]);
    let body = ["_0", "_1"].map(|end| format!("{}/femalebody{end}.nif", BODY.replace('\\', "/")));
    data.build(&[&body[0], &body[1]], &[]);
    let log = "Failed to build 'Silk 3BA': No nif: C:\\ProgramData\\Atrium BodySlide\\robe.nif\n";
    data.body_slide("Log_BS.txt", log);
    let mut command = data.command("build");
    command
        .arg(data.output())
        .args(["--bodyslide", env!("CARGO_BIN_EXE_atrium-outfits")])
        .env("ProgramData", "C:\\ProgramData");
    let (_, text) = finish(command);
    let folder = data.0.join("CalienteTools").join("BodySlide");
    let why = format!("BodySlide: No nif: {}\\robe.nif", folder.display());
    assert!(text.contains(&why), "{text}");
}

#[test]
fn bodyslide_sees_a_plain_path() {
    let data = Data::new("D\u{e4}t\u{e4} & 100% !x! 'y'");
    data.body_slide("Config.xml", "<Config><Mine/></Config>");
    let (code, text, calls) = data.build(&[], &[]);
    // There, a link is made for it, and it is gone again.
    let preset = calls.lines().find(|line| line.ends_with("?Atrium build"));
    assert_eq!(preset.unwrap().is_ascii(), cfg!(windows), "{calls}");
    let settings = fs::read_to_string(data.0.with_file_name("config")).unwrap();
    assert!(
        settings.contains("<Mine/>"),
        "started in its folder: {settings}"
    );
    if let Some(folder) = std::env::var_os("ProgramData") {
        let link = Path::new(&folder).join("Atrium BodySlide");
        assert!(link.symlink_metadata().is_err());
    }
    assert!(
        data.0
            .join("CalienteTools/BodySlide/SliderSets/CBBE.osp")
            .exists()
    );

    // Where that does not help, it says why.
    assert!(
        code == 1 && text.contains("BodySlide finds nothing in "),
        "{text}"
    );
    let body = ["_0", "_1"].map(|end| format!("{}/femalebody{end}.nif", BODY.replace('\\', "/")));
    let (code, text, _) = data.build(&[&body[0], &body[1]], &[]);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_preset_can_be_for_one_body_only() {
    let data = Data::new("own_preset");
    data.sets("HIMBO", &[set("HIMBO Body", BODY, "malebody")]);
    let both = ["Zeroed Sliders", "Mine"].map(|name| preset(name, "3BA"));
    let men = ["Zeroed Sliders", "Mine"].map(|name| preset(name, "HIMBO"));
    data.presets(&[both, men].concat());
    let builds = |answers: &[&str]| {
        let answers: Vec<_> = answers.iter().flat_map(|a| ["--preset", a]).collect();
        let (_, text) = data.run("plan", &[&["--json"], &answers[..]].concat());
        let presets = text.split("\"preset\":\"").skip(1);
        let presets = presets.map(|rest| rest.split('"').next().unwrap().to_owned());
        presets.collect::<Vec<_>>()
    };
    let (zeroed, mine) = ("Zeroed Sliders", "Mine");
    assert_eq!(
        builds(&["HIMBO=Zeroed Sliders", "3BA=Mine"]),
        [mine, zeroed]
    );
    assert_eq!(
        builds(&["3BA=Zeroed Sliders", "HIMBO=Mine"]),
        [zeroed, mine]
    );
    // Without a body it counts for all, but one with a body wins.
    assert_eq!(builds(&["Mine", "HIMBO=Zeroed Sliders"]), [mine, zeroed]);
    // One for a body that is not there answers nothing, so each gets its only preset with a shape.
    assert_eq!(builds(&["BHUNP=Zeroed Sliders"]), [mine, mine]);
}

#[test]
fn bodyslide_finds_the_preset_whatever_its_name_is() {
    let data = Data::new("shape");
    let own = data.0.join("CalienteTools/BodySlide/Atrium preset.xml");
    let library = data.0.with_file_name("library_preset.xml");
    let _ = fs::remove_file(&library);
    fs::write(&own, "left from before").unwrap();
    fs::hard_link(&own, &library).unwrap();

    let presets = |presets: &[u8]| {
        let file = "CalienteTools/BodySlide/SliderPresets/all.xml";
        fs::write(data.0.join(file), presets).unwrap();
        let (_, text, calls) = data.build(&[], &[]);
        assert!(calls.contains("-gbuild") && !own.exists(), "{text}");
        let shape = fs::read_to_string(data.output().with_file_name("shape")).unwrap();
        let sliders = "<SetSlider name=\"Arms &amp; Legs\" size=\"big\" value=\"4\"/>";
        assert!(shape.contains(sliders), "{shape}");
        assert_eq!(shape.matches("<SetSlider").count(), 1, "{shape}");
    };
    // The sliders of others in the file do not get in.
    let other = |name| preset(name, "BHUNP").replace("Arms", "Legs");
    let file = |preset: &str| {
        let (before, after) = (other("First"), other("Last"));
        format!("<SliderPresets>{before}{preset}{after}</SliderPresets>")
    };
    let mine = preset("Mine", "3BA").replace("Arms", "Arms & Legs");
    presets(file(&mine).as_bytes());
    assert_eq!(fs::read_to_string(&library).unwrap(), "left from before");
    // BodySlide cuts the spaces off a name that it is given, and then finds none.
    presets(file(&mine.replace("Mine", " Mine ")).as_bytes());
    // It does not read a file with an error at all.
    presets(format!("<SliderPresets>{mine}").as_bytes());
    // The letters of old Windows are not UTF-8.
    let old = file(&mine.replace("Mine", "J\u{e4}ne"));
    presets(&old.chars().map(|c| c as u8).collect::<Vec<_>>());
}

#[test]
fn reads_the_sets_in_the_order_of_bodyslide() {
    let data = Data::new("order");
    // Folders come before files, and capital letters do not count. BodySlide only sees the first
    // of several with one name, so the others get another one.
    let of = |file: &str, name: &str, mesh: &str| {
        data.sets(file, &[set(name, &format!("meshes\\{mesh}"), "robe")]);
    };
    of("a", "Iron 3BA", "second");
    of("Z/b", "IRON 3BA", "first");
    of("B", "SILK 3BA", "silk\\second");
    of("c", "silk 3BA", "silk\\third");
    of("a2", "Silk 3BA", "silk\\first");
    // Old ones are in files that end with ".xml", and nothing else is read.
    let slides = data.0.join("CalienteTools/BodySlide/SliderSets");
    of("old", "Wool 3BA", "wool");
    fs::rename(slides.join("old.osp"), slides.join("old.xml")).unwrap();
    of("backup", "Fur 3BA", "fur");
    fs::rename(slides.join("backup.osp"), slides.join("backup")).unwrap();

    let (_, text, _) = data.build(&[], &[]);
    let sets = [
        "CBBE 3BBB Body Amazing",
        "IRON 3BA",
        "Iron 3BA (2)",
        "Silk 3BA",
        "SILK 3BA (2)",
        "silk 3BA (3)",
        "Wool 3BA",
    ];
    assert_eq!(data.chosen("3BA"), sets);
    assert!(!text.contains("BodySlide only sees the first"), "{text}");
}

#[test]
fn sets_with_the_same_name_are_all_built() {
    let data = Data::new("same_name");
    let sets = [
        set("Iron", "meshes\\iron", "robe"),
        // This name is taken, and stays with its own set.
        set("Iron (2)", "meshes\\iron2", "robe"),
    ];
    data.sets("a", &sets);
    // The same once more is no other outfit.
    data.sets("b", &sets[..1]);
    // Two in one file, of which the second has a name that XML has to write in another way.
    let more = ["meshes\\fur", "meshes\\late"].map(|path| set("Iron", path, "a &amp; b"));
    data.sets("c", &more);
    let slides = data.0.join("CalienteTools/BodySlide/SliderSets");
    let old = fs::read_to_string(slides.join("c.osp")).unwrap();
    let old = old
        .replace(" version=\"1\"", "")
        .replace("DataFolder", "SetFolder");
    fs::write(slides.join("c.osp"), old).unwrap();
    // Whatever names an add-on means the first one, and old letters cannot be copied.
    let add_on = |path| {
        let set = set("More", path, "robe").replace("SliderSet ", "SliderSetAddOn ");
        let set = set.replace("</SliderSet>", "</SliderSetAddOn>");
        set.replace(
            "<DataFolder>",
            "<BaseProject ProjectName=\"Iron\"/><DataFolder>",
        )
    };
    data.sets("d", &[add_on("meshes\\d"), add_on("meshes\\e")]);
    let letters = set("IRON", "meshes\\letters", "robe").replace(">x<", ">J\u{e4}<");
    let letters = format!("<SliderSetInfo version=\"1\">{letters}</SliderSetInfo>");
    let bytes: Vec<u8> = letters.chars().map(|c| c as u8).collect();
    fs::write(slides.join("e.osp"), bytes).unwrap();
    // Left from a build that was stopped.
    let own = slides.join("Atrium build");
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("0.osp"), "left from before").unwrap();
    data.sets("Atrium build/7", &[set("Iron (3)", "meshes\\old", "robe")]);

    let (_, text) = data.run("plan", &["--json"]);
    assert!(text.contains("\"twice\":[\"More\",\"IRON\"]"), "{text}");
    let (_, text, _) = data.build(&[], &[]);
    let chosen = [
        "CBBE 3BBB Body Amazing",
        "Iron",
        "Iron (2)",
        "Iron (3)",
        "Iron (4)",
        "More",
    ];
    let mut built = data.chosen("3BA");
    built.sort();
    assert_eq!(built, chosen, "{text}");
    let seen = fs::read_to_string(data.0.with_file_name("renamed")).unwrap();
    let of = |name: &str, path: &str| {
        let set = set(name, path, "a &amp; b").replace("DataFolder", "SetFolder");
        format!("<SliderSetInfo>\n{set}\n</SliderSetInfo>\n")
    };
    assert_eq!(seen.matches("<SliderSet ").count(), 2, "{seen}");
    for (name, path) in [("Iron (3)", "meshes\\fur"), ("Iron (4)", "meshes\\late")] {
        assert!(seen.contains(&of(name, path)), "{seen}");
    }
    assert!(!own.exists());
}

#[test]
fn a_body_without_clothing_is_not_built() {
    let data = Data::new("no_clothing");
    let men = [preset("His", "HIMBO"), preset("Strong", "HIMBO")];
    data.presets(&[&[preset("Mine", "3BA")][..], &men].concat());
    let (code, text) = data.run("plan", &["--body", "HIMBO", "--json"]);
    assert!(code == 0 && !text.contains("\"body\":\"HIMBO\""), "{text}");

    // Clothing alone has nobody to wear it.
    for file in ["3BA", "CBBE"] {
        data.sets(file, &[set("Iron 3BA", "meshes\\iron", "robe")]);
    }
    for old in [&[][..], &["--body", "3BA"]] {
        let (code, text, calls) = data.build(&[], old);
        assert!(code == 1 && calls.is_empty(), "{text}");
        assert!(text.contains("There is nothing to build"), "{text}");
    }
}

#[test]
fn clothing_goes_to_the_body_that_it_fits_best() {
    let data = Data::new("best");
    data.sets("HIMBO", &[set("HIMBO Body", BODY, "malebody")]);
    let both = set("Cape HIMBO CBBE", "meshes\\cape", "cape");
    let plain = set("Plain", "meshes\\plain", "robe");
    data.presets(&[preset("Mine", "3BA"), preset("His", "HIMBO")]);
    data.sets("Armor", &[both.clone(), plain.clone()]);
    data.build(&[], &[]);
    assert_eq!(data.chosen("HIMBO"), ["HIMBO Body", "Cape HIMBO CBBE"]);
    // It says nothing, so it is taken for a woman's, or for the only body that there is.
    assert_eq!(data.chosen("3BA"), ["CBBE 3BBB Body Amazing", "Plain"]);
    data.sets("3BA", &[]);
    data.sets("CBBE", &[]);
    data.build(&[], &[]);
    let men = ["HIMBO Body", "Cape HIMBO CBBE", "Plain"];
    assert_eq!(data.chosen("HIMBO"), men);
}

#[test]
fn the_own_preset_of_a_body_comes_first() {
    let data = Data::new("own_preset_first");
    let zeroed = |body: &str| preset(&format!("{body} Zeroed"), body);
    data.presets(&[zeroed("CBBE"), zeroed("3BA"), zeroed("BHUNP")]);
    data.write("SKSE/Plugins/AtriumLooks.dll", "");
    let last = "<BodySlideConfig><SelectedPreset>CBBE Zeroed</SelectedPreset></BodySlideConfig>";
    data.body_slide("BodySlide.xml", last);
    let (_, text) = data.run("plan", &[]);
    assert!(text.contains("preset \"3BA Zeroed\""), "{text}");
    data.body_slide("BodySlide.xml", "");

    // Without a group, the set and the name say for which body it is.
    fs::remove_dir_all(data.0.join("SKSE")).unwrap();
    let of = |name: &str, set: &str| {
        let preset = preset(name, "x").replace("<Group name=\"x\"/>", "");
        preset.replace("set=\"x\"", &format!("set=\"{set}\""))
    };
    data.presets(&[
        of("Slim", "BHUNP Body"),
        of("Mine", "CBBE 3BBB Body Amazing"),
    ]);
    let (code, text) = data.run("plan", &[]);
    assert!(code == 0 && text.contains("preset \"Mine\""), "{text}");
}

#[test]
fn racemenus_own_bodygen_gives_the_shape_too() {
    let data = Data::new("body_gen");
    data.sets("HIMBO", &[set("HIMBO Body", BODY, "malebody")]);
    data.presets(&[preset("Mine", "3BA"), preset("His", "HIMBO")]);
    let folder = "meshes/actors/character/BodyGenData";
    let presets = || {
        let (_, text) = data.run("plan", &["--json"]);
        let presets = text.split("\"preset\":\"").skip(1);
        let presets = presets.map(|rest| rest.split('"').next().unwrap().to_owned());
        presets.collect::<Vec<_>>()
    };
    let line = |line: &str| {
        data.write(&format!("{folder}/Shapes.esp/morphs.ini"), line);
        presets()
    };
    let (none, women) = (["Mine", "His"], ["Plain body", "His"]);
    let templates = "Slim=Other@1.0|ARMS@0.0:0.5\nCurvy = Hips@1.0, Arms@1.0\nStrong=Hips@1/Arms@1\n\
                     Back=RMWSword@1.0|RMWSword@2.0\nNothing=";
    data.write(&format!("{folder}/Shapes.esp/templates.ini"), templates);
    // Nothing reads it without RaceMenu, or without the plugin with this name.
    assert_eq!(line("All|Female=Slim"), none);
    data.write("SKSE/Plugins/skee64.dll", "");
    assert_eq!(presets(), none);
    data.write("Shapes.esp", "");
    assert_eq!(presets(), women);
    let why = "RaceMenu's BodyGen: sets the shapes in the game";
    assert!(data.run("plan", &[]).1.contains(why));

    assert_eq!(line("All|Male = Strong"), ["Mine", "Plain body"]);
    assert_eq!(line("# Mine\n\nall = Slim"), ["Plain body", "Plain body"]);
    assert_eq!(
        line("Skyrim.esm|All|Female|NordRace=Back,Nothing|Curvy"),
        women
    );
    for others in [
        "Follower.esp|D62=Slim",
        "Follower.esp|All|Female=Slim",
        "All|Female|MyOwnRace=Slim",
        "All|Female,Skyrim.esm|1BCC0=Slim",
        "#All|Female=Slim",
        "All|Female=",
        "All|Female=Nothing",
        "All|Female=Unknown",
        // The skeleton XPMSE chooses where weapons are worn with it.
        "All|Female=Back",
        "All|Female",
    ] {
        assert_eq!(line(others), none, "{others}");
    }

    line("All|Female=Slim");
    data.write("SKSE/Plugins/skee64.ini", "bEnableBodyGen = 0 ; off");
    assert_eq!(presets(), none);
    data.write(
        "SKSE/Plugins/skee64_custom.ini",
        "[Features]\nbEnableBodyGen=1",
    );
    assert_eq!(presets(), women);
}

#[test]
fn clothing_for_men_starts_with_the_shape_of_the_body() {
    let data = Data::new("starts");
    let slider = |name: &str, small: i32, big: i32| {
        format!("<Slider name=\"{name}\" small=\"{small}\" big=\"{big}\"/>")
    };
    let with =
        |set: String, sliders: &[String]| set.replace("<Slider name=\"Arms\"/>", &sliders.concat());
    let hidden =
        |name: &str, kind: &str| slider(name, 0, 100).replace("/>", &format!(" {kind}=\"true\"/>"));
    let names = ["Arms", "Chest", "Legs", "Belt", "Back", "Neck"];
    let body = names.map(|name| slider(name, 0, if name == "Neck" { 30 } else { 0 }));
    data.sets(
        "HIMBO",
        &[
            with(set("HIMBO Body", BODY, "malebody"), &body),
            with(
                set("Iron HIMBO", "meshes\\iron", "m"),
                &[
                    slider("Arms", 40, 60),
                    slider("Chest", 50, 70),
                    slider("Only here", 10, 10),
                    slider("Belt", 5, 5),
                    hidden("Back", "invert"),
                    slider("Neck", 0, 0),
                ],
            ),
            // In this one the slider takes the belt away.
            with(
                set("Silk HIMBO", "meshes\\silk", "m"),
                &[slider("Legs", 0, 0), hidden("Belt", "zap")],
            ),
        ],
    );
    let iron_3ba = with(
        set("Iron 3BA", "meshes\\iron", "f"),
        &[slider("Arms", 9, 9)],
    );
    data.sets("Iron", &[iron_3ba]);
    let his = preset("His", "HIMBO").replace("Arms", "Chest");
    data.presets(&[preset("Mine", "3BA"), his.clone()]);
    let meshes = [
        "meshes/actors/character/character assets/femalebody",
        "meshes/actors/character/character assets/malebody",
        "meshes/iron/m",
        "meshes/iron/f",
        "meshes/silk/m",
    ];
    let meshes = meshes.map(|mesh| [format!("{mesh}_0.nif"), format!("{mesh}_1.nif")]);
    let meshes: Vec<_> = meshes.iter().flatten().map(String::as_str).collect();
    let (code, text, _) = data.build(&meshes, &[]);
    assert_eq!(code, 0, "{text}");
    // The stand-in writes down what the last one was built with, which is the one for men.
    let shape = || {
        let shape = fs::read_to_string(data.output().with_file_name("shape")).unwrap();
        let sliders = shape.lines().filter(|line| line.contains("<SetSlider"));
        let values = sliders.map(|line| line.split('"').skip(1).step_by(2).collect::<Vec<_>>());
        values.map(|v| v.join(" ")).collect::<Vec<_>>()
    };
    let starts = ["Arms small 0", "Arms big 0", "Chest small 0"];
    let neck = ["Neck small 0", "Neck big 30"];
    assert_eq!(shape(), [&["Chest big 4"], &starts[..], &neck].concat());
    // Another start of the body only changes the clothing that starts elsewhere.
    let body = names.map(|name| slider(name, 0, if name == "Neck" { 20 } else { 0 }));
    let text = fs::read_to_string(data.0.join("CalienteTools/BodySlide/SliderSets/HIMBO.osp"));
    let (_, rest) = text.as_deref().unwrap().split_once("</SliderSet>").unwrap();
    let body = with(set("HIMBO Body", BODY, "malebody"), &body);
    let new = format!("<SliderSetInfo version=\"1\">{body}{rest}");
    data.body_slide("SliderSets/HIMBO.osp", &new);
    assert_eq!(data.build_again(&meshes, &[]).0, 0);
    assert_eq!(data.chosen("HIMBO"), ["HIMBO Body", "Iron HIMBO"]);
    assert!(shape().contains(&"Neck big 20".to_owned()));

    // Nor does new clothing change the others.
    let wool = set("Wool HIMBO", "meshes\\wool", "m");
    data.sets("Wool", &[with(wool, &[slider("Legs", 5, 5)])]);
    data.build_again(&meshes, &[]);
    assert_eq!(data.chosen("HIMBO"), ["Wool HIMBO"]);
    assert!(shape().contains(&"Legs big 0".to_owned()));
    data.sets("Wool", &[]);

    // A preset can say both at once.
    data.presets(&[preset("Mine", "3BA"), his.replace("\"big\"", "\"both\"")]);
    data.build_again(&meshes, &[]);
    assert!(!shape().contains(&"Chest small 0".to_owned()));

    // Women get their preset, and nothing else.
    data.sets("HIMBO", &[]);
    data.build(&meshes, &[]);
    assert_eq!(shape(), ["Arms big 4"]);
}

#[test]
fn clothing_gets_the_sliders_of_an_add_on_for_the_body() {
    let data = Data::new("conform");
    data.sets("Iron", &[set("Iron 3BA", "meshes\\iron", "robe")]);
    let add_on = |of: &str, path: &str, file: &str| {
        let link = format!("<BaseProject ProjectName=\"{of}\"/><DataFolder>");
        let set = set("More", path, file).replace("SliderSet", "SliderSetAddOn");
        data.sets("More", &[set.replace("<DataFolder>", &link)]);
        data.build(&[], &[]).2.contains("--conformaddons")
    };
    assert!(!data.build(&[], &[]).2.contains("--conformaddons"));
    assert!(add_on("CBBE 3BBB Body Amazing", BODY, "femalebody"));
    assert!(!add_on("Iron 3BA", "meshes\\iron", "robe"));
    // This body is not the one that is built.
    assert!(!add_on("CBBE Body", BODY, "femalebody"));
}

#[test]
fn says_that_autoslide_builds_the_same() {
    let data = Data::new("autoslide");
    let named = || {
        data.run("plan", &[])
            .1
            .contains("AutoSlide: changes the same")
    };
    assert!(!named());
    data.write("SKSE/Plugins/AutoSlide.dll", "");
    assert!(named());
    data.write("SKSE/Plugins/AutoSlide.ini", "[General]\nbEnabled = true");
    assert!(named());
    data.write("SKSE/Plugins/AutoSlide.ini", "[General]\nbEnabled = False");
    assert!(!named());
}

#[test]
fn single_parts_of_an_outfit_can_be_taken_off() {
    let data = Data::new("parts");
    let robe = |name: &str, parts: &[&str]| {
        let all = parts
            .iter()
            .map(|part| format!("<Slider name=\"{part}\" zap=\"true\" small=\"0\" big=\"0\"/>"));
        let sliders = "<Slider name=\"Arms\"/>".to_owned() + &all.collect::<String>();
        let set = set(name, &format!("meshes\\{name}"), "robe");
        set.replace("<Slider name=\"Arms\"/>", &sliders)
    };
    let hidden = "No Cape\" hidden=\"true";
    let sets = [
        robe(
            "Silk 3BA",
            &["No Belt", "RemovePouches", "No Skirt", hidden],
        ),
        robe("Iron 3BA", &["No Belt"]),
    ];
    data.sets("Robes", &sets);
    let slide = data.0.join("CalienteTools/BodySlide");
    let own = "<BuildSelection>\n<ZapChoice project=\"Other\" zap=\"Hood\" choice=\"true\"/>\n</BuildSelection>\n";
    data.body_slide("BuildSelection.xml", own);
    let all = [
        "meshes/Silk 3BA/robe_0.nif",
        "meshes/Silk 3BA/robe_1.nif",
        "meshes/Iron 3BA/robe_0.nif",
        "meshes/Iron 3BA/robe_1.nif",
        "meshes/actors/character/character assets/femalebody_0.nif",
        "meshes/actors/character/character assets/femalebody_1.nif",
    ];
    let ticked = || fs::read_to_string(data.0.with_file_name("ticked")).unwrap();
    let is_back = || {
        assert_eq!(
            fs::read_to_string(slide.join("BuildSelection.xml")).unwrap(),
            own
        );
        assert!(!slide.join("BuildSelection.xml.before").exists());
    };
    let json = data.json();
    // Only what is over the clothes, and only what BodySlide itself lets people choose.
    let parts = "\"parts\":{\"No Belt\":\"Belt\",\"RemovePouches\":\"Pouches\"}";
    assert!(json.contains(parts), "{json}");
    assert!(!json.contains("Skirt") && !json.contains("Cape"), "{json}");
    assert_eq!(data.build_again(&all, &[]).0, 0);
    assert_eq!(ticked(), own);

    let list = data.0.with_file_name("answers");
    let answers = |text: &str| {
        fs::write(&list, text).unwrap();
        ["--answers", list.to_str().unwrap()]
    };
    // Neither a part that covers somebody nor one that is gone can be given by hand.
    let given = "off\tSilk 3BA\tNo Belt\noff\tSilk 3BA\tNo Skirt\noff\tSilk 3BA\tScarf\noff\tGone\tNo Belt\n";
    let more = answers(given);
    assert_eq!(data.build_again(&all, &more).0, 0);
    assert_eq!(data.chosen("3BA"), ["Silk 3BA"]);
    let line = "<ZapChoice project=\"Silk 3BA\" zap=\"No Belt\" choice=\"true\"/>";
    let xml = ticked();
    assert!(
        xml.contains(line) && xml.contains("project=\"Other\""),
        "{xml}"
    );
    assert_eq!(xml.matches("<ZapChoice").count(), 2, "{xml}");
    is_back();
    // The same answer again builds nothing, and without it the belt is back.
    assert!(data.build_again(&all, &more).2.is_empty());

    // After a build that was stopped, the file of the user is still there.
    fs::rename(
        slide.join("BuildSelection.xml"),
        slide.join("BuildSelection.xml.before"),
    )
    .unwrap();
    data.body_slide("BuildSelection.xml", &xml);
    assert!(data.build_again(&all, &more).2.is_empty());
    is_back();
    assert_eq!(data.build_again(&all, &[]).0, 0);
    assert_eq!(data.chosen("3BA"), ["Silk 3BA"]);
    assert_eq!(ticked(), own);
    is_back();

    // Whoever never ticked anything in BodySlide has no such file afterwards either.
    fs::remove_file(slide.join("BuildSelection.xml")).unwrap();
    assert_eq!(data.build_again(&all, &more).0, 0);
    assert!(ticked().contains(line));
    assert!(!slide.join("BuildSelection.xml").exists());
    // What is ticked in BodySlide already is not offered.
    data.body_slide(
        "BuildSelection.xml",
        &format!("<BuildSelection>{line}</BuildSelection>"),
    );
    let json = data.json();
    assert!(
        json.contains("\"parts\":{\"RemovePouches\":\"Pouches\"}"),
        "{json}"
    );
}
