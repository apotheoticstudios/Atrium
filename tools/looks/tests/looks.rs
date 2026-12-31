//! Runs the program on made-up meshes and archives. The shapes have names and numbers, but no points.
#[path = "setup/mesh.rs"]
mod mesh;

use mesh::{BODY, Mesh, PHYSICS, SPINE, archive, numbers};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

const ASSETS: &str = "meshes/actors/character/character assets";
const WOMEN: &str = "meshes/actors/character/character assets female";

fn morphs(shape: &str, names: &[&str]) -> Vec<u8> {
    let short = |text: &str| [&[text.len() as u8], text.as_bytes()].concat();
    let mut file = [b"PIRT\x01\0", &short(shape)[..]].concat();
    file.extend((names.len() as u16).to_le_bytes());
    for name in names {
        // One point: its number, then how far it moves.
        file.extend([short(name), numbers(&[0]), vec![1, 0], vec![0; 8]].concat());
    }
    file
}

/// An archive with empty files.
fn names(files: &[&str]) -> Vec<u8> {
    let files: Vec<_> = files.iter().map(|file| (*file, Vec::new())).collect();
    archive(3, &files)
}

/// A Data folder that goes when the test ends.
struct Data(PathBuf);

impl Drop for Data {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Data {
    /// 3BA with everything that belongs to it, so that nothing is wrong.
    fn new(test: &str) -> Self {
        let data = Self(Path::new(env!("CARGO_TARGET_TMPDIR")).join(test));
        let _ = fs::remove_dir_all(&data.0);
        for weight in [0, 1] {
            data.mesh(&format!("femalebody_{weight}"), &BODY);
            for part in ["hands", "feet"] {
                data.mesh(&format!("female{part}_{weight}"), &BODY);
            }
        }
        let tri = morphs("3BA", &["Arms", "BreastsNewSH"]);
        data.write(&format!("{ASSETS}/femalebody.tri"), &tri);
        data.skeletons(&[SPINE, PHYSICS]);
        for part in ["body_1", "hands_1", "head"] {
            for map in ["", "_msn"] {
                let file = format!("textures/actors/character/female/female{part}{map}.dds");
                data.write(&file, b"DDS ");
            }
        }
        data.write(
            "Skyrim - Meshes0.bsa",
            &names(&["meshes\\actors\\a.nif", "meshes\\armor\\b.nif"]),
        );
        data.write(
            "Skyrim - Textures0.bsa",
            &names(&["textures\\actors\\game.dds"]),
        );
        data
    }

    fn write(&self, file: &str, bytes: &[u8]) {
        let file = self.0.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }

    fn remove(&self, file: &str) {
        fs::remove_file(self.0.join(file)).unwrap();
    }

    fn mesh(&self, name: &str, mesh: &Mesh) {
        self.write(&format!("{ASSETS}/{name}.nif"), &mesh.bytes());
    }

    fn skeletons(&self, bones: &[&str]) {
        for name in ["skeleton_female", "skeletonbeast_female"] {
            let skeleton = Mesh { bones, ..BODY };
            self.write(&format!("{WOMEN}/{name}.nif"), &skeleton.bytes());
        }
    }

    fn obody_with(&self, presets: &[(&str, &str)]) {
        self.write("SKSE/Plugins/OBody.dll", b"");
        for (at, (name, group)) in presets.iter().enumerate() {
            let text = format!(
                "<SliderPresets><Preset name=\"{name}\" set=\"x\"><Group name=\"{group}\"/>\
                 </Preset></SliderPresets>"
            );
            let file = format!("CalienteTools/BodySlide/SliderPresets/{at}.xml");
            self.write(&file, text.as_bytes());
        }
    }

    fn body_sets(&self, sets: &[&str]) {
        for set in sets {
            self.set(set, "femalebody", "");
        }
    }

    fn set(&self, name: &str, mesh: &str, how: &str) {
        let text = format!(
            "<SliderSetInfo><SliderSet name=\"{name}\"><OutputPath>{}</OutputPath>\
             <OutputFile {how}>{mesh}</OutputFile></SliderSet></SliderSetInfo>",
            ASSETS.replace('/', "\\")
        );
        let file = format!("CalienteTools/BodySlide/SliderSets/{name}.osp");
        self.write(&file, text.as_bytes());
    }

    fn check(&self, more: &[&str]) -> (i32, String) {
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
        let output = program.arg("check").arg(&self.0).args(more).output();
        let output = output.unwrap();
        let text = [output.stdout, output.stderr].concat();
        (
            output.status.code().unwrap(),
            String::from_utf8(text).unwrap(),
        )
    }

