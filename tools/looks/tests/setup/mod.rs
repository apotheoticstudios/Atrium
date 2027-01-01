//! A small game with made-up people, and the program that is run on it.
#![allow(dead_code)]
#[path = "../../../plugins/tests/made_up/mod.rs"]
pub mod made_up;

use made_up::{FACTIONS, Folder, MASTER, Made, TRAITS, base, link, race_data, text};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const PERSON: u32 = 0x900;
pub const NORD: u32 = 0x901;
pub const ELF: u32 = 0x902;
pub const WOLF: u32 = 0x903;
/// The flag of the race says it.
pub const CHILD: u32 = 0x904;
/// A mod took the flag away, and only the name says it.
pub const CHILD_WITHOUT_FLAG: u32 = 0x905;
pub const GUARDS: u32 = 0x906;
pub const MAGE: u32 = 0x907;
pub const MAN: u32 = 0;
pub const WOMAN: u32 = 1;

pub fn race(plugin: Made, id: u32, name: &str, child: bool, keyword: u32) -> Made {
    let fields = [race_data(child, 1.0), link("KWDA", keyword)];
    plugin.record("RACE", id, name, &fields)
}

pub fn npc(plugin: Made, id: u32, name: &str, sex: u32, race: u32, more: &[Vec<u8>]) -> Made {
    let fields = [&[base(sex, 0), link("RNAM", race)], more].concat();
    plugin.record("NPC_", id, name, &fields)
}

/// The game: races, and three adults.
pub fn game() -> Made {
    let game = Made::new(MASTER, &[]).record("KYWD", PERSON, "ActorTypeNPC", &[]);
    let game = race(game, NORD, "NordRace", false, PERSON);
    let game = race(game, ELF, "HighElfRace", false, PERSON);
    let game = race(game, WOLF, "WolfRace", false, NORD);
    let game = race(game, CHILD, "NordRaceChild", true, PERSON);
    let game = race(game, CHILD_WITHOUT_FLAG, "KidRace", false, PERSON);
    let game = game.record("FACT", GUARDS, "GuardFaction", &[]);
    let game = game.record("CLAS", MAGE, "MageClass", &[]);
    let guard = [link("SNAM", GUARDS), text("FULL", "Anna Stone")];
    let game = npc(game, 0xA01, "Anna", WOMAN, NORD, &guard);
    let game = npc(game, 0xA02, "Bjorn", MAN, NORD, &[]);
    // Without a voice or anything else a record is nobody.
    let game = game.record("VTYP", 0x9F0, "FemaleElfHaughty", &[]);
    let celann = [link("CNAM", MAGE), link("VTCK", 0x9F0)];
    npc(game, 0xA03, "Celann", WOMAN, ELF, &celann)
}

pub fn children(game: Made) -> Made {
    let game = npc(game, 0xB01, "Dora", WOMAN, CHILD, &[]);
    let game = npc(game, 0xB02, "Erik", MAN, CHILD_WITHOUT_FLAG, &[]);
    let game = npc(game, 0xB03, "TownKid", WOMAN, NORD, &[]);
    // Both engines find it by the adult that it was made from.
    let game = game.from(0xB04, "LittleAnna", NORD, 0xA01, TRAITS);
    // An adult by its own words, but made from a child.
    game.from(0xB05, "Frida", NORD, 0xB02, FACTIONS)
}

/// Without any, or with all at 0, a preset is the body without a shape.
pub const SLIDER: &str = r#"<SetSlider name="Belly" size="big" value="10"/>"#;

pub struct Setup(pub Folder);

impl Setup {
    pub fn new(test: &str, plugins: &[(&str, Vec<u8>)]) -> Self {
        let setup = Self(Folder::new(test));
        setup.0.plugins(plugins);
        for (file, set, name) in [
            ("a", "CBBE Body", "Slim"),
            ("b", "CBBE Body", "Strong"),
            ("c", "HIMBO Body", "Tall"),
            ("d", "CBBE Body", "Slim Outfit"),
            ("inside/e", "CBBE Body", "Deep"),
        ] {
            let text = format!(
                "<SliderPresets><Preset name=\"{name}\" set=\"{set}\">{SLIDER}</Preset></SliderPresets>"
            );
            let file = format!("CalienteTools/BodySlide/SliderPresets/{file}.xml");
            setup.write(&file, text.as_bytes());
        }
        setup.write("SKSE/Plugins/OBody.dll", b"");
        setup.write("SKSE/Plugins/OSkin.dll", b"");
        for pack in ["Fair", "Rough"] {
            setup.write(&format!("textures/OSkin/{pack}/femalebody_1.dds"), b"DDS ");
        }
        setup
    }

    pub fn write(&self, file: &str, bytes: &[u8]) {
        let file = self.0.data().join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }

    pub fn output(&self, engine: &str) -> PathBuf {
        let folder = format!("SKSE/Plugins/{engine}/{}_includes", engine.to_lowercase());
        self.0
            .0
            .join("output")
            .join(folder)
            .join("~Atrium looks.json")
    }

    pub fn run(&self, rules: &Value) -> (i32, String) {
        let file = self.0.0.join("rules.json");
        fs::write(&file, rules.to_string()).unwrap();
        self.run_with(file.to_str().unwrap())
    }

    /// The program of the game, which says its version.
    pub fn skyrim(&self, version: &str) {
        says_version(&self.0.data().with_file_name("SkyrimSE.exe"), version);
    }

    /// What the page gets.
    pub fn plan(&self, rules: &Value) -> (i32, Value) {
        let file = self.0.0.join("rules.json");
        fs::write(&file, rules.to_string()).unwrap();
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
        program.arg("write").arg(self.0.data()).arg(self.0.list());
        let program = program.arg(file).arg(self.0.0.join("output"));
        let output = program.arg("--json").output().unwrap();
        let plan = serde_json::from_slice(&output.stdout).unwrap();
        (output.status.code().unwrap(), plan)
    }

    pub fn run_with(&self, rules: &str) -> (i32, String) {
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
        program.arg("write").arg(self.0.data()).arg(self.0.list());
        let over = self.0.0.join("over.txt");
        if over.exists() {
            program.arg("--over").arg(over);
        }
        let output = program.arg(rules).arg(self.0.0.join("output")).output();
        let output = output.unwrap();
        let text = [output.stdout, output.stderr].concat();
        let text = String::from_utf8(text).unwrap();
        (output.status.code().unwrap(), text)
    }
}

/// A made-up program or DLL that says its version.
pub fn says_version(file: &Path, version: &str) {
    let about = format!("ProductVersion\0\0{version}\0\0");
    let about: Vec<u8> = about.encode_utf16().flat_map(u16::to_le_bytes).collect();
    fs::write(file, [b"MZ made up ".to_vec(), about, vec![7; 99]].concat()).unwrap();
}
