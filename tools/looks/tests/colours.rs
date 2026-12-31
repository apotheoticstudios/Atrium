//! Gives made-up skins plain colours, and looks at what the page gets for each.
#[path = "../../clothing/tests/made_nif/mod.rs"]
mod made_nif;
#[allow(dead_code)]
#[path = "setup/mesh.rs"]
mod mesh;
mod setup;

use made_nif::dds;
use mesh::archive;
use serde_json::{Value, json};
use setup::Setup;
use std::fs;
use std::process::Command;

/// As they are in the textures, and as the page gets them.
const LIGHT: ([u8; 3], &str) = ([200, 160, 140], "#e2b59e");
const DARK: ([u8; 3], &str) = ([60, 40, 30], "#7c523e");
const RED: [u8; 3] = [255, 0, 0];

/// A square in one colour. Its first rows are of another one.
fn square(side: usize, [red, green, blue]: [u8; 3], other: usize) -> Vec<u8> {
    let rows = (0..side).flat_map(|row| {
        let colour = match row < other {
            true => [0, 0, 90, 255],
            false => [blue, green, red, 255],
        };
        colour.repeat(side)
    });
    rows.collect()
}

fn texture(colour: [u8; 3]) -> Vec<u8> {
    dds(b"BGRA", [32; 2], 1, &square(32, colour, 12))
}

impl Setup {
    fn skin(&self, file: &str, bytes: &[u8]) {
        self.write(&format!("textures/OSkin/{file}.dds"), bytes);
    }

    /// The name of each skin, and its colour.
    fn colours(&self, more: &[&str]) -> Vec<(String, Value)> {
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
        program.arg("choices").arg(self.0.data()).args(more);
        let output = program.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let choices: Value = serde_json::from_slice(&output.stdout).unwrap();
        let skins = choices["skins"].as_array().unwrap().iter();
        let name = |skin: &Value| skin["name"].as_str().unwrap().to_owned();
        skins
            .map(|skin| {
                let colour = skin.get("colour").cloned();
                (name(skin), colour.unwrap_or(json!("none")))
            })
            .collect()
    }
}

fn expected(all: &[(&str, &str)]) -> Vec<(String, Value)> {
    let all = all.iter();
    all.map(|(name, colour)| ((*name).to_owned(), json!(colour)))
        .collect()
}

#[test]
fn a_skin_has_the_colour_of_its_face() {
    let setup = Setup::new("a_skin_has_the_colour_of_its_face", &[]);
    // The first of its sexes counts, and the face before all else.
    setup.skin("Fair/female/femalehead", &texture(LIGHT.0));
    for other in [
        "female/femalehands_1",
        "female/femalebody_1",
        "male/malehead",
        "khajiitfemale/femalehead",
        "female/femalehead_msn",
    ] {
        setup.skin(&format!("Fair/{other}"), &texture(DARK.0));
    }
    // Without a face it is that of the hands, and then that of the body.
    setup.skin("Rough/female/femalehands_1", &texture(DARK.0));
    setup.skin("Rough/female/femalebody_1", &texture(LIGHT.0));
    setup.skin("Oak/male/malebody_1", &texture(DARK.0));
    // Only the small one of the two sizes counts.
    let sizes = [square(64, RED, 0), square(32, LIGHT.0, 0)].concat();
    setup.skin("Small/femalehead", &dds(b"BGRA", [64; 2], 2, &sizes));
    // An archive only has lower case.
    let packed = [("textures\\oskin\\packed\\femalehead.dds", texture(DARK.0))];
    setup.write("Packed.bsa", &archive(3, &packed));
    let mix = json!({ "skinMixes": { "Mix": { "base": "Fair" } } });
    let file = "SKSE/Plugins/OSkin/oskin_includes/some.json";
    setup.write(file, mix.to_string().as_bytes());
    let all = [
        ("Fair", LIGHT.1),
        ("Oak", DARK.1),
        ("packed", DARK.1),
        ("Rough", DARK.1),
        ("Small", LIGHT.1),
        ("Mix", LIGHT.1),
    ];
    assert_eq!(setup.colours(&[]), expected(&all));
}

#[test]
fn the_skin_of_a_single_mod_has_a_colour_too() {
    let setup = Setup::new("the_skin_of_a_single_mod", &[]);
    fs::remove_dir_all(setup.0.data().join("textures/OSkin")).unwrap();
    fs::remove_file(setup.0.data().join("SKSE/Plugins/OSkin.dll")).unwrap();
    let library = setup.0.0.join("library.dds");
    fs::write(&library, texture(DARK.0)).unwrap();
    let head = "textures/actors/character/female/femalehead.dds";
    setup.write(head, &texture(LIGHT.0));
    let files = |name: &str, folder: &str, from: &str| {
        ["body_1", "hands_1", "head"].map(|part| {
            format!("{name}\ttextures/actors/character/{folder}/female{part}.dds\t{from}\n")
        })
    };
    let library = library.to_str().unwrap();
    let list = [
        files("Other", "female", library),
        files("Gone", "female", "/not/there.dds"),
        // Women wear it already, and those of the cats do not.
        files("Now", "female", ""),
        files("Now", "khajiitfemale", library),
    ];
    let path = setup.0.0.join("skins.txt");
    fs::write(&path, list.concat().concat()).unwrap();
    let all = [("Other", DARK.1), ("Gone", "none"), ("Now", LIGHT.1)];
    let found = setup.colours(&["--skins", path.to_str().unwrap()]);
    assert_eq!(found, expected(&all));
}

#[test]
fn a_skin_without_a_readable_texture_is_still_there() {
    let setup = Setup::new("a_skin_without_a_readable_texture", &[]);
    let good = texture(LIGHT.0);
    setup.skin("Cut/femalehead", &good[..good.len() - 1]);
    setup.skin("Empty/femalehead", b"");
    // As large as no texture is.
    let huge = dds(b"DXT5", [u32::MAX; 2], u32::MAX, &[7; 99]);
    setup.skin("Huge/femalehead", &huge);
    setup.skin("Map/femalehead_msn", &good);
    // Packed, but not as it says.
    let stuck = [("textures\\oskin\\stuck\\femalehead.dds", vec![9; 40])];
    setup.write("Stuck.bsa", &archive(7, &stuck));
    let names = ["Cut", "Empty", "Fair", "Huge", "Map", "Rough", "stuck"];
    let all = names.map(|name| (name, "none"));
    assert_eq!(setup.colours(&[]), expected(&all));
}