    /// Certainly wrong, for this reason and no other.
    fn is_wrong(&self, why: &str) {
        self.has("Does not fit:\n", why);
    }

    /// The same, and right again with a new body.
    fn needs_new_body(&self, why: &str) {
        self.has(
            "The body must be built again, in BodySlide with \"Build Morphs\":\n",
            why,
        );
    }

    fn has(&self, title: &str, why: &str) {
        let (code, text) = self.check(&["--skin", "Skin for CBBE"]);
        assert_eq!(code, 2, "{text}");
        let wrong = text.split_once(title).expect(&text).1;
        let wrong = wrong.split("\n\n").next().unwrap().trim_end();
        assert!(wrong.contains(why), "{text}");
        assert_eq!(wrong.lines().count(), 1, "{text}");
    }

    /// Only a guess, for this reason and no other.
    fn is_doubtful(&self, why: &str) {
        let (code, text) = self.check(&["--skin", "Skin for CBBE"]);
        assert_eq!(code, 0, "{text}");
        let look = text.split_once("it is a guess:\n").unwrap().1;
        let look = look.split("\n\n").next().unwrap().trim_end();
        assert!(look.contains(why), "{text}");
        assert_eq!(look.lines().count(), 1, "{text}");
    }
}

const ALL_WELL: &str =
    "Women: a body from a mod, 3BA\nMen: the body of the game\n\nNothing is certainly wrong.\n";

#[test]
fn a_complete_body_is_right() {
    let data = Data::new("complete");
    let expected = (0, ALL_WELL.to_owned());
    assert_eq!(data.check(&["--skin", "Skin for CBBE"]), expected);
    let (code, text) = data.check(&[]);
    assert_eq!(code, 0);
    assert!(text.contains("for which body the skin is"), "{text}");
}

#[test]
fn a_skeleton_must_have_the_bones_of_the_body() {
    let data = Data::new("skeleton");
    data.skeletons(&["npc spine [spn0]", "l breast01"]);
    assert_eq!(data.check(&["--skin", "CBBE"]).1, ALL_WELL);
    data.remove(&format!("{WOMEN}/skeletonbeast_female.nif"));
    data.is_wrong("The body moves with physics, and that needs XP32 Maximum Skeleton");
    data.skeletons(&[SPINE]);
    data.remove(&format!("{WOMEN}/skeletonbeast_female.nif"));
    let name = |file: &str| format!("{WOMEN}/{file}.nif").replace('/', "\\");
    let [person, beast] = ["skeleton_female", "skeletonbeast_female"].map(name);
    let pack = |flags, bones| {
        let mesh = Mesh { bones, ..BODY };
        data.write("Mod.bsa", &archive(flags, &[(&beast, mesh.bytes())]));
    };
    pack(3, BODY.bones);
    data.is_wrong("missing in skeleton_female.nif. Install");
    data.remove(&format!("{WOMEN}/skeleton_female.nif"));
    data.write("Good.bsa", &archive(3, &[(&person, BODY.bytes())]));
    assert_eq!(data.check(&["--skin", "CBBE"]).1, ALL_WELL);
    pack(3, &[SPINE]);
    data.is_wrong("missing in skeletonbeast_female.nif. Install");
    // It says that it is packed, but it is not.
    pack(7, BODY.bones);
    let (code, text) = data.check(&["--skin", "CBBE"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("skeletonbeast_female.nif is in an archive that cannot"),
        "{text}"
    );
}

#[test]
fn both_weights_must_be_of_one_body() {
    let data = Data::new("weights");
    data.body_sets(&["CBBE 3BBB Body Amazing"]);
    let other = Mesh { points: 41, ..BODY };
    data.mesh("femalebody_1", &other);
    data.needs_new_body("from two different bodies");
    data.remove(&format!("{ASSETS}/femalebody_1.nif"));
    data.needs_new_body("only one of them is from a mod");
}

#[test]
fn hands_and_feet_belong_to_the_body() {
    let data = Data::new("hands");
    for file in ["femalehands_0", "femalehands_1"] {
        data.remove(&format!("{ASSETS}/{file}.nif"));
    }
    data.is_doubtful("no mod brings femalehands.");
}

#[test]
fn morphs_must_be_of_the_same_body() {
    let data = Data::new("morphs");
    data.body_sets(&["CBBE 3BBB Body Amazing"]);
    let file = format!("{ASSETS}/femalebody.tri");
    data.write(&file, &morphs("BaseShape", &["Arms"]));
    data.needs_new_body("femalebody.tri is for another body");
    data.write(&file, &morphs("3BA", &["Arms", "BreastsSSH"]));
    data.needs_new_body("two bodies at once");
    data.write(&file, b"PIRT\x09\0");
    data.is_wrong("femalebody.tri is damaged");
    data.remove(&file);
    data.needs_new_body("femalebody.tri, which is not there");
}

#[test]
fn a_body_without_a_name_is_known_by_its_morphs() {
    let data = Data::new("by_morphs");
    let body = Mesh {
        shape: "BaseShape",
        ..BODY
    };
    data.mesh("femalebody_0", &body);
    data.mesh("femalebody_1", &body);
    let tri = morphs("BaseShape", &["BreastsSSH"]);
    data.write(&format!("{ASSETS}/femalebody.tri"), &tri);
    let (_, text) = data.check(&["--skin", "Skin for UNP"]);
    assert!(
        text.starts_with("Women: a body from a mod, UNP or BHUNP\n"),
        "{text}"
    );
    data.is_doubtful("the skin \"Skin for CBBE\" is for CBBE, the body is UNP or BHUNP");
}

#[test]
fn another_shape_needs_morphs() {
    let data = Data::new("obody");
    data.body_sets(&["CBBE 3BBB Body Amazing"]);
    let body = Mesh { morphs: "", ..BODY };
    data.mesh("femalebody_0", &body);
    data.mesh("femalebody_1", &body);
    assert_eq!(data.check(&["--skin", "CBBE"]).1, ALL_WELL);
    data.obody_with(&[]);
    data.needs_new_body("cannot change its shape");
    data.remove("SKSE/Plugins/OBody.dll");
    for engine in ["AtriumLooks", "autoBodyAE"] {
        let dll = format!("SKSE/Plugins/{engine}.dll");
        data.write(&dll, b"");
        data.needs_new_body("cannot change its shape");
        data.remove(&dll);
    }
}

#[test]
fn a_body_that_nobody_can_build_again_says_so() {
    let data = Data::new("stuck");
    let body = Mesh { morphs: "", ..BODY };
    data.mesh("femalebody_0", &body);
    data.mesh("femalebody_1", &body);
    data.obody_with(&[]);
    // Files for something else do not help.
    data.set("Hands", "femalehands", "");
    data.is_wrong("in the game. BodySlide has no files to build this body.");
    data.set("Stiff", "femalebody", "PreventMorphFile=\"true\"");
    data.is_wrong("in the game. Its maker turned that off.");
    data.set("CBBE 3BBB Body Amazing", "femalebody", "");
    data.needs_new_body("cannot change its shape in the game");
}

#[test]
fn only_one_mod_may_change_the_shape() {
    let data = Data::new("two_for_the_shape");
    data.write("SKSE/Plugins/autoBodyAE.dll", b"");
    assert_eq!(data.check(&["--skin", "CBBE"]).1, ALL_WELL);
    data.obody_with(&[]);
    data.is_wrong("OBody NG and AutoBody AE both");
}

#[test]
fn presets_for_another_body_are_named() {
    let data = Data::new("presets");
    data.obody_with(&[
        ("Mine", "3BA"),
        ("Fits too", "CBBE"),
        ("Nobody knows", "Something"),
        ("Armor BHUNP", "BHUNP"),
        ("Wrong", "BHUNP"),
        ("For men", "HIMBO"),
    ]);
    let hidden =
        "<SliderPresets><Preset name=\"Hidden\"><Group name=\"UNP\"/></Preset></SliderPresets>";
    let file = "CalienteTools/BodySlide/SliderPresets/More/hidden.xml";
    data.write(file, hidden.as_bytes());
    data.is_doubtful("exclude them: Wrong");
    data.remove("SKSE/Plugins/OBody.dll");
    assert_eq!(data.check(&["--skin", "CBBE"]).1, ALL_WELL);
}

#[test]
fn bodyslide_must_have_the_files_of_the_body() {
    let data = Data::new("bodyslide");
    data.body_sets(&["CBBE 3BBB Body Amazing", "CBBE Body"]);
    assert_eq!(data.check(&["--skin", "CBBE"]).1, ALL_WELL);
    data.body_sets(&["BHUNP 3BBB Advanced"]);
    data.is_doubtful("files of several bodies: 3BA, BHUNP");
    data.remove("CalienteTools/BodySlide/SliderSets/CBBE 3BBB Body Amazing.osp");
    data.remove("CalienteTools/BodySlide/SliderSets/CBBE Body.osp");
    data.is_doubtful("files for BHUNP, but the body is 3BA");
}

#[test]
fn a_skin_must_be_complete() {
    let data = Data::new("skin");
    let folder = "textures/actors/character/female";
    data.remove(&format!("{folder}/femalehands_1.dds"));
    data.is_doubtful("it has no femalehands_1.dds.");
    let head = "Textures\\Actors\\Character\\female\\FemaleHands_1.dds";
    data.write("ccBGSSSE001-Fish.bsa", &names(&[head]));
    data.is_doubtful("it has no femalehands_1.dds.");
    data.write("Skin.bsa", &names(&[head]));
    assert_eq!(data.check(&["--skin", "CBBE"]).1, ALL_WELL);
    data.write("textures/OSkin/Pack for BHUNP/female/a.dds", b"");
    data.is_doubtful("the skin \"Pack for BHUNP\"");
}

#[test]
fn textures_of_the_body_must_be_there() {
    let data = Data::new("textures");
    let body = Mesh {
        texture: "Actors/Character/extra.dds",
        ..BODY
    };
    data.mesh("femalebody_0", &body);
    data.is_wrong("textures\\actors\\character\\extra.dds, which is not there");
    data.write("Skyrim - Textures1.bsa", b"BSA\0 damaged");
    let (code, text) = data.check(&["--skin", "CBBE"]);
    assert_eq!(code, 0, "unread archives leave nothing certain: {text}");
    assert!(text.contains("Textures1.bsa: is too short"), "{text}");
}

#[test]
fn meshes_must_be_readable_and_for_this_game() {
    let data = Data::new("readable");
    let old = Mesh {
        version: 83,
        ..BODY
    };
    data.mesh("femalehands_0", &old);
    data.is_wrong("femalehands_0.nif is for the Skyrim of 2011");
    for end in [0, 30, 60, 200, 400] {
        let bytes = &BODY.bytes()[..end];
        data.write(&format!("{ASSETS}/femalehands_0.nif"), bytes);
        data.is_wrong("femalehands_0.nif is damaged");
    }
}

/// A fixed limit: nothing here reads or names what belongs to children.
#[test]
fn files_of_children_are_never_read() {
    let data = Data::new("children");
    for name in ["childbody_0", "childbody_1", "childhands_0"] {
        data.write(&format!("{ASSETS}/{name}.nif"), b"not a mesh");
    }
    data.write(&format!("{WOMEN}/skeleton_child.nif"), b"not a mesh");
    data.obody_with(&[("Child UNP", "BHUNP"), ("teen_shape", "UNP")]);
    fs::create_dir_all(data.0.join("textures/OSkin/Kids UNP")).unwrap();
    let skins = ["--skin", "CBBE", "--skin", "Children UNP"];
    assert_eq!(data.check(&skins), (0, ALL_WELL.to_owned()));
}

#[test]
fn looks_in_the_rules_must_be_for_the_body() {
    let data = Data::new("looks_in_the_rules_must_be_for_the_body");
    data.obody_with(&[("Round UNP", "UNP"), ("Round", "3BBB")]);
    data.write("textures/OSkin/Fair UNP/a.dds", b"");
    data.write("textures/OSkin/Fair CBBE/a.dds", b"");
    data.write("SKSE/Plugins/OSkin.dll", b"");
    data.write("Packed.bsa", &names(&["textures\\OSkin\\Packed\\a.dds"]));
    let rules = r#"{"rules": [{"name": "All", "presets": ["Round UNP", "Round"],
        "skins": ["Fair UNP", "Fair CBBE", "Packed"]}]}"#;
    data.write("rules.json", rules.as_bytes());
    // A plugin without anything in it.
    let plugin = [
        b"TES4",
        &numbers(&[18, 0, 0, 0, 0])[..],
        b"HEDR\x0C\0",
        &[0; 12],
    ]
    .concat();
    data.write("Empty.esp", &plugin);
    data.write("plugins.txt", b"*Empty.esp");
    let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
    program.arg("write").arg(&data.0);
    program.args(["plugins.txt", "rules.json", "output"].map(|name| data.0.join(name)));
    let output = program.output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(0), "{text}");
    let guess = text.split_once("it is a guess:\n").unwrap().1;
    assert_eq!(
        guess,
        "  All: \"Round UNP\" is for UNP, the body is CBBE or 3BA\n  \
         All: \"Fair UNP\" is for UNP, the body is CBBE or 3BA\n"
    );
}

#[test]
fn a_wrong_call_explains_itself() {
    let data = Data::new("call");
    for more in [&["--skin"][..], &["too much"]] {
        let (code, text) = data.check(more);
        assert_eq!(code, 1);
        assert!(text.starts_with("atrium-looks check"), "{text}");
    }
}
