//! Runs the program on made-up mods.
#[path = "../../plugins/tests/made_up/mod.rs"]
mod made_up;

use made_up::{Packed, archive};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

/// A Data folder that goes when the test ends.
struct Data(PathBuf);

impl Drop for Data {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const USER: &str = "MCM/Settings/Lamp.ini";
const HOTKEYS: &str = "MCM/Settings/keybinds.json";

impl Data {
    /// One mod with an option of each kind.
    fn new(test: &str) -> Self {
        let data = Self(Path::new(env!("CARGO_TARGET_TMPDIR")).join(test));
        let _ = fs::remove_dir_all(&data.0);
        let option = |kind: &str, id: &str, options: Value| json!({"type": kind, "id": id, "text": format!("${id}"), "valueOptions": options});
        let menu = json!({
            "modName": "Lamp",
            "displayName": "$Lamp",
            "content": [{"type": "text", "text": "Hello"}],
            "pages": [{
                "pageDisplayName": "$General",
                "content": [
                    {"type": "header", "text": "$Light"},
                    option("toggle", "bOn:Main", json!({"sourceType": "ModSettingBool"})),
                    option("slider", "fSize:Main",
                        json!({"sourceType": "ModSettingFloat", "min": 0, "max": 2.5, "step": 0.5})),
                    {"type": "header", "text": "Look"},
                    option("enum", "iShape:Look",
                        json!({"sourceType": "ModSettingInt", "options": ["$Round", "$Square"]})),
                    option("menu", "sStyle:Look", json!({"options": ["Old", "New"]})),
                    option("color", "rGlow:Look", json!({"sourceType": "ModSettingInt"})),
                    option("input", "sName:Look", json!({})),
                    option("keymap", "Toggle", json!({})),
                    {"type": "slider", "id": "", "text": "Burns",
                        "valueOptions": {"sourceType": "GlobalValue", "sourceForm": "Lamp.esp|800"}},
                    {"type": "empty"},
                ],
            }],
        });
        data.write("MCM/Config/Lamp/config.json", menu.to_string());
        data.write(
            "MCM/Config/Lamp/settings.ini",
            "[Main]\r\nbOn=1\r\nfSize=1.0\r\n[Look]\r\niShape=0\r\nsStyle=Old\r\n\
             rGlow=255,128,0\r\nsName=\r\n",
        );
        data
    }

    fn write(&self, file: &str, text: impl AsRef<[u8]>) {
        let file = self.0.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn text(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }

    fn run(&self, command: &str, more: &[&str]) -> Result<String, String> {
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-settings"));
        let output = program
            .arg(command)
            .arg(&self.0)
            .args(more)
            .output()
            .unwrap();
        if output.status.success() {
            Ok(String::from_utf8(output.stdout).unwrap())
        } else {
            Err(String::from_utf8(output.stderr).unwrap())
        }
    }

    fn list(&self) -> Value {
        serde_json::from_str(&self.run("list", &[]).unwrap()).unwrap()
    }

    /// The setting with this ID.
    fn setting(&self, id: &str) -> Value {
        let list = self.list();
        let settings = list["mods"][0]["pages"][0]["settings"].as_array().unwrap();
        settings
            .iter()
            .find(|setting| setting["id"] == id)
            .unwrap()
            .clone()
    }
}

#[test]
fn shows_every_setting_with_its_value_and_place() {
    let data = Data::new("shows");
    data.write(USER, "[main]\nBON=0\n");
    let list = data.list();
    assert_eq!(list["problems"], json!([]));
    assert_eq!(
        list["mods"][0]["pages"].as_array().unwrap().len(),
        1,
        "only pages with settings"
    );
    let settings = list["mods"][0]["pages"][0]["settings"].as_array().unwrap();
    let short: Vec<_> = settings
        .iter()
        .map(|s| {
            json!([
                s["id"],
                s["group"],
                s["kind"],
                s["place"],
                s["value"],
                s["default"]
            ])
        })
        .collect();
    let expected = json!([
        ["bOn:Main", "Light", "toggle", "file", false, true],
        ["fSize:Main", "Light", "slider", "file", 1.0, 1.0],
        ["iShape:Look", "Look", "list", "file", 0, 0],
        ["sStyle:Look", "Look", "list", "file", "Old", "Old"],
        ["rGlow:Look", "Look", "color", "file", "#ff8000", "#ff8000"],
        ["sName:Look", "Look", "text", "file", "", ""],
        ["Toggle", "Look", "key", "hotkeys", 0, 0],
        ["", "Look", "slider", "game", null, null],
    ]);
    assert_eq!(Value::from(short), expected);
    assert_eq!(settings[1]["max"], 2.5);
}

/// The form of `ControlMap_Custom.txt`, with some events for each device.
fn custom(blocks: [&[(u8, u32)]; 3]) -> Vec<u8> {
    let block = |events: &[(u8, u32)]| {
        let [high, low] = (3 + 5 * events.len() as u16).to_be_bytes();
        let mut block = vec![2, high, low];
        for (event, key) in events {
            block.push(*event);
            block.extend(key.to_be_bytes());
        }
        block
    };
    blocks.into_iter().flat_map(block).collect()
}

#[test]
fn shows_the_keys_of_the_game_and_those_that_the_player_changed() {
    let data = Data::new("keys/Data");
    let _ = fs::remove_file(data.0.join("../ControlMap_Custom.txt"));
    let game = || {
        let list = data.list();
        let game = list["game"].as_array().unwrap().iter();
        let game = game.map(|one| format!("{} {}", one["title"].as_str().unwrap(), one["key"]));
        (
            game.collect::<Vec<_>>().join(", "),
            list["problems"].clone(),
        )
    };
    assert_eq!(game(), (String::new(), json!([])), "without the map");

    // The wheel is 8 and 9, and moving the mouse is no key.
    let map = "// 1st field: the name\r\n//\r\n\r\n// Main Gameplay\t\t\r\n\
        Look\t\t0xff\t0xa\t0x000c\t0\t0\t0\r\nLeft Attack\t0xff\t0x1\t0x0100\t1\t1\t1\r\n\
        Toggle POV\t0x21\t0xff\t0x0008\t1\t1\t1\r\nZoom In\t0xff\t0x8\t0xff\r\n\
        Sneak\t0x1D\t0xff\t0x0040\r\nHotkey1\t0x02,0x4f\t0xff\t0xff\r\n\
        Multi-Screenshot\t0x1d+0xb7,0x9d+0xb7\t0xff\t0xff\r\nQuick Magic\t0x19\r\n\r\n\
        // Menu Mode\r\nAccept\t!0,Activate\t0xff\r\nUp\t0xc8\t0xff\t0xff\r\n";
    let files: [Packed; _] = [("controlmap.txt", 0, map.as_bytes())];
    let packed = archive(105, 0x3, &[("interface\\controls\\pc", &files)]);
    data.write("Skyrim - Interface.bsa", packed);
    let new =
        "Left Attack 257, Change view 33, Zoom In 264, Sneak 29, Hotkey 1 2, Hotkey 1 79, Magic 25";
    assert_eq!(game(), (new.into(), json!([])));
    // A map that a mod brings goes before the one in the archive.
    let loose = map.replace("0x19", "0x26");
    data.write("Interface/Controls/PC/controlmap.txt", loose);
    assert!(game().0.ends_with("Magic 38"));

    // Sneak is on G and on a button of the mouse, the view has no key, and event 200 is unknown.
    let board: &[_] = &[(4, 0x22), (2, 0xff), (200, 0x30)];
    let changed = custom([board, &[(1, 0xff), (4, 3)], &[(4, 0x40)]]);
    data.write("../ControlMap_Custom.txt", &changed);
    let mine = "Zoom In 264, Sneak 34, Sneak 259, Hotkey 1 2, Hotkey 1 79, Magic 38";
    assert_eq!(game(), (mine.into(), json!([])));
    // One in Data goes before it, and one that nobody can read changes nothing.
    data.write("ControlMap_Custom.txt", custom([&[(4, 0x23)], &[], &[]]));
    assert!(game().0.contains("Sneak 35"));
    let longer = [&changed[..], &[0]].concat();
    let half = [2, 0, 4, 0].repeat(3);
    for broken in [
        &longer,
        &half,
        &changed[1..],
        &changed[..changed.len() - 1],
        b"\x02\0",
        b"",
        b"Sneak\t0x22",
    ] {
        data.write("ControlMap_Custom.txt", broken);
        let (keys, problems) = game();
        assert!(keys.contains("Sneak 29"), "{keys}");
        assert!(
            problems[0]
                .as_str()
                .unwrap()
                .starts_with("ControlMap_Custom.txt: ")
        );
    }
}

#[test]
fn shows_the_keys_of_enb_and_reshade() {
    let data = Data::new("graphics/Data");
    let enb = "[PROXY]\r\nKeyEditor=65\r\n[INPUT]\r\n//shift\r\nKeyCombination=16\r\nKeyUseEffect=123 // F12\r\n\
               KeyFPSLimit=0\r\nKeyShowFPS=106\r\nKeyEditor=13\r\nKeyNew=65\r\nKeyFreeVRAM=x\r\n";
    data.write("../enblocal.ini", enb);
    let shade = "[GENERAL]\nKeyEffects=36,0,0,0\n[INPUT]\nForceShortcutModifiers=1\nKeyOverlay=36,0,0,0\n\
                 KeyEffects=145,1,0,1\nKeyReload=0,0,0,0\nKeyScreenshot=44\n";
    data.write("../ReShade.ini", shade);
    let dlls = ["../d3d11.dll", "../dxgi.dll"].map(|dll| data.0.join(dll));
    dlls.iter().for_each(|dll| drop(fs::remove_file(dll)));
    // Somebody took them out again, and left these files.
    assert_eq!(data.list()["game"], json!([]));
    fs::write(&dlls[1], "").unwrap();
    let shades = json!([
        { "title": "Open its window", "key": 199, "by": "ReShade" },
        { "title": "Turn it on or off", "key": "29+56+70", "by": "ReShade" },
        { "title": "Take a picture", "key": 183, "by": "ReShade" },
    ]);
    assert_eq!(data.list()["game"], shades);
    fs::write(&dlls[0], "").unwrap();
    let game = &data.list()["game"];
    let enbs = json!([
        { "title": "Turn it on or off", "key": "42+88", "by": "ENB" },
        { "title": "Show the frame rate", "key": 55, "by": "ENB" },
        { "title": "Open its window", "key": "42+28", "by": "ENB" },
    ]);
    assert_eq!(game.as_array().unwrap()[..3], enbs.as_array().unwrap()[..]);
    assert_eq!(
        game.as_array().unwrap()[3..],
        shades.as_array().unwrap()[..]
    );
}

#[test]
fn shows_the_texts_of_the_game() {
    let data = Data::new("texts");
    let utf16 = |text: &str| -> Vec<u8> {
        let units = text.encode_utf16().flat_map(u16::to_le_bytes);
        [0xff, 0xfe].into_iter().chain(units).collect()
    };
    data.write(
        "Interface/Translations/Lamp_ENGLISH.txt",
        utf16("$Lamp\tMagic lamp\r\n$bOn:Main\tShine like {} and {}\r\n$sun{}{}\t{}, not {}\r\n$round\tLike a ball\r\n"),
    );
    let german = utf16("$GENERAL\tAllgemein\r\n");
    let english = utf16("$GENERAL\tGeneral page\r\n$Tip\tOne\\nTwo\r\n");
    let old = utf16("$Lamp\tOld lamp\r\n");
    let files: [Packed; _] = [
        ("SkyUI_German.txt", 0, &german),
        ("SkyUI_English.txt", 0, &english),
        ("lamp_english.txt", 0, &old),
    ];
    let archive = archive(105, 0x3, &[("interface\\translations", &files)]);
    data.write("SkyUI_SE.BSA", archive);
    data.write("Broken.bsa", "BSA");
    let menu = data.text("MCM/Config/Lamp/config.json");
    let menu = menu.replace("\"$fSize:Main\"", "\"$Sun{$General}{7}\"");
    let old_menu = menu.replacen(
        "\"text\":\"$bOn:Main\"",
        "\"text\":\"$bOn:Main\",\"help\":\"$Tip\"",
        1,
    );
    let menu = ["$No_Text", "As_is", "$No text yet"]
        .iter()
        .zip(["sStyle", "rGlow", "sName"]);
    let menu = menu.fold(old_menu, |menu, (help, id)| {
        let text = format!("\"text\":\"${id}:Look\"");
        menu.replacen(&text, &format!("{text},\"help\":\"{help}\""), 1)
    });
    data.write("MCM/Config/Lamp/config.json", menu);
    let list = data.list();
    assert_eq!(list["mods"][0]["title"], "Magic lamp");
    let page = &list["mods"][0]["pages"][0];
    assert_eq!(page["title"], "General page");
    assert_eq!(page["settings"][0]["help"], "One\nTwo");
    // In another language, what a mod does not have in it stays English.
    let first = data.0.to_str().unwrap();
    for (language, title) in [("GERMAN", "Allgemein"), ("french", "General page")] {
        let list = data.run("list", &[first, language]).unwrap();
        let list: Value = serde_json::from_str(&list).unwrap();
        let page = &list["mods"][0]["pages"][0];
        let shown = [&page["title"], &page["settings"][0]["help"]];
        assert_eq!(shown, [title, "One\nTwo"], "{language}");
    }
    let help = [3, 4, 5].map(|at| &page["settings"][at]["help"]);
    assert_eq!(help, ["", "As_is", "No text yet"]);
    let menu = data.text("MCM/Config/Lamp/config.json");
    let menu = menu.replace("\"$Lamp\"", "\"$DIM_ModName\"");
    data.write("MCM/Config/Dim/config.json", menu);
    assert_eq!(
        data.list()["mods"][0]["title"],
        "Dim",
        "the name of its folder"
    );
    assert_eq!(page["settings"][1]["title"], "General page, not 7");
    assert_eq!(
        page["settings"][2]["title"], "iShape:Look",
        "without a text, its name"
    );
    let shape = &page["settings"][2];
    assert_eq!(shape["options"], json!(["$Round", "$Square"]));
    assert_eq!(shape["labels"], json!(["Like a ball", "Square"]));
}

#[test]
fn changes_one_value_and_takes_it_back() {
    let data = Data::new("changes");
    let own = "; mine\r\n[Main]\r\nbOn=1\r\nbOld=1\r\n";
    data.write(USER, own);
    for (id, input, value) in [
        ("bOn:Main", "false", json!(false)),
        ("fSize:Main", "2.5", json!(2.5)),
        ("iShape:Look", "1", json!(1)),
        ("sStyle:Look", "New", json!("New")),
        ("rGlow:Look", "#0000ff", json!("#0000ff")),
        ("sName:Look", "a; b = c", json!("a; b = c")),
    ] {
        data.run("set", &["lamp", id, input]).unwrap();
        assert_eq!(data.setting(id)["value"], value, "{id}");
    }
    let expected = "; mine\r\n[Main]\r\nbOn=0\r\nbOld=1\r\nfSize=2.5\r\n[Look]\r\niShape=1\r\n\
                    sStyle=New\r\nrGlow=0,0,255\r\nsName=a; b = c\r\n";
    assert_eq!(data.text(USER), expected);
    data.run("reset", &["Lamp", "fSize:Main"]).unwrap();
    assert_eq!(data.setting("fSize:Main")["value"], 1.0);
    let files = fs::read_dir(data.0.join("MCM/Settings")).unwrap();
    assert_eq!(files.count(), 1, "nothing else is left behind");
}

#[test]
fn a_wrong_change_leaves_the_file_as_it_is() {
    let data = Data::new("wrong");
    let old = "[Main]\nbOn=1\n";
    data.write(USER, old);
    for (name, id, input, message) in [
        ("Lamp", "bOn:Main", "maybe", "true or false"),
        ("Lamp", "fSize:Main", "2.6", "a number from 0 to 2.5"),
        ("Lamp", "iShape:Look", "2", "a whole number from 0 to 1"),
        ("Lamp", "sStyle:Look", "Odd", "one of: Old, New"),
        (
            "Lamp",
            "sName:Look",
            "x\n[Main]\nbOn=0",
            "cannot have this value",
        ),
        ("Lamp", "sName:Look", " x", "cannot have this value"),
        ("Lamp", "", "1", "only be changed in the game"),
        ("Lamp", "bGone:Main", "1", "has no setting"),
        ("../Lamp", "bOn:Main", "false", "There is no menu"),
    ] {
        let error = data.run("set", &[name, id, input]).unwrap_err();
        assert!(error.contains(message), "{id}: {error}");
        assert_eq!(data.text(USER), old);
    }
    // An old editor wrote this one. Its letters stay, and no other ones come in.
    let foreign = b"[Look]\nsName=\xfc\n";
    data.write(USER, foreign);
    let error = data
        .run("set", &["Lamp", "sName:Look", "\u{df}"])
        .unwrap_err();
    assert!(error.contains("only have plain letters"), "{error}");
    assert_eq!(fs::read(data.0.join(USER)).unwrap(), foreign);
    data.run("set", &["Lamp", "sName:Look", "\u{fc}ber"])
        .unwrap();
    assert_eq!(
        fs::read(data.0.join(USER)).unwrap(),
        b"[Look]\nsName=\xfcber\n"
    );
    let odd = b"\0\x01\xff";
    data.write(USER, odd);
    let error = data.run("set", &["Lamp", "bOn:Main", "false"]).unwrap_err();
    assert!(error.contains("It is no text"), "{error}");
    assert_eq!(fs::read(data.0.join(USER)).unwrap(), odd);
}

const INI: &str = "SKSE/Plugins/Torch.ini";
const TOML: &str = "SKSE/Plugins/Fixes.toml";

/// Files as authors write them, with different spaces, comments and line ends.
fn with_plugins(test: &str) -> Data {
    let data = Data::new(test);
    data.write(
        INI,
        "\u{feff}; ======\r\nLevel = 3 ; Default[3]\r\n\r\n[Light]\r\n; About all of it\r\n\r\n\
         ;Burns at night\n; and in caves\r\nBurn At Night = True\r\nbDim=0\r\niRange = 7\r\n\
         fSpeed\t=\t1.500000  \r\nsColor = #ff8000 or # none\r\nsEmpty=\r\n\
         rule=a=1\r\nRule=b=2\r\n[light]\r\niKey=0x2A",
    );
    data.write(
        TOML,
        "# About the file\n\n[Fixes]\nbCrash = true      # stops a crash\niSize = 128\n\
         fTime = 1.0\nsPath = 'C:\\new' # where\nsName = \"a \\\"b\\\" # c\"\nday = 2026-12-30\n\
         list = [\n  \"x = 1\",\n]\n[[slot]]\nid = 1\n",
    );
    data.write("SKSE/Plugins/Rules/Rules.ini", "[A]\nb=1\n");
    data.write("SKSE/Plugins/Torch.dll", "");
    data
}

/// ID, kind, value and help of each setting in this file.
fn short(data: &Data, name: &str) -> Value {
    let list = data.list();
    let mods = list["mods"].as_array().unwrap();
    let found = mods.iter().find(|found| found["name"] == name).unwrap();
    let settings = found["pages"][0]["settings"].as_array().unwrap();
    let short = settings.iter().map(|s| {
        assert_eq!(
            (&s["place"], &s["default"]),
            (&json!("plugin"), &json!(null))
        );
        let why = &s["why"];
        let said = if why.is_null() { &s["help"] } else { why };
        json!([s["id"], s["kind"], s["value"], said])
    });
    short.collect()
}

#[test]
fn shows_the_files_of_skse_plugins() {
    let data = with_plugins("plugins");
    let list = data.list();
    let mods = list["mods"].as_array().unwrap();
    let names: Vec<_> = mods.iter().map(|m| (&m["name"], &m["title"])).collect();
    let expected = json!(["Lamp", "Fixes.toml", "Fixes", "Torch.ini", "Torch"]);
    assert_eq!(names.len(), 3, "{names:?}");
    assert_eq!([names[1].0, names[1].1], [&expected[1], &expected[2]]);
    assert_eq!([names[2].0, names[2].1], [&expected[3], &expected[4]]);
    let expected = json!([
        ["Level", "number", 3, "Default[3]"],
        [
            "Burn At Night:Light",
            "toggle",
            true,
            "Burns at night\nand in caves"
        ],
        ["bDim:Light", "toggle", false, ""],
        ["iRange:Light", "number", 7, ""],
        ["fSpeed:Light", "number", 1.5, ""],
        ["sColor:Light", "text", "#ff8000 or # none", ""],
        ["sEmpty:Light", "text", "", ""],
        ["iKey:light", "key", 42, UNSURE],
    ]);
    assert_eq!(short(&data, "Torch.ini"), expected);
    let expected = json!([
        ["bCrash:Fixes", "toggle", true, "stops a crash"],
        ["iSize:Fixes", "number", 128, ""],
        ["fTime:Fixes", "number", 1.0, ""],
        ["sPath:Fixes", "text", "C:\\new", "where"],
        ["sName:Fixes", "text", "a \"b\" # c", ""],
    ]);
    assert_eq!(short(&data, "Fixes.toml"), expected);
}

const UNSURE: &str = "If this key does nothing in the game, its mod counts keys in another way.";

#[test]
fn the_files_that_belong_to_a_plugin_by_their_names_are_there_too() {
    let data = Data::new("own-folder");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    let plugins = "SKSE/Plugins/";
    data.write(&format!("{plugins}Torch.dll"), "");
    let own = "[Light]\nShowSmoke=1\nHotkey=34\n";
    for file in [
        "Torch/torch.ini",
        "Torch/UserSettings.toml",
        // These can be anything.
        "Torch/Rules.ini",
        "Torch/Deep/Settings.ini",
        "Other/Settings.ini",
    ] {
        data.write(&format!("{plugins}{file}"), own);
    }
    let json = r#"{"Light": {"on": true, "toggleKey": "0x1F", "size": 1.5}, "list": [1]}"#;
    for file in ["torch.json", "Torch/Config.json", "Other.json"] {
        data.write(&format!("{plugins}{file}"), json);
    }
    // No settings, or nothing that can be read.
    data.write(&format!("{plugins}Torch/Styles.json"), "[1, 2]");
    data.write(&format!("{plugins}Torch/Options.json"), "{");
    let many: Vec<_> = (0..400).map(|n| format!("\"npc{n}\": {n}")).collect();
    data.write(
        &format!("{plugins}Torch/Controls.json"),
        format!("{{{}}}", many.join(",")),
    );
    let list = data.list();
    assert_eq!(list["problems"], json!([]));
    let mods = list["mods"].as_array().unwrap();
    let names: Vec<_> = mods
        .iter()
        .map(|m| json!([m["name"], m["title"]]))
        .collect();
    assert_eq!(
        Value::from(names),
        json!([
            ["Torch/torch.ini", "Torch"],
            ["Torch/UserSettings.toml", "Torch: UserSettings"],
            ["Torch/Config.json", "Torch: Config"],
            ["torch.json", "torch"],
        ])
    );
    let expected = json!([
        ["ShowSmoke:Light", "toggle", true, ""],
        ["Hotkey:Light", "key", 34, UNSURE],
    ]);
    assert_eq!(short(&data, "Torch/torch.ini"), expected);
    let expected = json!([
        ["Light/on", "toggle", true, ""],
        ["Light/toggleKey", "key", 31, UNSURE],
        ["Light/size", "number", 1.5, ""],
    ]);
    assert_eq!(short(&data, "Torch/Config.json"), expected);
    for (name, id, value) in [
        ("torch/Torch.ini", "ShowSmoke:Light", "false"),
        ("Torch/torch.ini", "Hotkey:Light", "35"),
        ("Torch/Config.json", "Light/on", "false"),
        ("Torch/Config.json", "Light/toggleKey", "46"),
        ("Torch/Config.json", "Light/size", "2"),
    ] {
        data.run("set", &[name, id, value]).unwrap();
    }
    assert_eq!(
        data.text("SKSE/Plugins/Torch/torch.ini"),
        "[Light]\nShowSmoke=0\nHotkey=35\n"
    );
    let expected = r#"{"Light": {"on": false, "toggleKey": "0x2E", "size": 2.0}, "list": [1]}"#;
    assert_eq!(data.text("SKSE/Plugins/Torch/Config.json"), expected);
    assert_eq!(data.text("SKSE/Plugins/torch.json"), json);
    assert_eq!(data.text("SKSE/Plugins/Other/Settings.ini"), own);
}

#[test]
fn a_change_in_a_plugin_file_keeps_every_other_byte() {
    let data = with_plugins("bytes");
    for (file, id, input, old, new) in [
        (INI, "Level", "0", "Level = 3 ;", "Level = 0 ;"),
        (
            INI,
            "Burn At Night:Light",
            "false",
            "Night = True",
            "Night = False",
        ),
        (INI, "bDim:Light", "true", "bDim=0", "bDim=1"),
        (INI, "iRange:Light", "-12", "iRange = 7", "iRange = -12"),
        (INI, "fSpeed:Light", "2", "\t1.500000  \r", "\t2.0  \r"),
        (
            INI,
            "sColor:Light",
            "red;blue",
            "#ff8000 or # none",
            "red;blue",
        ),
        (INI, "sEmpty:Light", "x = y", "sEmpty=", "sEmpty=x = y"),
        (INI, "iKey:light", "43", "iKey=0x2A", "iKey=0x2B"),
        (TOML, "bCrash:Fixes", "false", "= true  ", "= false  "),
        (TOML, "fTime:Fixes", "3", "= 1.0", "= 3.0"),
        (TOML, "sPath:Fixes", "D:\\", "'C:\\new'", "\"D:\\\\\""),
        (
            TOML,
            "sName:Fixes",
            "# \"",
            "\"a \\\"b\\\" # c\"",
            "\"# \\\"\"",
        ),
    ] {
        let before = data.text(file);
        let expected = before.replacen(old, new, 1);
        assert_ne!(expected, before, "{id}");
        let name = file.rsplit('/').next().unwrap();
        data.run("set", &[name, id, input]).unwrap();
        assert_eq!(data.text(file), expected, "{id}");
    }
    let files = fs::read_dir(data.0.join("SKSE/Plugins")).unwrap();
    assert_eq!(files.count(), 4, "nothing else is left behind");
}

#[test]
fn the_custom_file_of_a_plugin_wins() {
    let data = with_plugins("custom");
    let custom = "SKSE/Plugins/Torch_Custom.ini";
    let old = "LEVEL=5\n[Light]\nOnlyHere=1\n";
    data.write(custom, old);
    let list = data.list();
    let mods = list["mods"].as_array().unwrap();
    assert_eq!(mods.len(), 3, "no mod of its own");
    let all = short(&data, "Torch.ini");
    let all = all.as_array().unwrap();
    assert_eq!(all[0], json!(["Level", "number", 5, "Default[3]"]));
    assert_eq!(all[all.len() - 1][0], "OnlyHere:Light");

    let main = data.text(INI);
    data.run("set", &["Torch.ini", "Level", "6"]).unwrap();
    assert_eq!(data.text(custom), old.replace('5', "6"));
    assert_eq!(data.text(INI), main);
    data.run("set", &["Torch.ini", "bDim:Light", "true"])
        .unwrap();
    assert_eq!(data.text(custom), old.replace('5', "6"));
    assert_eq!(data.text(INI), main.replace("bDim=0", "bDim=1"));

    data.write(custom, "Level=\n");
    assert_eq!(short(&data, "Torch.ini")[0][2], 3, "nothing does not win");
    data.run("set", &["Torch.ini", "Level", "x"]).unwrap_err();
    data.run("set", &["Torch.ini", "Level", "8"]).unwrap();
    assert_eq!(data.text(custom), "Level=8\n");
    let mut all = fs::read_dir(data.0.join("SKSE/Plugins")).unwrap();
    let is_it = |file: fs::DirEntry| file.file_name() == "Torch_Custom.ini";
    assert!(
        all.any(|file| is_it(file.unwrap())),
        "its name is as it was"
    );

    data.write(custom, b"Level=\0\n");
    assert!(
        data.list()["problems"][0]
            .as_str()
            .unwrap()
            .contains("Torch_Custom.ini")
    );
    let error = data.run("set", &["Torch.ini", "Level", "7"]).unwrap_err();
    assert!(
        error.contains("It is no text"),
        "nobody knows if it would count: {error}"
    );
}

#[test]
fn the_explanation_in_a_plugin_file_says_more_about_a_number() {
    let data = Data::new("explained");
    let ini = "[Lamp]\n; Who has one: 0 - nobody, 1 - guards, 2 - all\niWho=1\n\
               ; Range 0.5 - 3.0\nfRange=2.0\n\
               ; DirectInput scan code\nLampKey=0x2a ; Shift\n; Scan code, or -1\nOilKey=0x0F\nEnableOil=1\n";
    let toml = "[Lamp]\n# A scan code\nWickKey = 0x2A\n# A scan code\nWaxKey = \"0x2A\"\n";
    data.write("SKSE/Plugins/Lamp.ini", ini);
    data.write("SKSE/Plugins/Wick.toml", toml);
    let of = |list: &Value, name: &str| {
        let mods = list["mods"].as_array().unwrap();
        let found = mods.iter().find(|found| found["name"] == name).unwrap();
        found["pages"][0]["settings"].as_array().unwrap().clone()
    };
    let kinds = |name: &str| {
        let all = of(&data.list(), name);
        let all = all.iter().map(|setting| {
            let more = ["kind", "names", "limits", "value"].map(|key| &setting[key]);
            json!(more)
        });
        all.collect::<Vec<_>>()
    };
    let lamp = [
        json!([
            "number",
            [[0, "Nobody"], [1, "Guards"], [2, "All"]],
            null,
            1
        ]),
        json!(["number", null, { "min": 0.5, "max": 3.0, "step": 0.01 }, 2.0]),
        json!(["key", null, null, 42]),
        json!(["key", null, null, 15]),
        json!(["toggle", null, null, true]),
    ];
    assert_eq!(kinds("Lamp.ini"), lamp);
    assert_eq!(
        kinds("Wick.toml"),
        [
            json!(["key", null, null, 42]),
            json!(["key", null, null, 42])
        ]
    );

    // A key stays as it is written, and nothing is refused that the text does not know.
    for (file, id, value) in [
        ("Lamp.ini", "LampKey:Lamp", "210"),
        ("Lamp.ini", "OilKey:Lamp", "-1"),
        ("Lamp.ini", "iWho:Lamp", "7"),
        ("Lamp.ini", "EnableOil:Lamp", "false"),
        ("Lamp.ini", "fRange:Lamp", "5"),
        ("Wick.toml", "WickKey:Lamp", "15"),
        ("Wick.toml", "WaxKey:Lamp", "15"),
    ] {
        data.run("set", &[file, id, value]).unwrap();
    }
    let new = ini.replace("0x2a", "0xd2").replace("0x0F", "-1");
    let new = new
        .replace("iWho=1", "iWho=7")
        .replace("=2.0", "=5.0")
        .replace("Oil=1", "Oil=0");
    assert_eq!(data.text("SKSE/Plugins/Lamp.ini"), new);
    let new = toml.replace("\"0x2A\"", "\"0x0F\"").replace("0x2A", "15");
    assert_eq!(data.text("SKSE/Plugins/Wick.toml"), new);
    data.run("set", &["Lamp.ini", "LampKey:Lamp", "282"])
        .unwrap_err();

    // The file that wins has no explanations.
    data.write(
        "SKSE/Plugins/Lamp_custom.ini",
        "[Lamp]\niWho=2\nLampKey=0x0f\nOilKey=\n",
    );
    let mut wins = lamp.clone();
    (wins[0][3], wins[2][3], wins[3][3]) = (2.into(), 15.into(), (-1).into());
    (wins[1][2], wins[1][3]) = (json!(null), 5.0.into());
    wins[4][3] = false.into();
    assert_eq!(kinds("Lamp.ini"), wins);
    data.run("set", &["Lamp.ini", "LampKey:Lamp", "42"])
        .unwrap();
    data.run("set", &["Lamp.ini", "OilKey:Lamp", "42"]).unwrap();
    let custom = data.text("SKSE/Plugins/Lamp_custom.ini");
    assert_eq!(custom, "[Lamp]\niWho=2\nLampKey=0x2a\nOilKey=42\n");

    // Nor does a file that the plugin wrote again.
    let first = Data::new("explained-first");
    first.write("SKSE/Plugins/Lamp.ini", ini);
    fs::remove_file(data.0.join("SKSE/Plugins/Lamp_custom.ini")).unwrap();
    data.write(
        "SKSE/Plugins/Lamp.ini",
        "[Lamp]\niWho=1\nfRange=2.0\nLampKey=0x2a\nOilKey=0x0F\n",
    );
    let list = data.run("list", &[first.0.to_str().unwrap()]).unwrap();
    let list: Value = serde_json::from_str(&list).unwrap();
    let all = of(&list, "Lamp.ini");
    assert_eq!(all[2]["kind"], "key");
    assert_eq!(
        (&all[2]["default"], &all[2]["value"]),
        (&json!(42), &json!(42))
    );
    assert_eq!(all[0]["names"], lamp[0][1]);
    let first = first.0.to_str().unwrap();
    data.run("set", &["Lamp.ini", "LampKey:Lamp", "15", first])
        .unwrap();
    data.run("set", &["Lamp.ini", "LampKey:Lamp", "42", first])
        .unwrap();
    assert!(
        data.text("SKSE/Plugins/Lamp.ini")
            .contains("LampKey=0x2a\n")
    );
}

#[test]
fn a_long_id_in_a_plugin_file_is_not_rounded() {
    let data = Data::new("long-id");
    let ini = "AppID=1078123507994607907\nMost=999999999999999\n";
    data.write("SKSE/Plugins/Talk.ini", ini);
    data.write(
        "SKSE/Plugins/Talk.toml",
        "id = 1078123507994607907\nmost = 5\n",
    );
    let shown = short(&data, "Talk.ini");
    assert_eq!(
        shown[0],
        json!(["AppID", "text", "1078123507994607907", ""])
    );
    assert_eq!(shown[1][1], "number");
    assert_eq!(short(&data, "Talk.toml").as_array().unwrap().len(), 1);
    data.run("set", &["Talk.ini", "AppID", "1078123507994607909"])
        .unwrap();
    data.run("set", &["Talk.ini", "Most", "999999999999998"])
        .unwrap();
    let new = "AppID=1078123507994607909\nMost=999999999999998\n";
    assert_eq!(data.text("SKSE/Plugins/Talk.ini"), new);
}

#[test]
fn a_color_in_a_plugin_file_stays_as_it_is_written() {
    let data = Data::new("colors");
    let ini = "TextColor=B3232B\nBackColour = \"ff8000\"\nBadColor=Yellow\nWarm=#00ff7f ; warm\nredColor=999999\n\
               iColor=999999\nWarmth=B3232B\nColor=255 0 0\nDarkColor=#12345678\n\
               GlassColour = 0, 128, 7, 255 ; RGBA\nDaysOfColor=1 2\nLightColor=1 1 1 1\n; Colour of the oil, as RGB\niOil=0x1a2B3c\n\
               ; The one with this colour\niLamp=0x1a2B3c\n\
               ; As RRGGBB\nNight=FFCC66\n[Colors of it]\nSoot=00cc66\nSort=Facades\n";
    let toml = "text_color = \"00ffff\"\nsize_of_color = 100000\n";
    data.write("SKSE/Plugins/Lamp.ini", ini);
    data.write("SKSE/Plugins/Wick.toml", toml);
    let list = data.list();
    let mods = list["mods"].as_array().unwrap();
    let mods = mods
        .iter()
        .filter(|m| m["name"] == "Lamp.ini" || m["name"] == "Wick.toml");
    let all = mods.flat_map(|m| m["pages"][0]["settings"].as_array().unwrap());
    let all = all
        .map(|s| json!([s["kind"], s["value"]]))
        .collect::<Vec<_>>();
    let expected = json!([
        ["color", "#b3232b"],
        ["color", "#ff8000"],
        ["text", "Yellow"],
        ["color", "#00ff7f"],
        ["color", "#999999"],
        ["number", 999_999],
        ["text", "B3232B"],
        ["color", "#ff0000"],
        ["color", "#12345678"],
        ["color", "#008007ff"],
        ["text", "1 2"],
        ["text", "1 1 1 1"],
        ["color", "#1a2b3c"],
        ["text", "0x1a2B3c"],
        ["color", "#ffcc66"],
        ["color", "#00cc66"],
        ["text", "Facades"],
        ["color", "#00ffff"],
        ["number", 100_000],
    ]);
    assert_eq!(json!(all), expected);
    for (file, id) in [
        ("Lamp.ini", "TextColor"),
        ("Lamp.ini", "BackColour"),
        ("Lamp.ini", "Warm"),
        ("Lamp.ini", "redColor"),
        ("Lamp.ini", "Color"),
        ("Lamp.ini", "iOil"),
        ("Lamp.ini", "Night"),
        ("Wick.toml", "text_color"),
    ] {
        data.run("set", &[file, id, "#0a0b0c"]).unwrap();
        data.run("set", &[file, id, "red"]).unwrap_err();
    }
    let new = ini
        .replacen("B3232B", "0A0B0C", 1)
        .replace("ff8000", "0a0b0c");
    data.run("set", &["Lamp.ini", "GlassColour", "#0a0b0c"])
        .unwrap_err();
    data.run("set", &["Lamp.ini", "GlassColour", "#0a0b0c0d"])
        .unwrap();
    let new = new
        .replace("00ff7f", "0a0b0c")
        .replacen("999999", "0A0B0C", 1)
        .replace("255 0 0", "10 11 12")
        .replace("0, 128, 7, 255", "10, 11, 12, 13")
        .replacen("0x1a2B3c", "0x0a0b0c", 1)
        .replace("FFCC66", "0A0B0C");
    assert_eq!(data.text("SKSE/Plugins/Lamp.ini"), new);
    let new = toml.replace("00ffff", "0a0b0c");
    assert_eq!(data.text("SKSE/Plugins/Wick.toml"), new);
}

#[test]
fn a_color_that_is_one_number_has_its_bytes_in_the_order_that_the_file_says() {
    let data = Data::new("packed-colors");
    let file = "SKSE/Plugins/Lamp.ini";
    let text = "[Colors]\nOil=0x46374BFFu\nGap=0xFFFFu\n[Main]\nFlags=0x46374BFFu\nIconTintARGB=0xff3cd1bc\n\
                IconColor=0xff3cd1bc\n; As 0xAARRGGBB\niColor=4292137150\n\
                ; The colour of the bar, default is 0x51CCCC\nBar Colour = 5360844\n\
                ; How many colours, such as 0x51CCCC\nColours=0\nLastColor=5360844\n";
    data.write(file, text);
    let list = data.list();
    let mods = list["mods"].as_array().unwrap();
    let lamp = mods.iter().find(|one| one["name"] == "Lamp.ini").unwrap();
    let all = lamp["pages"][0]["settings"].as_array().unwrap().iter();
    let all: Vec<_> = all.map(|one| json!([one["kind"], one["value"]])).collect();
    let expected = json!([
        // The red of ImGui is last.
        ["color", "#ff4b3746"],
        ["text", "0xFFFFu"],
        ["text", "0x46374BFFu"],
        ["color", "#3cd1bcff"],
        // Nobody says what comes first.
        ["text", "0xff3cd1bc"],
        ["color", "#d4d0beff"],
        ["color", "#51cccc"],
        ["number", 0],
        ["number", 5_360_844],
    ]);
    assert_eq!(json!(all), expected);
    for (id, color) in [
        ("Oil:Colors", "#0a0b0c46"),
        ("IconTintARGB:Main", "#0a0b0cff"),
        ("iColor:Main", "#0a0b0cff"),
        ("Bar Colour:Main", "#0a0b0c"),
    ] {
        data.run("set", &["Lamp.ini", id, color]).unwrap();
    }
    let new = text
        .replacen("0x46374BFFu", "0x460C0B0Au", 1)
        .replacen("0xff3cd1bc", "0xff0a0b0c", 1)
        .replacen("4292137150", "4278848268", 1)
        .replacen("5360844", "658188", 1);
    assert_eq!(data.text(file), new);
}

#[test]
fn words_for_on_and_off_are_switches_and_stay_as_they_are_written() {
    let data = Data::new("onoff");
    let ini = "[Main]\n; ON = new ones. OFF = old ones, far away.\n; RANDOM = one of them\nFlame=ON\n\n\
               Lamp=ON\nSmoke = off ; at night\nOil=Yes\nMode=off\nLogLevel=off\n\
               ; off, low or high\nWick=off\n\
               ; 0 burns all night, 1 waits for the evening\nWhen=0\n\
               ; 0 burns all night, 1 waits for the evening\nStrength=0\n\
               [Colors]\nsTown=245,230,140,255\nsGap=1,2\n\
               [Look]\nOverlayRGB=0096FF\nsPlace=245,230,140,255\n";
    data.write("SKSE/Plugins/Lamp.ini", ini);
    let list = data.list();
    let mods = list["mods"].as_array().unwrap();
    let all = mods.iter().filter(|m| m["name"] == "Lamp.ini");
    let all = all.flat_map(|m| m["pages"][0]["settings"].as_array().unwrap());
    let all: Vec<_> = all
        .map(|s| json!([s["title"], s["kind"], s["value"]]))
        .collect();
    let expected = json!([
        ["Flame", "text", "ON"],
        ["Lamp", "toggle", true],
        ["Smoke", "toggle", false],
        ["Oil", "toggle", true],
        ["Mode", "text", "off"],
        ["LogLevel", "text", "off"],
        ["Wick", "text", "off"],
        ["When", "number", 0],
        ["Strength", "number", 0],
        ["sTown", "color", "#f5e68cff"],
        ["sGap", "text", "1,2"],
        ["OverlayRGB", "color", "#0096ff"],
        ["sPlace", "text", "245,230,140,255"],
    ]);
    assert_eq!(json!(all), expected);
    let get = |title: &str, what: &str| {
        let all = mods.iter().find(|m| m["name"] == "Lamp.ini").unwrap();
        let all = all["pages"][0]["settings"].as_array().unwrap();
        all.iter().find(|s| s["title"] == title).unwrap()[what].clone()
    };
    assert_eq!(
        get("When", "names"),
        json!([[0, "Burns all night"], [1, "Waits for the evening"]])
    );
    assert!(get("Strength", "names").is_null());
    assert_eq!(get("Flame", "words"), json!(["ON", "OFF", "RANDOM"]));
    for (id, value) in [
        ("Lamp:Main", "false"),
        ("Smoke:Main", "true"),
        ("Oil:Main", "false"),
        ("sTown:Colors", "#01020304"),
    ] {
        data.run("set", &["Lamp.ini", id, value]).unwrap();
    }
    let new = ini
        .replace("\nLamp=ON", "\nLamp=OFF")
        .replace("Smoke = off", "Smoke = on")
        .replace("Oil=Yes", "Oil=No")
        .replacen("245,230,140,255", "1,2,3,4", 1);
    assert_eq!(data.text("SKSE/Plugins/Lamp.ini"), new);
}

#[test]
fn what_a_file_says_of_a_section_is_with_its_first_setting() {
    let data = Data::new("sections");
    let ini = "; This file is about lamps.\n[Main]\nLamp=1\n\n; 1. OIL\n; ------\n; How it burns.\n[Oil]\n\
               Long=5\nBright=6\n\n; The colours\n; 0=red\n; 1=blue\n; 2=green\n[Glow]\nWick=2\nOwn=7\n\n\
               ; Smells of roses.\n; OldSmell = 1\n[Smoke]\nGrey=3\n\n; Nobody needs these.\n\n[Rest]\nDust=4\n\n\
               ; Above.\n[Ash]\n\n; Below.\n; More.\n\n; How grey.\nCoal=1\n\n; Alone.\n\nTar=2\n\n\
               [Wax]\n; OldWax = 1\n; Smells of bees.\n\nDrops=5\n\n\
               [Tin]\n; 0=red, 1=blue, 2=green\n\nLid=1\nCan=2\n";
    data.write("SKSE/Plugins/Lamp.ini", ini);
    let list = data.list();
    let mods = list["mods"].as_array().unwrap();
    let all = mods.iter().filter(|m| m["name"] == "Lamp.ini");
    let all = all.flat_map(|m| m["pages"][0]["settings"].as_array().unwrap());
    let all: Vec<_> = all
        .map(|s| json!([s["title"], s["about"], s["names"][1][1]]))
        .collect();
    let expected = json!([
        ["Lamp", null, null],
        ["Long", "How it burns.", null],
        ["Bright", null, null],
        ["Wick", "The colours", "Blue"],
        // It is none of these.
        ["Own", null, null],
        ["Grey", null, null],
        ["Dust", null, null],
        ["Coal", "Above.\nBelow.\nMore.", null],
        ["Tar", null, null],
        ["Drops", null, null],
        // Each list has it.
        ["Lid", null, "Blue"],
        ["Can", null, "Blue"],
    ]);
    assert_eq!(json!(all), expected);
}

#[test]
fn a_setting_that_is_only_a_number_has_the_name_of_its_section() {
    let data = Data::new("sections");
    data.write(
        "SKSE/Plugins/Lamp.ini",
        "[Mults\\Oil]\n1 = 1.00\n[Mults\\Wick]\n1 = 2.00\n[Mults\\Glass]\n1 = 1.00\n10 = 3.00\n\
         [PerksAtLevelUp]\n1 = 4\n[Slots]\n1 = 5\n2 = 6\n",
    );
    let list = data.list();
    let mut mods = list["mods"].as_array().unwrap().iter();
    let lamp = mods.find(|m| m["name"] == "Lamp.ini").unwrap();
    let settings = lamp["pages"][0]["settings"].as_array().unwrap();
    let shown = settings.iter().map(|s| json!([s["group"], s["title"]]));
    let expected = json!([
        ["Mults", "Oil"],
        ["Mults", "Wick"],
        ["Mults\\Glass", "1"],
        ["Mults\\Glass", "10"],
        ["Other", "PerksAtLevelUp"],
        ["Slots", "1"],
        ["Slots", "2"],
    ]);
    assert_eq!(json!(shown.collect::<Vec<_>>()), expected);
    let wick = settings[1]["id"].as_str().unwrap();
    data.run("set", &["Lamp.ini", wick, "2.5"]).unwrap();
    let text = data.text("SKSE/Plugins/Lamp.ini");
    assert!(text.contains("[Mults\\Wick]\n1 = 2.5\n"), "{text}");
}

#[test]
fn files_of_common_plugins_read_as_they_are_meant() {
    let data = Data::new("common");
    let ini = "[Lamp]\nLog = 1\t\t#Writes a log, 1 = on, 0 = off.\nFps = 59 # As much as it can\nName = Oil #2\n\
               ; A big number like 1000000 is no key. Else a scan code.\nLampKey = 1000000\n\n\
               ; Gamepad button for the next lamp.\nNext = 275\n\n\
               ; Set WickMode and OilMode. 0 - slow, 1 - fast, 2 - both\nWickMode = 0\nOilMode = 2\nGlassMode = 2\n\n\
               ; X is right and left, Y is up and down.\nPlaceX = 3\nPlaceY = 4\nPlaceZ = 5\n\n\
               ; Where the light is, seen from the lamp\nLightX = 3\nLightY = 4\nLightZ = 5\nb2Wicks = 0\nb2 = 0\n\n\
               ; Where it stands:\n; \"all\"  = everywhere\n; \"home\" = at home\nWhere = all\n\n\
               ; - Oil - burns long,\n;   and smells\n; - Wax - does not\nBurns = Oil\nToggleKeys = 0x23\nMaxKeys = 3\n\
               [Colors]\nFlame = 0xFF8C00\nGlass = 3\n";
    data.write("SKSE/Plugins/Lamp.ini", ini);
    let list = data.list();
    let mut mods = list["mods"].as_array().unwrap().iter();
    let lamp = mods.find(|m| m["name"] == "Lamp.ini").unwrap();
    let settings = lamp["pages"][0]["settings"].as_array().unwrap();
    let of = |title: &str| settings.iter().find(|s| s["title"] == title).unwrap();
    let short = |title: &str| {
        let one = of(title);
        json!([one["kind"], one["value"], one["help"] != ""])
    };
    assert_eq!(short("Log"), json!(["toggle", true, true]));
    assert_eq!(short("Fps"), json!(["number", 59, true]));
    assert_eq!(short("Name"), json!(["text", "Oil #2", false]));
    assert_eq!(short("LampKey"), json!(["key", -1, true]));
    assert_eq!(of("Next")["names"][10], json!([275, "RB"]));
    assert_eq!(of("WickMode")["names"], of("OilMode")["names"]);
    assert_eq!(of("OilMode")["names"][1], json!([1, "Fast"]));
    assert_eq!(short("GlassMode"), json!(["number", 2, false]));
    assert_eq!(short("PlaceY"), json!(["number", 4, true]));
    assert_eq!(short("PlaceZ"), json!(["number", 5, false]));
    assert_eq!(short("LightZ"), json!(["number", 5, true]));
    assert_eq!(short("b2Wicks"), json!(["toggle", false, false]));
    assert_eq!(short("b2"), json!(["number", 0, false]));
    assert_eq!(of("Where")["words"], json!(["all", "home"]));
    assert_eq!(of("Burns")["words"], json!(["Oil", "Wax"]));
    assert_eq!(short("ToggleKeys"), json!(["key", 35, false]));
    assert_eq!(short("MaxKeys"), json!(["number", 3, false]));
    assert_eq!(short("Flame"), json!(["color", "#ff8c00", false]));
    assert_eq!(short("Glass"), json!(["number", 3, false]));
    for (id, input) in [
        ("Log:Lamp", "false"),
        ("LampKey:Lamp", "42"),
        ("ToggleKeys:Lamp", "47"),
        ("Flame:Colors", "#00ff00"),
    ] {
        data.run("set", &["Lamp.ini", id, input]).unwrap();
    }
    let new = ini
        .replace("Log = 1", "Log = 0")
        .replace("LampKey = 1000000", "LampKey = 42")
        .replace("0x23", "0x2F")
        .replace("0xFF8C00", "0x00FF00");
    assert_eq!(data.text("SKSE/Plugins/Lamp.ini"), new);
    // No key again, as the file wants it.
    data.run("set", &["Lamp.ini", "LampKey:Lamp", "-1"])
        .unwrap();
    assert!(
        data.text("SKSE/Plugins/Lamp.ini")
            .contains("LampKey = 1000000\n")
    );
}

#[test]
fn a_wrong_change_leaves_a_plugin_file_as_it_is() {
    let data = with_plugins("wrong plugins");
    for (file, id, input, message) in [
        (INI, "Burn At Night:Light", "1", "true or false"),
        (INI, "iRange:Light", "1.5", "a whole number"),
        (INI, "fSpeed:Light", "inf", "a number"),
        (INI, "sColor:Light", "a ; b", "cannot have this value"),
        (INI, "sColor:Light", "a\n[b]", "cannot have this value"),
        (INI, "sColor:Light", " a", "cannot have this value"),
        (INI, "rule:Light", "c", "has no setting"),
        (TOML, "iSize:Fixes", "1.5", "a whole number"),
        (TOML, "id:[slot", "2", "has no setting"),
        (TOML, "day:Fixes", "2027-01-01", "has no setting"),
        ("../Torch.ini", "Level", "1", "There is no menu"),
    ] {
        let before = (data.text(INI), data.text(TOML));
        let name = file.trim_start_matches("SKSE/Plugins/");
        let error = data.run("set", &[name, id, input]).unwrap_err();
        assert!(error.contains(message), "{id}: {error}");
        assert_eq!((data.text(INI), data.text(TOML)), before, "{id}");
    }
    let error = data.run("reset", &["Torch.ini", "Level"]).unwrap_err();
    assert!(error.contains("is not known"), "{error}");

    data.write(INI, b"[A]\nb=1\0\n");
    data.write(TOML, "a = \"\"\"\nb = 1\n\"\"\"\n");
    let problems = data.list()["problems"].to_string();
    assert!(problems.contains("It is no text") && problems.contains("several lines"));
}

#[test]
fn a_hotkey_does_not_touch_those_of_other_mods() {
    let data = Data::new("hotkeys");
    let other = json!({"keycode": 30, "modName": "Other", "id": "Toggle"});
    data.write(
        HOTKEYS,
        json!({"version": 15, "keybinds": [other]}).to_string(),
    );
    data.run("set", &["Lamp", "Toggle", "34"]).unwrap();
    data.run("set", &["Lamp", "Toggle", "35"]).unwrap();
    assert_eq!(data.setting("Toggle")["value"], 35);
    let own = json!({"keycode": 35, "modName": "Lamp", "id": "Toggle"});
    let file: Value = serde_json::from_str(&data.text(HOTKEYS)).unwrap();
    assert_eq!(file, json!({"version": 15, "keybinds": [other, own]}));
    data.run("reset", &["Lamp", "Toggle"]).unwrap();
    assert_eq!(data.setting("Toggle")["value"], 0);

    data.write(HOTKEYS, "{\"version\": 15,");
    assert!(
        data.list()["problems"][0]
            .as_str()
            .unwrap()
            .contains("keybinds.json")
    );
    assert!(data.run("set", &["Lamp", "Toggle", "34"]).is_err());
    assert_eq!(
        data.text(HOTKEYS),
        "{\"version\": 15,",
        "a broken file is not replaced"
    );
}

#[test]
fn a_change_does_not_reach_the_library_through_a_link() {
    let data = Data::new("link");
    data.write("library.ini", "[Main]\nbOn=1\n");
    fs::create_dir_all(data.0.join("MCM/Settings")).unwrap();
    fs::hard_link(data.0.join("library.ini"), data.0.join(USER)).unwrap();
    data.run("set", &["Lamp", "bOn:Main", "false"]).unwrap();
    assert_eq!(data.text(USER), "[Main]\nbOn=0\n");
    assert_eq!(data.text("library.ini"), "[Main]\nbOn=1\n");
}

/// MCM Helper takes what is in the file of the user, also without a default of the mod.
#[test]
fn a_menu_without_names_or_defaults_can_be_set() {
    let data = Data::new("nameless");
    let switch = |id: &str, text: &str, source: &str| json!({ "type": "toggle", "id": id, "text": text, "valueOptions": { "sourceType": source } });
    let content = json!([
        switch("bOn:Main", "On", "ModSettingBool"),
        switch("", "", "GlobalValue"),
        switch("", "Burns", "GlobalValue"),
    ]);
    data.write(
        "MCM/Config/Bare/config.json",
        json!({ "pages": [{ "content": content }] }).to_string(),
    );
    let last = || data.list()["mods"].as_array().unwrap()[0].clone();
    let bare = last();
    assert_eq!(
        (&bare["title"], &bare["name"]),
        (&json!("Bare"), &json!("Bare"))
    );
    let settings = &bare["pages"][0]["settings"];
    assert_eq!(settings.as_array().unwrap().len(), 2);
    assert_eq!(settings[0]["value"], Value::Null);
    data.run("set", &["Bare", "bOn:Main", "true"]).unwrap();
    assert_eq!(last()["pages"][0]["settings"][0]["value"], true);
    data.run("reset", &["Bare", "bOn:Main"]).unwrap();
    assert_eq!(last()["pages"][0]["settings"][0]["value"], Value::Null);
}

#[test]
fn one_broken_menu_does_not_hide_the_others() {
    let data = Data::new("broken");
    data.write("MCM/Config/Broken/config.json", "{\"displayName\": \"x\",}");
    data.write("MCM/Config/Without menu/settings.ini", "[A]\nb=1\n");
    let list = data.list();
    assert_eq!(list["mods"].as_array().unwrap().len(), 1);
    let problems = list["problems"].as_array().unwrap();
    assert!(problems.len() == 1 && problems[0].as_str().unwrap().contains("Broken"));

    fs::remove_dir_all(data.0.join("MCM")).unwrap();
    assert_eq!(data.list(), json!({"mods": [], "game": [], "problems": []}));
    assert!(data.run("list", &["more"]).is_err());
}

/// What an update of a mod does: the file of the user stays, and the mod has a newer one.
#[test]
fn new_settings_of_an_update_are_shown_and_added() {
    let (data, first) = (Data::new("updated"), Data::new("update"));
    let first_folder = first.0.to_str().unwrap();
    let shown = |name: &str| -> Value {
        let list = data.run("list", &[first_folder]).unwrap();
        let list: Value = serde_json::from_str(&list).unwrap();
        let mods = list["mods"].as_array().unwrap();
        let found = mods.iter().find(|one| one["name"] == name).unwrap();
        let settings = found["pages"][0]["settings"].as_array().unwrap();
        let short = |s: &Value| json!([s["id"], s["value"], s["default"], s["missing"] == true]);
        settings.iter().map(short).collect()
    };
    let set = |name: &str, id: &str, value: &str| data.run("set", &[name, id, value, first_folder]);
    let rain = "SKSE/Plugins/Rain.ini";
    data.write(
        rain,
        "; mine\r\n[Main]\r\niDrops=9\r\niOld=1\r\n\r\n[Sky]\r\nbGray=1 ; as in winter\r\n",
    );
    first.write(
        rain,
        "[Main]\niDrops=3\n; How long it takes.\n; In hours.\nfLong=1.50 ; or 2\n\n\
         [Sky]\nbGray=0\n[Wind]\nsFrom=West\n",
    );
    let expected = json!([
        ["iDrops:Main", 9, 3, false],
        ["iOld:Main", 1, null, false],
        ["fLong:Main", 1.5, 1.5, true],
        ["bGray:Sky", true, false, false],
        ["sFrom:Wind", "West", "West", true],
    ]);
    assert_eq!(shown("Rain.ini"), expected);
    // Nothing is written before somebody changes one of them.
    set("Rain.ini", "iDrops:Main", "8").unwrap();
    assert!(data.run("set", &["Rain.ini", "fLong:Main", "2"]).is_err());
    assert!(set("Rain.ini", "fLong:Main", "long").is_err());
    assert!(!data.text(rain).contains("fLong"));
    set("rain.ini", "fLong:Main", "2").unwrap();
    assert_eq!(
        data.text(rain),
        "; mine\r\n[Main]\r\niDrops=8\r\niOld=1\r\n\
         ; How long it takes.\r\n; In hours.\r\n; or 2\r\nfLong=2.0\r\n\r\n\
         [Sky]\r\nbGray=1 ; as in winter\r\n[Wind]\r\nsFrom=West\r\n"
    );
    set("Rain.ini", "sFrom:Wind", "East").unwrap();
    assert_eq!(
        shown("Rain.ini")[4],
        json!(["sFrom:Wind", "East", "West", false])
    );

    // TOML is strict: nothing goes into a list, and no table comes twice.
    let snow = "SKSE/Plugins/Snow.toml";
    let old = "On = true\nWind = { From = 1 }\n[Main]\nList = [\n  \"a=b\",\n]\nTwice = [1]\n\
               [[Many]]\nx = 1\n";
    data.write(snow, old);
    first.write(
        snow,
        "On = true\nNew = \"a\\\"#b\" # text\n[Main]\nSize = 1.0\nTwice = 2\n[Wind]\nTo = 2\n\
         [Many]\ny = 1\n[Main.More]\nz = 3\n",
    );
    let expected = json!([
        ["On", true, true, false],
        ["New", "a\"#b", "a\"#b", true],
        ["Size:Main", 1.0, 1.0, true],
        ["z:Main.More", 3, 3, true],
    ]);
    assert_eq!(shown("Snow.toml"), expected);
    set("Snow.toml", "z:Main.More", "4").unwrap();
    let new = old.replace("[Main]\n", "[Main]\nSize = 1.0\n");
    assert_eq!(
        data.text(snow),
        format!("# text\nNew = \"a\\\"#b\"\n{new}[Main.More]\nz = 4\n")
    );
}

#[test]
fn new_settings_and_the_custom_file() {
    let (data, first) = (Data::new("updated-custom"), Data::new("update-custom"));
    let first_folder = first.0.to_str().unwrap();
    let list = || -> Value {
        let list = data.run("list", &[first_folder]).unwrap();
        let list: Value = serde_json::from_str(&list).unwrap();
        list["mods"][1]["pages"][0]["settings"].clone()
    };
    data.write("SKSE/Plugins/Rain.ini", "iDrops=3\n");
    data.write("SKSE/Plugins/Rain_custom.ini", "iWarm=7\n");
    first.write(
        "SKSE/Plugins/Rain.ini",
        "iDrops=3\niWarm=1\niNew=1\niAge=1\n",
    );
    first.write("SKSE/Plugins/Rain_Custom.ini", "iNew=2\niAge=8\n");
    let all = list();
    assert_eq!(
        (&all[1]["value"], &all[1]["default"]),
        (&json!(7), &json!(1))
    );
    assert_eq!(
        (&all[2]["value"], &all[2]["missing"]),
        (&json!(2), &json!(true))
    );
    let change = ["Rain.ini", "iNew", "5", first_folder];
    data.run("set", &change).unwrap();
    // The one that the user has in the other file already does not come twice.
    assert_eq!(
        data.text("SKSE/Plugins/Rain.ini"),
        "iDrops=3\niNew=5\niAge=8\n"
    );
    assert_eq!(data.text("SKSE/Plugins/Rain_custom.ini"), "iWarm=7\n");
    // If one of the two cannot be read, nobody knows what is missing.
    data.write("SKSE/Plugins/Rain_custom.ini", [0]);
    first.write("SKSE/Plugins/Rain.ini", "iDrops=3\niNewer=1\n");
    let all = list();
    let ids: Vec<_> = all.as_array().unwrap().iter().map(|s| &s["id"]).collect();
    assert_eq!(ids, ["iDrops", "iNew", "iAge"]);
}

#[test]
fn a_folder_of_a_plugin_has_defaults_too_and_so_have_its_looks() {
    let (data, first) = (Data::new("folders"), Data::new("folders-first"));
    let first_folder = first.0.to_str().unwrap();
    let short = || -> Value {
        let list = data.run("list", &[first_folder]).unwrap();
        let list: Value = serde_json::from_str(&list).unwrap();
        assert_eq!(list["problems"], json!([]));
        let mods = list["mods"].as_array().unwrap().iter().map(|one| {
            let settings = one["pages"][0]["settings"].as_array().unwrap().iter();
            let settings = settings.map(|s| json!([s["id"], s["value"], s["default"]]));
            json!([one["name"], one["title"], settings.collect::<Vec<_>>()])
        });
        mods.filter(|one| one[0].as_str().unwrap().contains('/'))
            .collect()
    };
    data.write("SKSE/Plugins/Lamp.dll", "");
    data.write("SKSE/Plugins/po3_Album.dll", "");
    data.write("SKSE/Plugins/Lamp/Settings.ini", "iGlow=2\n");
    data.write(
        "Interface/Album/styles.ini",
        "\u{feff}[Window]\nrBorderColor = #918A81AD\n",
    );
    // Without a plugin of this name, and in a folder below, it can be anything.
    data.write("Interface/Rain/styles.ini", "iDrops=1\n");
    data.write("Interface/Album/more/styles.ini", "iDrops=1\n");
    // The folder with the files as their mods brought them has no plugins.
    first.write("skse/plugins/lamp/settings.ini", "iGlow=1\niNew=5\n");
    first.write(
        "interface/album/styles.ini",
        "[Window]\nrBorderColor = #00000000\n",
    );
    let glow = json!([
        "Lamp/Settings.ini",
        "Lamp: Settings",
        [["iGlow", 2, 1], ["iNew", 5, 5]]
    ]);
    let border = "rBorderColor:Window";
    let album = "Interface/Album/styles.ini";
    let look = json!([album, "Album: Styles", [[border, "#918a81ad", "#00000000"]]]);
    assert_eq!(short(), json!([glow, look]));
    data.run("set", &["Lamp/Settings.ini", "iNew", "6", first_folder])
        .unwrap();
    assert_eq!(
        data.text("SKSE/Plugins/Lamp/Settings.ini"),
        "iGlow=2\niNew=6\n"
    );
    data.run("set", &[album, border, "#11223344"]).unwrap();
    assert!(data.text(album).ends_with("rBorderColor = #11223344\n"));

    // Modex says in another setting what is held with its key.
    let modex = "Interface/Modex/user/settings.json";
    data.write(
        modex,
        "{\n    \"Open Menu Keybind\": 211,\n    \"Open Menu Modifier\": 42\n}\n",
    );
    let list = data.list();
    let modex_is = |one: &&Value| one["name"] == modex;
    let found = list["mods"].as_array().unwrap().iter().find(modex_is);
    let found = found.unwrap();
    assert_eq!(found["title"], "Modex");
    let settings = &found["pages"][0]["settings"];
    assert_eq!(settings[0]["kind"], "key");
    assert_eq!(settings[0]["with"][0][0], "Open Menu Modifier");
    assert_eq!(settings[0]["with"][0][1][0], json!([42, 42]));
    assert_eq!(settings[1]["names"][1], json!([42, "Left Shift"]));
    data.run("set", &[modex, "Open Menu Modifier", "0"])
        .unwrap();
    assert!(data.text(modex).contains("\"Open Menu Modifier\": 0\n"));
}

#[test]
fn keys_and_levels_say_what_they_are_by_their_names() {
    let data = Data::new("names");
    let ini = "[Talk]\n; Keys, while somebody talks. DirectX scan codes; 0 is unassigned.\n\n\
               ; Another lamp\niKeyNextLamp=0\niKeyRepeatDelay=0\niOtherLamp=0\n\
               glow_scan_code=0\nLogLevel=info\nLogFile=info\n";
    data.write("SKSE/Plugins/Lamp.ini", ini);
    data.write("SKSE/Plugins/Lamp_user.ini", "[Talk]\niOtherLamp=2\n");
    let toml = "[Keybinds]\nsOilKey = \".\"\nsWaxKey = \"shift+x\"\nsGas = \"gas\"\n";
    data.write("SKSE/Plugins/Oil.toml", toml);
    data.write("SKSE/Plugins/Wax.ini", "[Talk]\niDrops=1\n");
    data.write("SKSE/Plugins/Wax.User.ini", "[Talk]\niDrops=2\n");
    let list = data.list();
    let short = |name: &str| -> Value {
        let mut mods = list["mods"].as_array().unwrap().iter();
        let settings = &mods.find(|one| one["name"] == name).unwrap()["pages"][0]["settings"];
        let settings = settings.as_array().unwrap().iter();
        let settings = settings.map(|s| json!([s["title"], s["kind"], s["value"]]));
        settings.collect()
    };
    let lamp = json!([
        ["iKeyNextLamp", "key", 0],
        ["iKeyRepeatDelay", "number", 0],
        ["iOtherLamp", "number", 2],
        ["glow_scan_code", "key", 0],
        ["LogLevel", "text", "info"],
        ["LogFile", "text", "info"]
    ]);
    assert_eq!(short("Lamp.ini"), lamp);
    let oil = json!([
        ["sOilKey", "key", 52],
        ["sWaxKey", "key", "42+45"],
        ["sGas", "text", "gas"]
    ]);
    assert_eq!(short("Oil.toml"), oil);
    assert_eq!(short("Wax.ini"), json!([["iDrops", "number", 2]]));
    let words = &list["mods"].as_array().unwrap()[1]["pages"][0]["settings"];
    assert_eq!(words[4]["words"][2], "info");
    assert_eq!(words[5]["words"], Value::Null);
    let set = |name: &str, id: &str, input: &str| {
        data.run("set", &[name, id, input]).unwrap();
    };
    set("Oil.toml", "sOilKey:Keybinds", "26");
    assert!(
        data.text("SKSE/Plugins/Oil.toml")
            .contains("sOilKey = \"[\"\n")
    );
    set("Wax.ini", "iDrops:Talk", "3");
    assert!(data.text("SKSE/Plugins/Wax.ini").contains("iDrops=1"));
    assert!(data.text("SKSE/Plugins/Wax.User.ini").contains("iDrops=3"));
    set("Lamp.ini", "iOtherLamp:Talk", "3");
    assert!(
        data.text("SKSE/Plugins/Lamp_user.ini")
            .ends_with("iOtherLamp=3\n")
    );
    set("Lamp.ini", "iKeyNextLamp:Talk", "47");
    assert!(
        data.text("SKSE/Plugins/Lamp.ini")
            .contains("iKeyNextLamp=47\n")
    );
}

#[test]
fn of_the_profiles_of_a_plugin_the_one_in_use_is_shown() {
    let (data, first) = (Data::new("profiles"), Data::new("profiles-first"));
    let first_folder = first.0.to_str().unwrap();
    data.write("SKSE/Plugins/Cam.dll", "");
    data.write("SKSE/Plugins/Cam/Cam.ini", "ProfileName=oil.ini\n");
    data.write("SKSE/Plugins/Cam/Profiles/Oil.ini", "fGlow=2.000000\n");
    data.write("SKSE/Plugins/Cam/Profiles/Wax.ini", "fGlow=3.000000\n");
    // A plugin can have this name, and its files are its own.
    data.write("SKSE/Plugins/Profiles.dll", "");
    data.write("SKSE/Plugins/Profiles/Settings.ini", "iDrops=1\n");
    // The mod brought both, and says another one.
    first.write("skse/plugins/cam/cam.ini", "ProfileName=Wax.ini\n");
    first.write("skse/plugins/cam/profiles/oil.ini", "fGlow=1.000000\n");
    first.write("skse/plugins/cam/profiles/wax.ini", "fGlow=1.000000\n");
    let titles = || -> Value {
        let list = data.run("list", &[first_folder]).unwrap();
        let list: Value = serde_json::from_str(&list).unwrap();
        assert_eq!(list["problems"], json!([]));
        let mods = list["mods"].as_array().unwrap().iter().map(|one| {
            let setting = &one["pages"][0]["settings"][0];
            json!([
                one["title"],
                setting["value"],
                setting["default"],
                setting["words"]
            ])
        });
        mods.collect()
    };
    let other = json!(["Profiles: Settings", 1, null, null]);
    let cam = json!(["Cam", "oil.ini", "Wax.ini", ["Oil.ini", "Wax.ini"]]);
    let lamp = json!(["Lamp", true, true, null]);
    let oil = json!(["Cam: Profile Oil", 2.0, 1.0, null]);
    assert_eq!(titles(), json!([lamp, cam, oil, other]));
    let set = |name: &str, id: &str, input: &str| {
        data.run("set", &[name, id, input, first_folder]).unwrap();
    };
    set("Cam/Profiles/Oil.ini", "fGlow", "1.5");
    assert_eq!(
        data.text("SKSE/Plugins/Cam/Profiles/Oil.ini"),
        "fGlow=1.5\n"
    );
    set("Cam/Cam.ini", "ProfileName", "Wax.ini");
    let wax = json!(["Cam: Profile Wax", 3.0, 1.0, null]);
    assert_eq!(titles()[2], wax);
}

const SEEN: &str = "SKSE/Plugins/AtriumSettings.menus.txt";
const WISHES: &str = "SKSE/Plugins/AtriumSettings.txt";

/// The tests of the engine have the same two files, see `engine/tests/core.cpp`.
#[test]
fn menus_that_live_in_the_save_are_shown_and_changed() {
    let data = Data::new("saves");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    let (seen, wishes) = (
        include_str!("../engine/tests/menus.txt").replace('\r', ""),
        include_str!("../engine/tests/wishes.txt").replace('\r', ""),
    );
    data.write(SEEN, &seen);
    data.write("Lamp.esp", "");
    // It does not count without our part in the game.
    assert_eq!(data.list().get("saves"), None);
    data.write("SKSE/Plugins/AtriumSettings.dll", "1");
    // Without its plugin, the mod is gone. What is wanted waits for it, until somebody forgets it.
    assert_eq!(data.list()["mods"][0]["name"], "LampMenu");
    assert_eq!(data.list()["mods"][1], Value::Null);
    data.write(WISHES, &wishes);
    let gone = json!([{ "name": "RainMenu", "title": "Quiet Rain", "settings": 1 }]);
    assert_eq!(data.list()["saves"]["gone"], gone);
    data.run("forget", &["RainMenu"]).unwrap();
    assert_eq!(data.list()["saves"]["gone"], json!([]));
    let line = "set\tRainMenu\t$Rain\t\tDrops\tslider\t0.3\t0.1\n";
    assert_eq!(data.text(WISHES), wishes.replace(line, ""));
    fs::remove_file(data.0.join(WISHES)).unwrap();
    data.write("Rain.esm", "");
    let mut texts = vec![0xff, 0xfe];
    let words = "$Lamp\tMagic Lamp\r\n$Rain\tWeather\r\n";
    texts.extend(words.encode_utf16().flat_map(u16::to_le_bytes));
    data.write("Interface/Translations/Lamp_ENGLISH.txt", texts);
    // Another mod has a text with the same name.
    let mut others = vec![0xff, 0xfe];
    others.extend("$Lamp\tWrong\r\n".encode_utf16().flat_map(u16::to_le_bytes));
    data.write("Interface/Translations/Aaa_ENGLISH.txt", others);
    let short = |mod_at: usize| {
        let list = data.list();
        assert_eq!(list["problems"], json!([]));
        let pages = list["mods"][mod_at]["pages"].as_array().unwrap().clone();
        let settings = pages.iter().flat_map(|page| {
            let settings = page["settings"].as_array().unwrap().iter();
            settings.map(|s| {
                json!([
                    page["title"],
                    s["group"],
                    s["title"],
                    s["place"],
                    s["value"],
                    s["default"]
                ])
            })
        });
        Value::from(settings.collect::<Vec<_>>())
    };
    let list = data.list();
    let names = |key: &str| {
        let mods = list["mods"].as_array().unwrap().iter();
        mods.map(|one| one[key].clone()).collect::<Vec<_>>()
    };
    assert_eq!(names("name"), ["LampMenu", "RainMenu"]);
    assert_eq!(names("title"), ["Magic Lamp", "Quiet Rain"]);
    // Nothing here says whether the text is a button. The twins can only be seen.
    let twin = |on: bool| json!(["Look", "", "Twin", "game", on, null]);
    assert_eq!(
        short(0),
        json!([
            ["", "", "Lamp burns", "save", true, true],
            ["", "", "Install", "game", "Click", null],
            ["Look", "Light", "Size", "save", 1.5, 1.5],
            ["Look", "Light", "Glow", "save", "#ff8000", "#ff8000"],
            ["Look", "Light", "Shape", "save", "Round", "Round"],
            ["Look", "Name", "Name", "save", "Old\tLamp", "Old\tLamp"],
            ["Look", "Name", "Size", "save", 38, 38],
            twin(false),
            twin(true),
        ])
    );
    // Without its entries, nobody can say what fits.
    let unread = json!(["Weather", "", "Unread", "game", "Some", null]);
    let drops = |now: f64| json!(["Weather", "", "Drops", "save", now, 0.1]);
    assert_eq!(short(1), json!([unread, drops(0.1)]));
    let list = data.list();
    let settings = list["mods"].as_array().unwrap().iter();
    let settings = settings.flat_map(|one| one["pages"].as_array().unwrap());
    let settings = settings.flat_map(|page| page["settings"].as_array().unwrap());
    let why: Vec<_> = settings.filter_map(|one| one.get("why")).collect();
    let twice = "The menu has two settings with this name.";
    assert_eq!(why, [twice, twice, "Its menu did not say what it can be."]);

    // The file that comes out is the one that the engine reads in its own test.
    let off = "Atrium wishes 1\r\noff\tSnowMenu\r\noff\tLampMenu\tLook\tLight\tGlow\r\n";
    data.write(WISHES, off);
    let set = |args: &[&str]| data.run("set", args);
    set(&["RainMenu", "$Rain\t\tDrops", "0.5"]).unwrap();
    set(&["lampmenu", "Look\tLight\tShape", r"Long \ thin"]).unwrap();
    set(&["LampMenu", "\t\tLamp burns", "false"]).unwrap();
    set(&["LampMenu", "Look\tName\tName", "New\tlamp"]).unwrap();
    set(&["RainMenu", "$Rain\t\tDrops", "0.3"]).unwrap();
    assert_eq!(data.text(WISHES), wishes);
    assert_eq!(short(1), json!([unread, drops(0.3)]));
    assert_eq!(
        short(0)[0],
        json!(["", "", "Lamp burns", "save", false, true])
    );

    for (args, reason) in [
        (
            ["LampMenu", "Look\tLight\tSize", "2.6"],
            "Size must be a number from 0 to 2.5.",
        ),
        (
            ["LampMenu", "Look\tLight\tShape", "1"],
            "Shape must be one of: Round, Square",
        ),
        (
            ["LampMenu", "Look\t\tTwin", "true"],
            "can only be changed in the game",
        ),
        (
            ["RainMenu", "$Rain\t\tUnread", "Some"],
            "can only be changed in the game",
        ),
        (
            ["LampMenu", "\t\tInstall", "Click"],
            "can only be changed in the game",
        ),
    ] {
        let refusal = set(&args).unwrap_err();
        assert!(refusal.contains(reason), "{refusal}");
    }
    assert_eq!(data.text(WISHES), wishes);

    // Saves with the change get the old value back, so that is a wish too.
    data.run("reset", &["LampMenu", "\t\tLamp burns"]).unwrap();
    let back = wishes.replace("toggle\t0\t1", "toggle\t1\t1");
    assert_eq!(data.text(WISHES), back);
    set(&["LampMenu", "Look\tLight\tGlow", "#000001"]).unwrap();
    let glow = "set\tLampMenu\tLook\tLight\tGlow\tcolor\t1\t16744448\n";
    // It was left out before, but whoever changes it wants it.
    let off = "off\tLampMenu\tLook\tLight\tGlow\n";
    let all = back.replace(off, "") + glow;
    assert_eq!(data.text(WISHES), all);

    // One setting is left as each save has it, and what the user wanted is still known.
    let glows = || {
        let setting = &data.list()["mods"][0]["pages"][1]["settings"][1];
        json!([setting["value"], setting["kept"], setting["failed"]])
    };
    assert_eq!(glows(), json!(["#000001", true, null]));
    let keep = |id: &str, on: &str| data.run("keep", &["lampmenu", id, on]);
    keep("Look\tLight\tGlow", "false").unwrap();
    assert_eq!(
        data.text(WISHES),
        all.replace("s 1\n", &format!("s 1\n{off}"))
    );
    assert_eq!(glows(), json!(["#ff8000", false, null]));
    assert_eq!(data.list()["mods"][0]["leftOut"], Value::Null);
    keep("Look\tLight\tGlow", "false").unwrap();
    keep("Look\tLight\tGlow", "true").unwrap();
    assert_eq!(data.text(WISHES), all);
    for nothing in ["Look\tLight\tSize", "Look\t\tTwin", "Other"] {
        keep(nothing, "false").unwrap_err();
    }
    data.run("keep", &["OtherMenu", "", "false"]).unwrap_err();
    // What could not be set, and why.
    let odd = seen.replace("Old one\tgone", "Glow\tlocked");
    data.write(
        SEEN,
        odd.replace("Quiet Rain\t\n", "Quiet Rain\t\nfailed\t\t\t\tsilent\n"),
    );
    let reason = "The menu did not let anybody change it.";
    assert_eq!(glows(), json!(["#000001", true, reason]));
    // Nobody wants it now, so it does not matter.
    keep("Look\tLight\tGlow", "false").unwrap();
    assert_eq!(glows(), json!(["#ff8000", false, null]));
    keep("Look\tLight\tGlow", "true").unwrap();
    let list = data.list();
    let saves = json!({
        "engine": "on", "lacks": ["skyui"], "on": true, "take": false, "seen": true,
        "others": ["MCM Memory"], "gone": [],
    });
    assert_eq!(list["saves"], saves);
    assert_eq!(list["mods"][0]["silent"], Value::Null);
    assert_eq!(list["mods"][1]["silent"], true);
    // The game ended there twice, and nobody knows what it has.
    data.write(
        SEEN,
        "Atrium menus 1\nmenu\tRainMenu\tRain.esm\t$Rain\t\nfailed\t\t\t\tcrashed\n",
    );
    data.write(WISHES, "Atrium wishes 1\noff\tRainMenu\n");
    let rain = &data.list()["mods"][0];
    assert_eq!(
        (&rain["crashed"], &rain["leftOut"]),
        (&json!(true), &json!(true))
    );
    data.run("keep", &["RainMenu", "", "true"]).unwrap();
    assert_eq!(data.text(WISHES), "Atrium wishes 1\n");
    data.write(WISHES, &all);
    data.write(SEEN, &seen);

    // A menu that is left out only shows what it has.
    keep("", "false").unwrap();
    assert_eq!(data.list()["mods"][0]["leftOut"], true);
    assert_eq!(glows(), json!([null, null, null]));
    keep("", "true").unwrap();
    assert_eq!(data.text(WISHES), all);
    data.write(WISHES, "Atrium wishes 1\noff\tlampmenu\n");
    assert_eq!(
        short(0)[0],
        json!(["", "", "Lamp burns", "game", null, null])
    );
    // All at once, and then without anything that was left out before.
    data.write(WISHES, &all);
    keep("", "false").unwrap();
    data.run("keep", &["", "", "false"]).unwrap();
    data.run("keep", &["", "", "false"]).unwrap();
    let mine = &all["Atrium wishes 1\n".len()..];
    let none = format!("Atrium wishes 1\noff\noff\tLampMenu\n{mine}");
    assert_eq!(data.text(WISHES), none);
    // One mod does not switch all the others on.
    keep("", "true").unwrap();
    assert_eq!(data.list()["saves"]["on"], false);
    keep("", "false").unwrap();
    assert_eq!(
        data.text(WISHES),
        none.replace("off\noff\tLampMenu", "off\tLampMenu\noff")
    );
    data.write(WISHES, &none);
    assert_eq!(short(1)[1][3], "game");
    data.run("take", &["true"]).unwrap();
    data.run("take", &["true"]).unwrap();
    let take = none.replace("off\noff", "take\noff");
    assert_eq!(data.text(WISHES), take);
    let saves = data.list()["saves"].clone();
    assert_eq!((&saves["on"], &saves["take"]), (&json!(true), &json!(true)));
    data.run("take", &["false"]).unwrap();
    data.run("keep", &["", "", "true"]).unwrap();
    keep("", "true").unwrap();
    assert_eq!(data.text(WISHES), all);
    // What the menu does not show any more can only be left out.
    let gone = "set\tLampMenu\tLook\tDark\tOld\tslider\t3\t2\n";
    data.write(WISHES, format!("Atrium wishes 1\n{gone}"));
    let last = || {
        let page = &data.list()["mods"][0]["pages"][1]["settings"];
        let last = page.as_array().unwrap().last().unwrap().clone();
        json!([
            last["title"],
            last["place"],
            last["value"],
            last["kept"],
            last["failed"]
        ])
    };
    let reason = "Its menu did not have this setting in the save you played last.";
    assert_eq!(last(), json!(["Old", "game", 3.0, true, reason]));
    set(&["LampMenu", "Look\tDark\tOld", "2"]).unwrap_err();
    keep("Look\tDark\tOld", "false").unwrap();
    assert_eq!(last(), json!(["Old", "game", 3.0, false, null]));
    // Another kind of option with the same name, such as after an update.
    data.write(
        WISHES,
        "Atrium wishes 1\nset\tLampMenu\t\t\tLamp burns\tslider\t0\t2\n",
    );
    assert_eq!(
        short(0)[0],
        json!(["", "", "Lamp burns", "save", true, true])
    );
    set(&["LampMenu", "\t\tLamp burns", "false"]).unwrap();
    let new = "Atrium wishes 1\nset\tLampMenu\t\t\tLamp burns\ttoggle\t0\t1\n";
    assert_eq!(data.text(WISHES), new);

    // What the engine would not read is not used here either, and stays as it is.
    for odd in [
        "Atrium wishes 2\n",
        "Atrium wishes 1\nset\tLampMenu\n",
        "Atrium wishes 1\ntoggle\tA\t1\t\n",
        "Atrium wishes 1\noff\tA\\x\n",
    ] {
        data.write(WISHES, odd);
        let problems = data.list()["problems"].to_string();
        assert!(problems.contains("AtriumSettings.txt"), "{odd}: {problems}");
        set(&["LampMenu", "\t\tLamp burns", "false"]).unwrap_err();
        assert_eq!(data.text(WISHES), odd);
    }
    data.write(SEEN, "Atrium menus 1\ntoggle\tA\t1\t\n");
    assert_eq!(data.list()["mods"], json!([]));
    let problems = data.list()["problems"].to_string();
    assert!(problems.contains("menus.txt: Line 2 is odd."), "{problems}");
}

#[test]
fn our_part_in_the_game_becomes_a_mod() {
    let data = Data::new("engine");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    // A copy of the program, with the part in the game beside it.
    let own = Data::new("engine-program");
    let program = own.0.join("atrium-settings.exe");
    fs::copy(env!("CARGO_BIN_EXE_atrium-settings"), &program).unwrap();
    let run = |args: &[&Path]| {
        let output = Command::new(&program).args(args).output().unwrap();
        let said = |text| String::from_utf8(text).unwrap();
        match output.status.success() {
            true => Ok(said(output.stdout)),
            false => Err(said(output.stderr)),
        }
    };
    let engine = || {
        let list = run(&["list".as_ref(), &data.0]).unwrap();
        serde_json::from_str::<Value>(&list).unwrap()["saves"].clone()
    };
    let make = || run(&["make".as_ref(), &data.0]);
    data.write("SkyUI_SE.esp", "");
    assert_eq!(engine(), Value::Null);
    assert!(make().unwrap_err().contains("not beside"));
    own.write("AtriumSettings.dll", "1");
    data.write(WISHES, "Atrium wishes 1\noff\n");
    // What it saw before it was taken out says nothing now.
    data.write("Lamp.esp", "");
    data.write(SEEN, include_str!("../engine/tests/menus.txt"));
    assert_eq!(engine()["engine"], "ready");
    let list = run(&["list".as_ref(), &data.0]).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&list).unwrap()["mods"],
        json!([])
    );
    make().unwrap();
    let new = json!({
        "engine": "on", "lacks": [], "on": true, "take": false, "seen": false, "others": [],
        "gone": [],
    });
    assert_eq!(engine(), new);
    assert_eq!(data.text(SEEN), "Atrium menus 1\n");
    own.write("AtriumSettings.dll", "2");
    assert_eq!(engine()["engine"], "old");
}

/// With something of it missing, SKSE asks at each start whether to quit, or Skyrim crashes.
#[test]
fn what_our_part_in_the_game_needs_is_named() {
    let folder = Data::new("needs");
    let data = folder.0.join("Data");
    let program = folder.0.join("atrium-settings.exe");
    fs::copy(env!("CARGO_BIN_EXE_atrium-settings"), &program).unwrap();
    folder.write("AtriumSettings.dll", "1");
    folder.write("Data/SkyUI_SE.esp", "");
    folder.write("Windows/System32/kernel32.dll", "");
    let version = |file: &str, version: &str| {
        let text = format!("MZ\0ProductVersion\0\0{version}\0\0ProductName\0");
        let text: Vec<_> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        folder.write(file, text);
    };
    let runtime = |of: &str| version("Windows/System32/msvcp140.dll", of);
    let lacks = || {
        let mut program = Command::new(&program);
        program.env("SystemRoot", folder.0.join("Windows"));
        let output = program.arg("list").arg(&data).output().unwrap();
        let list: Value = serde_json::from_slice(&output.stdout).unwrap();
        list["saves"]["lacks"].clone()
    };
    // Nobody knows the version of the game, so only Microsoft's part is missing for sure.
    assert_eq!(lacks(), json!(["runtime"]));
    runtime("14.36.32532.0");
    assert_eq!(lacks(), json!(["runtime"]));
    runtime("14.38.33130.0");
    assert_eq!(lacks(), json!([]));
    version("SkyrimSE.exe", "1.6.1170.0");
    folder.write("Data/SKSE/Plugins/versionlib-1-6-640-0.bin", "");
    assert_eq!(lacks(), json!(["library"]));
    folder.write("Data/SKSE/Plugins/versionlib-1-6-1170-0.bin", "");
    assert_eq!(lacks(), json!([]));
    // After an update of the game, the file for the old one does not help.
    version("SkyrimSE.exe", "1.6.1179.0");
    fs::remove_file(data.join("SkyUI_SE.esp")).unwrap();
    assert_eq!(lacks(), json!(["skyui", "library"]));
    // Nothing else helps on this one.
    version("SkyrimSE.exe", "1.5.97.0");
    assert_eq!(lacks(), json!(["skyrim"]));
}

const SHADERS: &str = "SKSE/Plugins/CommunityShaders/SettingsUser.json";

#[test]
fn known_json_files_are_shown_and_only_one_value_changes() {
    let data = Data::new("json");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    let text = r#"{
    "Cloud Shadows": { "Opacity": 0.800000011920929, "Speed" :3.0, "Far": 0.9800000190734864,
        "On": false, "CloudKey": 35 },
    "Disable at Boot": null,
    "Menu": {
        "Note": "a \"b\" \u00e4",
        "HDRLook": { "Colors": [1.0, 2.0], "fontRoles": { "Round": true } },
        "ToggleKey": 35,
        "OverlayToggleKey": [16, 35],
        "PadToggleKey": 83886336
    },
    "Version": "1-5-2-0", "a/b": 1, "a": { "b": 2 }, "Level":2
}
"#;
    data.write(SHADERS, text);
    data.write("SKSE/Plugins/Rules.json", r#"{ "on": true }"#);
    data.write(
        "SKSE/Plugins/SmoothCam.json",
        r#"{"nextPresetKey":-1,"bowAim":{"side":25.0}}"#,
    );
    data.write(
        "SKSE/Plugins/QuickLootIE/DefaultConfig.json",
        r#"{ "KeybindingTake": 18, "KeybindingTakeModifier": 0 }"#,
    );
    let first = Data::new("json-first");
    first.write(SHADERS, text.replace("0.800000011920929", "0.5"));
    let first_folder = first.0.to_str().unwrap();
    let list =
        || serde_json::from_str::<Value>(&data.run("list", &[first_folder]).unwrap()).unwrap();
    let short = |at: usize| {
        let mut all = Vec::new();
        for page in list()["mods"][at]["pages"].as_array().unwrap() {
            for s in page["settings"].as_array().unwrap() {
                let (title, group, id) = (&page["title"], &s["group"], &s["id"]);
                all.push(json!([
                    title,
                    group,
                    id,
                    s["kind"],
                    s["value"],
                    s["default"]
                ]));
            }
        }
        Value::from(all)
    };
    let mods = list();
    let names = mods["mods"].as_array().unwrap().iter();
    let names: Vec<_> = names.map(|one| &one["title"]).collect();
    assert_eq!(names, ["Community Shaders", "QuickLoot IE", "SmoothCam"]);
    let (clouds, note) = ("Cloud Shadows", "a \"b\" \u{e4}");
    assert_eq!(
        short(0),
        json!([
            ["", "", "Level", "number", 2, 2],
            [clouds, "", "Cloud Shadows/Opacity", "number", 0.8, 0.5],
            [clouds, "", "Cloud Shadows/Speed", "number", 3.0, 3.0],
            [clouds, "", "Cloud Shadows/Far", "number", 0.98, 0.98],
            [clouds, "", "Cloud Shadows/On", "toggle", false, false],
            [clouds, "", "Cloud Shadows/CloudKey", "number", 35, 35],
            ["Menu", "", "Menu/Note", "text", note, note],
            // The End key, which Windows and SKSE count in other ways.
            ["Menu", "", "Menu/ToggleKey", "key", 207, 207],
            [
                "Menu",
                "",
                "Menu/PadToggleKey",
                "number",
                83886336,
                83886336
            ],
            // Below all that have no headline.
            [
                "Menu",
                "HDR look · Font roles",
                "Menu/HDRLook/fontRoles/Round",
                "toggle",
                true,
                true
            ],
        ])
    );
    assert_eq!(
        short(1),
        json!([
            ["", "", "KeybindingTake", "key", 18, null],
            ["", "", "KeybindingTakeModifier", "number", 0, null]
        ])
    );
    assert_eq!(
        short(2),
        json!([
            ["", "", "nextPresetKey", "key", -1, null],
            ["Bow aim", "", "bowAim/side", "number", 25.0, null]
        ])
    );

    let name = "communityshaders/settingsuser.json";
    let mut now = text.to_owned();
    for (id, input, old, new) in [
        ("Cloud Shadows/Opacity", "1", "0.800000011920929", "1.0"),
        ("Cloud Shadows/Speed", "2.5", ":3.0", ":2.5"),
        ("Menu/Note", "\"\n", r#""a \"b\" \u00e4""#, r#""\"\n""#),
        ("Menu/HDRLook/fontRoles/Round", "false", "true", "false"),
        (
            "Menu/ToggleKey",
            "68",
            "\"ToggleKey\": 35",
            "\"ToggleKey\": 121",
        ),
        (
            "Menu/ToggleKey",
            "-1",
            "\"ToggleKey\": 121",
            "\"ToggleKey\": 0",
        ),
        ("Level", "-3", "\"Level\":2", "\"Level\":-3"),
    ] {
        data.run("set", &[name, id, input]).unwrap();
        now = now.replace(old, new);
        assert_eq!(data.text(SHADERS), now, "{id}");
    }
    assert_eq!(
        short(0)[7],
        json!(["Menu", "", "Menu/ToggleKey", "key", 0, 207])
    );
    for (id, input, reason) in [
        ("Menu/ToggleKey", "256", "must be a key of the keyboard"),
        ("Menu/ToggleKey", "End", "must be a key, or -1 for none"),
        ("Level", "1.5", "must be a whole number"),
        ("Cloud Shadows/Speed", "fast", "must be a number"),
        ("Menu/OverlayToggleKey", "35", "has no setting"),
        ("a/b", "3", "has no setting"),
    ] {
        let refusal = data.run("set", &[name, id, input]).unwrap_err();
        assert!(refusal.contains(reason), "{refusal}");
    }
    let refusal = data.run("reset", &[name, "Level"]).unwrap_err();
    assert!(refusal.contains("is not known"), "{refusal}");
    assert_eq!(data.text(SHADERS), now);

    // Newer versions only keep what somebody changed.
    assert_eq!(list()["mods"][0]["partly"], Value::Null);
    data.write(SHADERS, now.replace("1-5-2-0", "2-2-2-0"));
    assert_eq!(list()["mods"][0]["partly"], true);

    // As some editors save it.
    data.write(SHADERS, format!("\u{feff}{now}"));
    assert_eq!(short(0).as_array().unwrap().len(), 10);
    data.run("set", &[name, "Level", "4"]).unwrap();
    let now = now.replace("\"Level\":-3", "\"Level\":4");
    assert_eq!(data.text(SHADERS), format!("\u{feff}{now}"));

    // One without any setting is not there, and one that nobody can read is a problem.
    data.write(SHADERS, r#"{ "Version": "1", "List": [1] }"#);
    assert_eq!(list()["mods"].as_array().unwrap().len(), 2);
    fs::write(data.0.join(SHADERS), [b'"', 255, b'"']).unwrap();
    let damaged = |all: Value| {
        let mods = all["mods"].as_array().unwrap().iter();
        let why: Vec<_> = mods.filter_map(|one| one["damaged"].as_str()).collect();
        why.join("\n")
    };
    let why = damaged(list());
    assert!(why.contains("SettingsUser.json"), "{why}");

    // A damaged one stays as it is, and the others are still there.
    for odd in ["{ \"Level\": 2, }", "[1]", "", "{} {}"] {
        data.write(SHADERS, odd);
        let all = list();
        assert_eq!(all["mods"].as_array().unwrap().len(), 3);
        let why = damaged(all);
        assert!(why.contains("SettingsUser.json"), "{odd}: {why}");
        data.run("set", &[name, "Level", "3"]).unwrap_err();
        assert_eq!(data.text(SHADERS), odd);
    }
}

const PAGE: &str = "SKSE/Plugins/dMenu/customSettings/Lamp Light.json";

fn page(data: &Data, ini: &str) {
    let text = r#"{ "ini": "INI", "data": [
        { "type": "group", "text": { "name": "All of the lamp" }, "entries": [
            { "type": "checkbox", "text": { "name": "On", "desc": "Light it" }, "default": true,
              "ini": { "section": "Main", "id": "On" }, "control": { "id": "on" } },
            { "type": "group", "text": { "name": "Flame" }, "entries": [
                { "type": "slider", "text": { "name": "Height" }, "default": 0.029999999329447746,
                  "style": { "min": 0, "max": 2.5, "step": 0.10000000149011612 },
                  "ini": { "section": "Main", "id": "Height" } },
                { "type": "text", "text": { "name": "Only a note" } },
                { "type": "group", "text": { "name": "Glow" }, "entries": [
                    { "type": "color", "text": { "name": "Colour" },
                      "default": { "r": 1.0, "g": 0.5, "b": 0.0, "a": 0.2 },
                      "ini": { "section": "Glow", "id": "Colour" } },
                    { "type": "checkbox", "text": { "name": "On again" },
                      "ini": { "section": "Main", "id": "On" } } ] } ] },
            { "type": "group", "text": { "name": "Use" }, "entries": [
                { "type": "dropdown", "text": { "name": "Oil" }, "default": 1,
                  "options": ["Whale", "Olive"], "ini": { "section": "Use", "id": "Oil" } },
                { "type": "keymap", "text": { "name": "Key" }, "default": 38,
                  "ini": { "section": "Use", "id": "Key" } },
                { "type": "textbox", "text": { "name": "Name" }, "default": "old lamp",
                  "ini": { "section": "Use", "id": "Name" } },
                { "type": "checkbox", "text": { "name": "Nowhere" }, "ini": { "id": "Gone" } },
                { "type": "button", "id": "x", "text": { "name": "Press" } } ] } ] } ] }"#;
    data.write(PAGE, text.replace("INI", ini));
}

#[test]
fn long_groups_of_dmenu_are_pages_and_short_ones_are_below_each_other() {
    let data = Data::new("dmenu-long");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    let of = |count: usize| {
        let group = |name: &str| {
            let one = |at| json!({ "type": "checkbox", "text": { "name": "On" }, "ini": { "section": name, "id": format!("On{at}") } });
            json!({ "type": "group", "text": { "name": name }, "entries": (0..count).map(one).collect::<Vec<_>>() })
        };
        data.write(
            PAGE,
            json!({ "data": [group("Oil"), group("Wax")] }).to_string(),
        );
        let list: Value = serde_json::from_str(&data.run("list", &[]).unwrap()).unwrap();
        let pages = list["mods"][0]["pages"].as_array().unwrap().iter();
        let said = pages.map(|page| json!([page["title"], page["settings"][0]["group"]]));
        said.collect::<Vec<_>>()
    };
    assert_eq!(of(12), [json!(["", "Oil"])]);
    assert_eq!(of(13), [json!(["Oil", ""]), json!(["Wax", ""])]);
}

#[test]
fn what_a_mod_starts_with_can_be_in_a_second_file() {
    let data = Data::new("starts");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    page(&data, r"Data\\SKSE\\Plugins\\Lamp.ini");
    let (ini, starts) = ("SKSE/Plugins/Lamp.ini", "SKSE/Plugins/Lamp.defaults.ini");
    data.write(starts, "[Main]\nHeight = 2\nWick = 3\n[Use]\nOil = 0\n");
    data.write("SKSE/Plugins/Wax.ini", "[Main]\nDrops = 7\n");
    data.write("SKSE/Plugins/Wax.Default.ini", "[Main]\nDrops = 5\n");
    let list = || {
        let list: Value = serde_json::from_str(&data.run("list", &[]).unwrap()).unwrap();
        let mut all = Vec::new();
        for one in list["mods"].as_array().unwrap() {
            let pages = one["pages"].as_array().unwrap().iter();
            for s in pages.flat_map(|page| page["settings"].as_array().unwrap()) {
                all.push(json!([one["title"], s["id"], s["value"], s["default"]]));
            }
        }
        all
    };
    // The page alone would say 0.03 and 1.
    let all = list();
    let has = |one: Value| assert!(all.contains(&one), "{one} is not in {all:?}");
    has(json!(["Lamp Light", "Height:Main", 2.0, 2.0]));
    has(json!(["Lamp Light", "Oil:Use", 0, 0]));
    has(json!(["Lamp Light", "Key:Use", 38, 38]));
    has(json!(["Lamp", "Wick:Main", 3, null]));
    has(json!(["Wax", "Drops:Main", 7, 5]));
    assert_eq!(all.len(), 8);

    let set = ["dMenu/Lamp Light.json", "Height:Main", "1.5"];
    data.run("set", &set).unwrap();
    let read = |file: &str| fs::read_to_string(data.0.join(file)).unwrap();
    assert!(read(ini).contains("Height=1.5\r\n"));
    assert!(read(ini).contains("Oil=0\r\n"));
    assert!(read(starts).contains("Height = 2"));
}

#[test]
fn what_the_menu_of_a_plugin_has_too_is_only_in_the_menu() {
    let data = Data::new("with-menu");
    for file in ["config.json", "settings.ini"] {
        let file = format!("MCM/Config/Lamp/{file}");
        data.write(&file, data.text(&file).replace("fSize", "fLampSize"));
    }
    let file = "[Main]\nOn=true\nWick=3\n[Look]\nShape=5\n[Other]\nlamp_size=1\nStyle=Old\n";
    data.write("SKSE/Plugins/Lamp.ini", file);
    let in_file = || {
        let list = data.list();
        let mods = list["mods"].as_array().unwrap();
        let lamp = mods.iter().find(|one| one["name"] == "Lamp.ini").unwrap();
        assert_eq!(lamp["title"], "Lamp: more");
        let all = lamp["pages"][0]["settings"].as_array().unwrap().iter();
        all.map(|one| one["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    // The menu has another shape, but nobody changed it, so that of the file still counts. A style
    // can be anything.
    assert_eq!(in_file(), ["Wick:Main", "Shape:Look", "Style:Other"]);
    data.run("set", &["Lamp", "iShape:Look", "1"]).unwrap();
    assert_eq!(in_file(), ["Wick:Main", "Style:Other"]);
    assert_eq!(data.text("SKSE/Plugins/Lamp.ini"), file);
}

#[test]
fn pages_of_dmenu_are_shown_and_only_their_ini_changes() {
    let data = Data::new("dmenu");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    page(&data, r"Data\\SKSE\\Plugins\\Lamp.ini");
    let ini = "SKSE/Plugins/Lamp.ini";
    let list = || serde_json::from_str::<Value>(&data.run("list", &[]).unwrap()).unwrap();
    let short = || {
        let mut all = Vec::new();
        for one in list()["mods"].as_array().unwrap() {
            for page in one["pages"].as_array().unwrap() {
                for s in page["settings"].as_array().unwrap() {
                    let (id, group) = (&s["id"], &s["group"]);
                    all.push(json!([
                        one["name"],
                        page["title"],
                        group,
                        id,
                        s["kind"],
                        s["value"],
                        s["default"]
                    ]));
                }
            }
        }
        Value::from(all)
    };
    let name = "dMenu/Lamp Light.json";
    let of_page = |on: bool, height: f64, colour: &str, oil: i64, key: i64, text: &str| {
        json!([
            [name, "", "", "On:Main", "toggle", on, true],
            [name, "", "Flame", "Height:Main", "slider", height, 0.03],
            [
                name,
                "",
                "Flame · Glow",
                "Colour:Glow",
                "color",
                colour,
                "#ff8000"
            ],
            [name, "", "Use", "Oil:Use", "list", oil, 1],
            [name, "", "Use", "Key:Use", "key", key, 38],
            [name, "", "Use", "Name:Use", "text", text, "old lamp"],
        ])
    };
    // Without an INI file, everything is as the page says it.
    assert_eq!(short(), of_page(true, 0.03, "#ff8000", 1, 38, "old lamp"));
    let mods = list();
    let one = &mods["mods"][0];
    assert_eq!(
        (&one["title"], &one["file"]),
        (&json!("Lamp Light"), &json!(ini))
    );
    let flame = &one["pages"][0]["settings"][1];
    assert_eq!(
        [&flame["min"], &flame["max"], &flame["step"]],
        [0.0, 2.5, 0.1]
    );
    assert_eq!(one["pages"][0]["settings"][0]["help"], "Light it");
    assert_eq!(
        one["pages"][0]["settings"][3]["labels"],
        json!(["Whale", "Olive"])
    );

    // The first change makes a whole file, as dMenu does.
    data.run("set", &["dmenu/lamp light.json", "Oil:Use", "0"])
        .unwrap();
    let whole = "[Main]\r\nOn=true\r\nHeight=0.03\r\n[Glow]\r\nColour=855671039\r\n\
                 [Use]\r\nOil=0\r\nKey=38\r\nName=old lamp\r\n";
    assert_eq!(data.text(ini), whole);

    // Later ones change one line. What the page does not have is shown as in any other file.
    let mut now =
        "; mine\n[main]\nON = false\nExtra=5\n[Glow]\nColour=2147483647\n[Use]\nOil=9\nKey=0\n"
            .to_owned();
    data.write(ini, &now);
    let mut expected = of_page(false, 0.03, "#ffffff", 9, 0, "old lamp");
    let extra = json!(["Lamp.ini", "", "main", "Extra:main", "number", 5, null]);
    expected.as_array_mut().unwrap().insert(0, extra);
    assert_eq!(short(), expected);
    for (id, input, old, new) in [
        ("On:Main", "true", "ON = false", "ON = true"),
        ("Colour:Glow", "#010203", "=2147483647", "=2130903553"),
        ("Oil:Use", "1", "Oil=9", "Oil=1"),
        ("Key:Use", "256", "Key=0", "Key=256"),
        ("Key:Use", "-1", "Key=256", "Key=0"),
        ("Name:Use", "a = b; c", "Key=0\n", "Key=0\nName=a = b; c\n"),
        ("Height:Main", "1.5", "Extra=5\n", "Extra=5\nHeight=1.5\n"),
    ] {
        data.run("set", &[name, id, input]).unwrap();
        now = now.replace(old, new);
        assert_eq!(data.text(ini), now, "{id}");
    }
    data.run("reset", &[name, "Colour:Glow"]).unwrap();
    now = now.replace("=2130903553", "=855671039");
    assert_eq!(data.text(ini), now);
    // Of a colour that nobody can read, how much is seen through it is as in the default.
    data.write(
        ini,
        now.replace("=855671039", "=red")
            .replace("=1.5", "=0.05000000074505806"),
    );
    assert_eq!(short()[3][5], Value::Null);
    assert_eq!(short()[2][5], 0.05);
    data.run("set", &[name, "Colour:Glow", "#ff8000"]).unwrap();
    data.run("set", &[name, "Height:Main", "1.5"]).unwrap();
    assert_eq!(data.text(ini), now);
    for (id, input, reason) in [
        ("Height:Main", "2.6", "a number from 0 to 2.5"),
        ("Oil:Use", "2", "a whole number from 0 to 1"),
        ("Name:Use", "a\nKey=1", "cannot have this value"),
        ("On:Main", "1", "true or false"),
        ("Gone:", "true", "has no setting"),
    ] {
        let refusal = data.run("set", &[name, id, input]).unwrap_err();
        assert!(refusal.contains(reason), "{refusal}");
    }
    assert_eq!(data.text(ini), now);

    // What the mod brought goes before what its page says.
    let first = Data::new("dmenu-first");
    first.write(ini, "[Use]\nOil=0\n[Glow]\nColour=16909060");
    let first_folder = first.0.to_str().unwrap();
    let with_first: Value =
        serde_json::from_str(&data.run("list", &[first_folder]).unwrap()).unwrap();
    let settings = &with_first["mods"][1]["pages"][0]["settings"];
    assert_eq!(settings[3]["default"], 0);
    assert_eq!(settings[4]["default"], 38);
    assert_eq!(settings[2]["default"], "#040302");
    assert_eq!(data.text(ini), now);

    // Only files of plugins, wherever a page leads.
    for odd in [
        r"C:\\Lamp.ini",
        r"Data\\SKSE\\Plugins\\..\\..\\..\\Skyrim.ini",
        r"Data\\SKSE\\Plugins\\C:Lamp.ini",
        r"Data\\SKSE\\Plugins\\Lamp.dll",
        r"Data\\SKSE\\Plugins",
        r"Data\\Lamp.ini",
        "",
    ] {
        page(&data, odd);
        let all = list();
        assert_eq!(all["mods"].as_array().unwrap().len(), 1, "{odd}");
        assert!(
            all["problems"][0]
                .as_str()
                .unwrap()
                .contains("Lamp Light.json")
        );
        data.run("set", &[name, "On:Main", "true"]).unwrap_err();
    }
    // Other files there are no pages, and a page without settings is not shown.
    data.write(&PAGE.replace("Light.json", "Light.txt"), "no page");
    data.write(
        &PAGE.replace("Light", "Notes"),
        r#"{ "data": [{ "type": "text" }] }"#,
    );
    data.write(
        &PAGE.replace("Light", "Parts"),
        r#"{ "data": [{ "type": "group" },
        { "type": "checkbox", "ini": { "section": "A", "id": "b" } }] }"#,
    );
    page(&data, r"Data\\SKSE\\Plugins\\Lamp.ini");
    let all = list();
    assert_eq!(all["problems"], json!([]));
    let names = all["mods"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| &one["name"]);
    assert_eq!(
        names.collect::<Vec<_>>(),
        ["Lamp.ini", name, "dMenu/Lamp Parts.json"]
    );
    assert_eq!(all["mods"][2]["pages"].as_array().unwrap().len(), 1);
    // A file of which the page has everything is not shown beside it.
    data.write(ini, now.replace("Extra=5\n", ""));
    assert_eq!(list()["mods"][0]["name"], name);
    data.write(ini, &now);

    // Another way to write the same place, and the place that counts if there is none.
    page(&data, "data/skse/plugins//Lamp.INI");
    assert_eq!(list()["mods"][1]["file"], "SKSE/Plugins/Lamp.INI");
    data.write(PAGE, "\u{feff}{ \"data\": [{ \"type\": \"checkbox\", \"ini\": { \"section\": \"A\", \"id\": \"b\" } }] }");
    let file = "SKSE/Plugins/dMenu/customSettings/ini/Lamp Light.ini";
    assert_eq!(list()["mods"][1]["file"], file);
    data.run("set", &[name, "b:A", "true"]).unwrap();
    assert_eq!(data.text(file), "[A]\r\nb=true\r\n");
}

/// A collection can have a mod with the settings of its author.
#[test]
fn what_another_mod_brought_for_a_menu_is_its_default() {
    let (data, first) = (Data::new("layers"), Data::new("layers-first"));
    let _ = fs::remove_dir_all(first.0.join("MCM/Config"));
    let first_folder = first.0.to_str().unwrap();
    let theirs = "[Main]\nfSize=2\n[Look]\nsStyle=New\n";
    let keys = |lamp: i64| {
        json!({ "version": 13, "keybinds": [
            { "keycode": 30, "modName": "Snow", "id": "Toggle" },
            { "keycode": lamp, "modName": "Lamp", "id": "Toggle" } ] })
        .to_string()
    };
    first.write(USER, theirs);
    first.write(HOTKEYS, keys(45));
    data.write(USER, "[Main]\nfSize=0.5\nbOn=0\n");
    data.write(HOTKEYS, keys(50));
    data.write("Lamp.esp", "");
    data.write("SKSE/Plugins/AtriumSettings.dll", "");
    data.write(SEEN, include_str!("../engine/tests/menus.txt"));
    let wish = |rest: &str| format!("Atrium wishes 1\n{rest}");
    let burns = |value: i64| format!("set\tLampMenu\t\t\tLamp burns\ttoggle\t{value}\t1\n");
    let size = |value: &str| format!("set\tLampMenu\tLook\tLight\tSize\tslider\t{value}\t1.0\n");
    // What it was in the save of the author.
    let shape = "set\tLampMenu\tLook\tLight\tShape\tlist\tSquare\tLong \\\\ thin\n";
    first.write(WISHES, wish(&(burns(0) + &size("2.0") + shape)));
    data.write(WISHES, wish(&size("2.5")));
    let shown = |args: &[&str]| {
        let list: Value = serde_json::from_str(&data.run("list", args).unwrap()).unwrap();
        let mut all = Vec::new();
        for (name, id) in [
            ("Lamp", "bOn:Main"),
            ("Lamp", "fSize:Main"),
            ("Lamp", "sStyle:Look"),
            ("Lamp", "Toggle"),
            ("LampMenu", "\t\tLamp burns"),
            ("LampMenu", "Look\tLight\tSize"),
        ] {
            let mut mods = list["mods"].as_array().unwrap().iter();
            let one = mods.find(|one| one["name"] == name).unwrap();
            let pages = one["pages"].as_array().unwrap().iter();
            let mut settings = pages.flat_map(|page| page["settings"].as_array().unwrap());
            let one = settings.find(|setting| setting["id"] == id).unwrap();
            all.push(json!([one["value"], one["default"]]));
        }
        Value::from(all)
    };
    let of_mods = json!([
        [false, true],
        [0.5, 1.0],
        ["Old", "Old"],
        [50, 0],
        [true, true],
        [2.5, 1.0]
    ]);
    assert_eq!(shown(&[]), of_mods);
    // The game does not know that a list wanted another style, so the value is still the old one.
    let of_list = json!([
        [false, true],
        [0.5, 2.0],
        ["Old", "New"],
        [50, 45],
        [true, false],
        [2.5, 2.0]
    ]);
    assert_eq!(shown(&[first_folder]), of_list);

    for (name, id) in [
        ("Lamp", "bOn:Main"),
        ("Lamp", "fSize:Main"),
        ("Lamp", "Toggle"),
        ("LampMenu", "\t\tLamp burns"),
        ("LampMenu", "Look\tLight\tSize"),
        ("LampMenu", "Look\tLight\tShape"),
    ] {
        data.run("reset", &[name, id, first_folder]).unwrap();
    }
    assert_eq!(data.text(USER), "[Main]\nfSize=2\n");
    assert_eq!(data.text(WISHES), wish(&(size("2.0") + &burns(0) + shape)));
    let list = shown(&[first_folder]);
    assert_eq!(list[3], json!([45, 45]));
    assert_eq!(list[4], json!([false, false]));
    // Without that mod, everything goes back to the one of the menu.
    data.run("reset", &["Lamp", "Toggle"]).unwrap();
    data.run("reset", &["Lamp", "fSize:Main"]).unwrap();
    assert_eq!(shown(&[])[3], json!([0, 0]));
    assert_eq!(data.text(USER), "[Main]\n");
}

#[test]
fn a_setting_says_which_switch_it_needs() {
    let data = Data::new("needs");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    let switch = |kind: &str, id: &str, source: &str, group: i64| json!({"type": kind, "id": id, "groupControl": group, "valueOptions": {"sourceType": source}});
    let size = |id: &str, needs: Value| json!({"type": "slider", "id": id, "groupCondition": needs, "valueOptions": {"sourceType": "ModSettingFloat"}});
    let menu = json!({ "modName": "Lamp", "displayName": "Lamp", "pages": [
        { "pageDisplayName": "", "content": [
            switch("toggle", "bOn:Main", "ModSettingBool", 1),
            switch("hiddenToggle", "bOther:Main", "ModSettingBool", 2),
            switch("toggle", "bInSave", "GlobalValue", 3),
            switch("toggle", "bNone:Main", "ModSettingBool", 0),
            size("fNone:Main", json!(0)),
            size("fA:Main", json!(1)),
            size("fB:Main", json!({ "NOT": 1 })),
            size("fC:Main", json!(2)),
            size("fD:Main", json!(3)),
            size("fE:Main", json!({ "AND": [1, 2] })),
            size("fF:Main", json!(4)),
        ] },
        // The numbers are those of the same page.
        { "pageDisplayName": "", "content": [size("fG:Main", json!(1))] },
    ] });
    data.write("MCM/Config/Lamp/config.json", menu.to_string());
    let checkbox = |name: &str, control: Value| json!({ "type": "checkbox", "text": { "name": name }, "ini": { "section": "Main", "id": name }, "default": true, "control": control });
    let needs = |id: &str, value: bool| json!({ "type": "checkbox", "id": id, "value": value });
    let of_game = json!({ "type": "gameSetting", "id": "burn", "value": true });
    let group = |name: &str, needs: Value, entries: Value| json!({ "type": "group", "text": { "name": name }, "control": { "requirements": needs }, "entries": entries });
    let page = json!({ "data": [group("Oil", json!([needs("burn", true)]), json!([
        // It is after some that need it.
        checkbox("Smell", json!({ "requirements": [needs("smoke", false)] })),
        group("Smoke", json!([needs("smoke", true), of_game]), json!([
            checkbox("Thick", json!({ "failAction": "hide" })),
            group("Deep", json!([]), json!([
                checkbox("Black", json!({ "requirements": [needs("elsewhere", true)] })),
            ])),
        ])),
        checkbox("Smokes", json!({ "id": "smoke" })),
        // Its group needs this one itself, and then nobody could switch it on again.
        checkbox("Burns", json!({ "id": "burn" })),
    ]))] });
    data.write(
        "SKSE/Plugins/dMenu/customSettings/Oil.json",
        page.to_string(),
    );
    let list = data.list();
    assert_eq!(list["problems"], json!([]));
    let of = |at: usize| {
        let pages = list["mods"][at]["pages"].as_array().unwrap().iter();
        let settings = pages.flat_map(|page| page["settings"].as_array().unwrap());
        let told = settings.filter_map(|one| Some((one["id"].as_str()?, one.get("needs")?)));
        let told = told.map(|(id, needs)| json!([id, needs]));
        Value::from(told.collect::<Vec<_>>())
    };
    assert_eq!(
        of(0),
        json!([
            ["fA:Main", "bOn:Main"],
            ["fB:Main", { "not": "bOn:Main" }],
            ["fE:Main", { "not": { "any": [{ "not": "bOn:Main" }, null] } }],
        ])
    );
    let no = |id: &str| json!({ "not": id });
    let all = |ids: Vec<Value>| json!({ "not": { "any": ids } });
    let (burns, smokes) = (|| no("Burns:Main"), || no("Smokes:Main"));
    assert_eq!(
        of(1),
        json!([
            ["Smell:Main", all(vec![burns(), json!("Smokes:Main")])],
            ["Smokes:Main", "Burns:Main"],
            ["Thick:Main", all(vec![burns(), smokes(), Value::Null])],
            ["Black:Main", all(vec![burns(), smokes(), Value::Null])],
        ])
    );
}

#[test]
fn a_file_with_the_keys_of_windows_gets_those() {
    let (data, first) = (Data::new("windows-keys"), Data::new("windows-keys-first"));
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    let file = "SKSE/Plugins/Camera.ini";
    let text = "[Keys]\r\n; 0x24 is Home. F1-F12 keys range from 0x70 to 0x7B\r\n\
                MenuKey=0x24\r\n\r\nNextKey = 121 ; none is 0\r\nCount=36\r\n";
    data.write(file, text);
    first.write(file, text);
    let first_folder = first.0.to_str().unwrap();
    let shown = || {
        let list: Value =
            serde_json::from_str(&data.run("list", &[first_folder]).unwrap()).unwrap();
        let all = list["mods"][0]["pages"][0]["settings"].as_array().unwrap();
        let all = all
            .iter()
            .map(|s| json!([s["kind"], s["value"], s["default"], s["help"]]));
        all.collect::<Vec<_>>()
    };
    let help = "0x24 is Home. F1-F12 keys range from 0x70 to 0x7B";
    // Home and F10, by their places on the keyboard.
    let old = [
        json!(["key", 199, 199, help]),
        json!(["key", 68, 68, "none is 0"]),
        json!(["number", 36, 36, ""]),
    ];
    assert_eq!(shown(), old);
    let set = |id: &str, key: &str| data.run("set", &["Camera.ini", id, key]);
    set("MenuKey:Keys", "207").unwrap();
    set("NextKey:Keys", "59").unwrap();
    let new = text.replace("Key=0x24", "Key=0x23").replace("121", "112");
    assert_eq!(data.text(file), new);
    // Without a key, it is still one, and can get another.
    set("MenuKey:Keys", "-1").unwrap();
    set("NextKey:Keys", "0").unwrap();
    assert_eq!(shown()[0], json!(["key", 0, 199, help]));
    assert_eq!(shown()[1], json!(["key", 0, 68, "none is 0"]));
    // The buttons of a controller have no number there.
    let refusal = set("MenuKey:Keys", "270").unwrap_err();
    assert!(refusal.contains("a key of the keyboard"), "{refusal}");
    set("MenuKey:Keys", "199").unwrap();
    set("NextKey:Keys", "68").unwrap();
    assert_eq!(data.text(file), text);
    assert_eq!(shown(), old);
}

#[test]
fn settings_over_the_ones_of_the_mod_go_into_the_own_file() {
    let data = Data::new("below");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    let folder = "SKSE/Plugins/hdtSkinnedMeshConfigs";
    let (below, own) = (
        format!("{folder}/configs.json"),
        format!("{folder}/userConfigs.json"),
    );
    let text = r#"{ "smp": { "names": [], "budgetMs": 3.0, "sampleSize": 1 }, "wind": { "enabled": true } }"#;
    data.write(&below, text);
    let shown = || {
        let list = data.list();
        assert_eq!(list["problems"], json!([]));
        assert_eq!(list["mods"][0]["title"], "FSMP");
        let mut all = Vec::new();
        for page in list["mods"][0]["pages"].as_array().unwrap() {
            for s in page["settings"].as_array().unwrap() {
                all.push(json!([page["title"], s["title"], s["value"], s["default"]]));
            }
        }
        all
    };
    let expected = |budget: f64, wind: bool| {
        [
            json!(["Smp", "budgetMs", budget, 3.0]),
            json!(["Smp", "sampleSize", 1, 1]),
            json!(["Wind", "enabled", wind, true]),
        ]
    };
    assert_eq!(shown(), expected(3.0, true));
    let name = "hdtSkinnedMeshConfigs/userConfigs.json";
    let set = |id: &str, value: &str| data.run("set", &[name, id, value]).unwrap();
    set("wind/enabled", "false");
    assert_eq!(
        data.text(&own),
        "{\n  \"wind\": {\n    \"enabled\": false\n  }\n}\n"
    );
    set("smp/budgetMs", "4");
    set("wind/enabled", "true");
    set("wind/enabled", "false");
    set("smp/sampleSize", "2");
    assert_eq!(
        data.text(&own),
        "{\n  \"wind\": {\n    \"enabled\": false\n  },\n  \"smp\": {\n    \"budgetMs\": 4.0,\n    \"sampleSize\": 2\n  }\n}\n"
    );
    // The menu of the mod can write 4 for 4.0.
    data.write(&own, r#"{"smp":{"budgetMs":4},"wind":{}}"#);
    assert_eq!(shown()[0], json!(["Smp", "budgetMs", 4, 3.0]));
    set("wind/enabled", "false");
    set("smp/budgetMs", "2.5");
    assert_eq!(
        data.text(&own),
        "{\"smp\":{\"budgetMs\":2.5},\"wind\":{\n    \"enabled\": false\n  }}"
    );
    assert_eq!(data.text(&below), text, "an update replaces it");
    // A damaged one is left alone.
    data.write(&own, "{ \"smp\": ");
    assert!(
        data.list()["mods"][0]["damaged"]
            .as_str()
            .unwrap()
            .contains("userConfigs.json")
    );
    data.run("set", &[name, "wind/enabled", "true"])
        .unwrap_err();
    assert_eq!(data.text(&own), "{ \"smp\": ");
}

#[test]
fn a_mod_can_bring_ready_choices() {
    let data = Data::new("presets");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    let presets = || {
        let list = data.list();
        assert_eq!(list["problems"], json!([]));
        let mods = list["mods"].as_array().unwrap().iter();
        let mods = mods.map(|one| json!([one["name"], one["presets"]]));
        Value::Array(mods.collect())
    };
    let smp = "SKSE/Plugins/hdtSkinnedMeshConfigs";
    data.write(
        &format!("{smp}/configs.json"),
        r#"{ "smp": { "budgetMs": 3.0, "hair": true, "names": [] }, "wind": { "to": 9 } }"#,
    );
    // It leaves out one setting, has one that this version lacks, and one that is a text here.
    data.write(
        &format!("{smp}/configsPresets/Quality.json"),
        r#"{ "smp": { "budgetMs": 5.0, "hair": false, "old": 1 }, "wind": { "to": "far" } }"#,
    );
    data.write(&format!("{smp}/configsPresets/Odd.json"), "{ \"smp\": ");
    data.write(&format!("{smp}/configsPresets/Other.json"), r#"{ "a": 1 }"#);
    data.write(&format!("{smp}/configsPresets/Read me.txt"), "a");
    let quality = json!([{
        "title": "Quality", "values": [["smp/budgetMs", 5.0], ["smp/hair", false]]
    }]);
    let fsmp = json!(["hdtSkinnedMeshConfigs/userConfigs.json", quality]);
    assert_eq!(presets(), json!([fsmp]));

    // A switch is a number in the file, and a key is nothing that a mod chooses.
    data.write(
        "SKSE/Plugins/Lamp.ini",
        "; 0 = off, 1 = on\nGlow=0\niSize=1\n; DirectX scan code\nKey=30\n",
    );
    data.write(
        "SKSE/Plugins/Lamp presets/Bright.ini",
        "Glow=1\niSize=9\nKey=31\n",
    );
    // Nobody can say whose these are.
    data.write("SKSE/Plugins/Presets/Dark.ini", "Glow=1\niSize=1\n");
    let bright = json!([{ "title": "Bright", "values": [["Glow", true], ["iSize", 9]] }]);
    assert_eq!(presets(), json!([["Lamp.ini", bright], fsmp]));
}

#[test]
fn many_changes_go_at_once_and_a_refusal_stops_no_other() {
    let data = Data::new("many");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    let first = Data::new("many-first");
    for of in [&data, &first] {
        of.write(
            "SKSE/Plugins/Lamp.ini",
            "iSize=1\n; 0 = off, 1 = on\nGlow=0\n",
        );
        of.write("SKSE/Plugins/Rain.toml", "drops = 3\n");
    }
    first.write(
        "SKSE/Plugins/Rain.toml",
        "drops = 3\nwind = 4\nhail = false\n",
    );
    let list = data.0.join("changes.json");
    let change = |changes: Value, more: &[&str]| {
        fs::write(&list, changes.to_string()).unwrap();
        let args = [&[list.to_str().unwrap()], more].concat();
        let answer = data.run("change", &args)?;
        Ok::<Vec<Option<String>>, String>(serde_json::from_str(&answer).unwrap())
    };
    let changes = json!([
        ["Lamp.ini", "iSize", "7", false],
        ["Lamp.ini", "Glow", "maybe", false],
        ["Gone.ini", "iSize", "7", false],
        ["Rain.toml", "wind", "5", true],
        ["Rain.toml", "hail", "true", true],
        ["Lamp.ini", "Glow", "true", false],
    ]);
    let refused = change(changes, &[first.0.to_str().unwrap()]).unwrap();
    let is_done: Vec<_> = refused.iter().map(Option::is_none).collect();
    assert_eq!(
        is_done,
        [true, false, false, true, true, true],
        "{refused:?}"
    );
    let lamp = "iSize=7\n; 0 = off, 1 = on\nGlow=1\n";
    assert_eq!(data.text("SKSE/Plugins/Lamp.ini"), lamp);
    let rain = data.text("SKSE/Plugins/Rain.toml");
    assert_eq!(rain, "wind = 5\nhail = true\ndrops = 3\n");
    assert_eq!(change(json!([]), &[]).unwrap(), []);
    change(json!([["Lamp.ini"]]), &[]).unwrap_err();
}

#[test]
fn a_damaged_file_gets_the_one_of_its_mod() {
    let (data, first) = (Data::new("damaged"), Data::new("damaged-first"));
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    let below = "SKSE/Plugins/hdtSkinnedMeshConfigs/configs.json";
    let own = "SKSE/Plugins/hdtSkinnedMeshConfigs/userConfigs.json";
    for name in ["Lamp", "Rain", "Snow", "Oak"] {
        data.write(&format!("SKSE/Plugins/{name}.dll"), "");
    }
    for of in [&data, &first] {
        of.write("SKSE/Plugins/Lamp.json", r#"{ "on": true, "size": 3 }"#);
        of.write("SKSE/Plugins/Rain.ini", "[A]\nn=1\n");
        of.write("SKSE/Plugins/Snow.toml", "n = 1\n");
        of.write(below, r#"{ "smp": { "size": 3 } }"#);
        // This one is as its mod brought it.
        of.write("SKSE/Plugins/Oak.json", "{ odd");
    }
    let list = || {
        let text = data.run("list", &[first.0.to_str().unwrap()]).unwrap();
        serde_json::from_str::<Value>(&text).unwrap()
    };
    assert_eq!(list()["problems"], json!([]));
    let whole = data.text("SKSE/Plugins/Lamp.json");
    // Cut off, full of zeros after a power cut, and empty.
    data.write("SKSE/Plugins/Lamp.json", r#"{ "on": tr"#);
    data.write("SKSE/Plugins/Rain.ini", "\0".repeat(9));
    data.write("SKSE/Plugins/Snow.toml", "");
    data.write(own, "{ \"smp\": ");
    let all = list();
    assert_eq!(all["problems"], json!([]));
    let mods = all["mods"].as_array().unwrap();
    let names: Vec<_> = mods
        .iter()
        .map(|one| one["name"].as_str().unwrap())
        .collect();
    let own_name = "hdtSkinnedMeshConfigs/userConfigs.json";
    assert_eq!(names, ["Rain.ini", "Snow.toml", own_name, "Lamp.json"]);
    for one in mods {
        let why = one["damaged"].as_str().unwrap();
        assert!(why.contains(": "), "{why}");
        assert_eq!(one["pages"], json!([]));
    }
    assert!(
        mods[1]["damaged"]
            .as_str()
            .unwrap()
            .ends_with("Snow.toml: It is empty.")
    );
    // Nothing else can be done with it, and a file that is fine is never replaced.
    let first = first.0.to_str().unwrap();
    data.run("reset", &["Lamp.json", "size", first])
        .unwrap_err();
    data.run("set", &["Lamp.json", "", "1", first]).unwrap_err();
    for name in names {
        data.run("reset", &[name, "", first]).unwrap();
        data.run("reset", &[name, "", first]).unwrap_err();
    }
    assert_eq!(data.text("SKSE/Plugins/Lamp.json"), whole);
    assert_eq!(data.text("SKSE/Plugins/Lamp.json.damaged"), r#"{ "on": tr"#);
    assert_eq!(data.text("SKSE/Plugins/Rain.ini"), "[A]\nn=1\n");
    assert!(!data.0.join(own).exists());
    let all = list();
    assert!(
        all["mods"]
            .as_array()
            .unwrap()
            .iter()
            .all(|one| one["damaged"].is_null())
    );
    assert_eq!(all["mods"].as_array().unwrap().len(), 4);
}

#[test]
fn keys_with_names_and_those_below_a_title_are_keys() {
    let data = Data::new("named");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    for name in ["Lamp", "Rain", "Snow", "Oak"] {
        data.write(&format!("SKSE/Plugins/{name}.dll"), "");
    }
    let lamp = "[Hotkeys]\n; Lights it.\nsLight = RCtrl+N\nsAll=rctrl + rshift + Backspace\nsOne = Insert\n\
                fHoldTime = 2\nsNone =\n[Main]\nsText = Shift+F1\nsWord = Insert\n";
    data.write("SKSE/Plugins/Lamp.ini", lamp);
    data.write(
        "SKSE/Plugins/Rain.toml",
        "[Rain.Key]\nToggle = 211 # Opens it (default: 87 = F11)\nOther = \"Ctrl+R\"\n",
    );
    // Its remarks are below, as in some files.
    let oak = "[GamePad]\nOpen = 274\n; A button.\n\n[Main]\niBarColor = 0x9966FF\n; How it looks.\n\n\
               Event = Left\n; What it does. Options: Left, Right or Both. Can be empty.\n\n\
               Lamp = 1\n; Lamp=0 : dark\n; Lamp=1 (default) : light\n\n\
               MoveUp_scan_key_code = 0\n[EditorKeyBinds]\nTurn = 264\n";
    data.write("SKSE/Plugins/Oak.ini", oak);
    // Where its windows stood is nothing to set.
    let places = "[Window][Debug##Default]\nPos=60,60\nCollapsed=0\n\n[Docking][Data]\nSize=4\n";
    data.write("SKSE/Plugins/Snow_ImGui.ini", places);
    let all = data.list();
    let mods = all["mods"].as_array().unwrap();
    let names: Vec<_> = mods.iter().map(|one| &one["name"]).collect();
    assert_eq!(names, ["Lamp.ini", "Oak.ini", "Rain.toml"]);
    let of = |at: usize| {
        let settings = mods[at]["pages"][0]["settings"].as_array().unwrap().iter();
        let all = settings.map(|one| json!([one["kind"], one["value"], one["combo"]]));
        Value::Array(all.collect())
    };
    assert_eq!(
        of(0),
        json!([
            ["key", "157+49", true],
            ["key", "157+54+14", true],
            ["key", 210, true],
            ["number", 2, null],
            ["key", 0, true],
            ["key", "42+59", true],
            ["text", "Insert", null],
        ])
    );
    assert_eq!(of(2), json!([["key", 211, null], ["key", "29+19", true]]));
    assert_eq!(
        of(1),
        json!([
            ["number", 274, null],
            ["color", "#9966ff", null],
            ["text", "Left", null],
            ["number", 1, null],
            ["key", 0, null],
            ["key", 264, null],
        ])
    );
    let oaks = mods[1]["pages"][0]["settings"].as_array().unwrap();
    assert_eq!(oaks[0]["names"][9], json!([274, "LB"]));
    assert_eq!(oaks[1]["help"], "How it looks.");
    assert_eq!(oaks[2]["words"], json!(["Left", "Right", "Both"]));
    assert_eq!(oaks[3]["names"], json!([[0, "Dark"], [1, "Light"]]));
    for (name, id, value) in [
        ("Lamp.ini", "sLight:Hotkeys", "42+87"),
        ("Lamp.ini", "sAll:Hotkeys", "0"),
        ("Lamp.ini", "sNone:Hotkeys", "257"),
        ("Rain.toml", "Other:Rain.Key", "157+29+200"),
        ("Rain.toml", "Toggle:Rain.Key", "88"),
        ("Oak.ini", "Open:GamePad", "280"),
        ("Oak.ini", "iBarColor:Main", "#0a0b0c"),
    ] {
        data.run("set", &[name, id, value]).unwrap();
    }
    let new = lamp.replace("RCtrl+N", "Shift+F11");
    let new = new.replace("rctrl + rshift + Backspace", "");
    let new = new.replace("sNone =", "sNone =RightMouseButton");
    assert_eq!(data.text("SKSE/Plugins/Lamp.ini"), new);
    let new = oak.replace("274", "280").replace("9966FF", "0A0B0C");
    assert_eq!(data.text("SKSE/Plugins/Oak.ini"), new);
    let rain = data.text("SKSE/Plugins/Rain.toml");
    assert!(rain.contains("Toggle = 88 #"), "{rain}");
    assert!(rain.contains("\"RCtrl+Ctrl+Up\""), "{rain}");
}

#[test]
fn a_combination_can_come_back_after_a_single_key() {
    let (data, first) = (Data::new("back"), Data::new("back-first"));
    let folder = first.0.to_str().unwrap();
    let files = [
        ("Lamp.ini", "[Hotkeys]\nsLight = RCtrl+N\n"),
        ("Rain.ini", "[Keys]\nToggleKeys=0x2A+0x2F\nWord=2\n"),
        (
            "Snow.ini",
            "[Keys]\n; Windows VK codes, a combination\nDump Hotkey=17, 112\n",
        ),
    ];
    for (name, text) in files {
        data.write(&format!("SKSE/Plugins/{}", name.replace("ini", "dll")), "");
        data.write(&format!("SKSE/Plugins/{name}"), text);
        first.write(&format!("SKSE/Plugins/{name}"), text);
    }
    // No mod brought this one, but the key beside it says it.
    data.write("SKSE/Plugins/Oak.dll", "");
    let oak = "[Hotkeys]\nsOpen = RCtrl+N\nsClose = Ctrl+K\n";
    data.write("SKSE/Plugins/Oak.ini", oak);
    let set = |name: &str, id: &str, key: &str| data.run("set", &[name, id, key, folder]).unwrap();
    for (name, id, combination) in [
        ("Lamp.ini", "sLight:Hotkeys", "157+49"),
        ("Rain.ini", "ToggleKeys:Keys", "42+47"),
        ("Snow.ini", "Dump Hotkey:Keys", "29+59"),
        ("Oak.ini", "sClose:Hotkeys", "29+37"),
    ] {
        // The keys K, 5, 1 and -, and none.
        for single in ["37", "6", "2", "12", "0"] {
            set(name, id, single);
            let list: Value = serde_json::from_str(&data.run("list", &[folder]).unwrap()).unwrap();
            let mods = list["mods"].as_array().unwrap();
            let one = mods.iter().find(|one| one["name"] == name).unwrap();
            let all = one["pages"][0]["settings"].as_array().unwrap();
            let key = all.iter().find(|one| one["id"] == id).unwrap();
            let is = json!([key["kind"], key["combo"], key["value"].to_string()]);
            assert_eq!(is, json!(["key", true, single]), "{name}");
            set(name, id, combination);
        }
    }
    for (name, text) in files.into_iter().chain([("Oak.ini", oak)]) {
        assert_eq!(data.text(&format!("SKSE/Plugins/{name}")), text);
    }
}

#[test]
fn community_shaders_says_itself_what_it_starts_with() {
    let data = Data::new("shaders-first");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    data.write("SKSE/Plugins/CommunityShaders.dll", "");
    let all = r#"{ "Fog": { "enabled": 1, "Steps": 1 }, "Menu": { "ToggleKey": 35 } }"#;
    data.write("SKSE/Plugins/CommunityShaders/SettingsDefault.json", all);
    data.write(
        SHADERS,
        r#"{ "Fog": { "enabled": 0, "Steps": 1 }, "Menu": { "ToggleKey": 36 } }"#,
    );
    let shown = |first: &str| {
        let list: Value = serde_json::from_str(&data.run("list", &[first]).unwrap()).unwrap();
        let mods = list["mods"].as_array().unwrap();
        assert_eq!(mods.len(), 1);
        let pages = mods[0]["pages"].as_array().unwrap().iter();
        let all = pages.flat_map(|page| page["settings"].as_array().unwrap());
        let all = all.map(|one| json!([one["kind"], one["value"], one["default"]]));
        Value::Array(all.collect())
    };
    // What a mod brings counts before it.
    let first = Data::new("shaders-first-mod");
    let folder = first.0.to_str().unwrap();
    let mut wanted = json!([["toggle", false, true], ["number", 1, 1], ["key", 199, 207]]);
    assert_eq!(shown(folder), wanted);
    first.write(
        SHADERS,
        r#"{ "Fog": { "enabled": 0 }, "Menu": { "ToggleKey": 36 } }"#,
    );
    wanted[0][2] = json!(false);
    wanted[1][2] = Value::Null;
    wanted[2][2] = json!(199);
    assert_eq!(shown(folder), wanted);
    let name = "CommunityShaders/SettingsUser.json";
    data.run("set", &[name, "Fog/enabled", "true"]).unwrap();
    assert!(data.text(SHADERS).contains(r#""enabled": 1,"#));
}

#[test]
fn a_read_only_file_gets_the_value_and_stays_read_only() {
    let data = Data::new("read-only");
    data.write("SKSE/Plugins/Lamp.dll", "");
    data.write("SKSE/Plugins/Lamp.ini", "iSize=1\n");
    let file = data.0.join("SKSE/Plugins/Lamp.ini");
    let mut only = file.metadata().unwrap().permissions();
    only.set_readonly(true);
    fs::set_permissions(&file, only).unwrap();
    data.run("set", &["Lamp.ini", "iSize", "5"]).unwrap();
    assert_eq!(data.text("SKSE/Plugins/Lamp.ini"), "iSize=5\n");
    assert!(file.metadata().unwrap().permissions().readonly());
}

#[test]
fn a_thousand_files_take_a_moment() {
    let data = Data::new("thousand");
    for n in 0..1000 {
        data.write(&format!("SKSE/Plugins/Lamp{n}.dll"), "");
        data.write(&format!("SKSE/Plugins/Lamp{n}.ini"), "iSize=1\n");
    }
    let start = std::time::Instant::now();
    assert!(data.list()["mods"].as_array().unwrap().len() >= 1000);
    // It takes far less, but looking through the whole folder for each file took 14 seconds.
    assert!(start.elapsed().as_secs() < 7, "{:?}", start.elapsed());
}

#[test]
fn a_json_file_can_have_comments() {
    let data = Data::new("json-comments");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    data.write("SKSE/Plugins/Torch.dll", "");
    let file = "SKSE/Plugins/Torch.json";
    let text = "// All of the torch \u{1f525}\r\n{\r\n  /* old: \"glow\": 1, */\r\n  \
                // How far it burns\r\n  // Range: 1 - 20\r\n  \"reach\": 5, // in steps\r\n  \
                \"page\": \"http://a/*b*/\", \"on\": true /* or not */\r\n}\r\n// end";
    data.write(file, text);
    let shown = || {
        let list = data.list();
        assert_eq!(list["problems"], json!([]));
        let all = list["mods"][0]["pages"][0]["settings"].as_array().unwrap();
        let all = all.iter().map(|s| json!([s["id"], s["value"], s["help"]]));
        all.collect::<Vec<_>>()
    };
    let expected = [
        json!(["reach", 5, "How far it burns\nRange: 1 - 20\nin steps"]),
        json!(["page", "http://a/*b*/", ""]),
        json!(["on", true, ""]),
    ];
    assert_eq!(shown(), expected);
    let set = |id: &str, value: &str| data.run("set", &["Torch.json", id, value]);
    set("reach", "12").unwrap();
    set("page", "// \"x\"").unwrap();
    set("on", "false").unwrap();
    let new = text
        .replace(": 5,", ": 12,")
        .replace("http://a/*b*/", "// \\\"x\\\"")
        .replace(": true", ": false");
    assert_eq!(data.text(file), new);
    set("glow", "2").unwrap_err();
    // One that never ends hides the rest.
    data.write(file, "{ \"on\": true /* }");
    assert_eq!(data.list()["mods"], json!([]));
}

#[test]
fn keys_that_are_held_belong_to_the_key() {
    let data = Data::new("held");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    let write = |name: &str, text: &str| data.write(&format!("SKSE/Plugins/{name}"), text);
    write(
        "Beside.ini",
        "[UI]\nuOpenUIKey = 24\nuOpenUIKeyCtrl = 0\nuOpenUIKeyShift = 1\nuOpenUIKeyAlt = 0\nuOpenUIKeyDelay = 1\n\
         [OSD]\n; A DX scan code\n; ComboKey:\n; 0 - none\n; 1 - Left Shift\n; 2 - Right Control\n\
         ComboKey=1\nToggleKey=0xD2\n",
    );
    write(
        "One.ini",
        "[Keys]\n; DX scan codes\nMapKeys=0x2A+0x18\n; A single key or a combination separated by '+'. DX scan codes.\nToggleKeys=\n\
         ; Hotkey combination (VK codes): Ctrl=17, F12=123\nDump Hotkey=17, 16, 123\n\
         [Menu]\nMenuKey = F1\nPadKey = LB\n",
    );
    data.write(
        SHADERS,
        r#"{ "Menu": { "ToggleKey": 35, "EditorKey": [16, 35], "Keys": [1, 2] }, "Version": "2-2-2-0" }"#,
    );
    let shown = |at: usize| {
        let mods = data.list()["mods"].clone();
        let all = mods[at]["pages"][0]["settings"].as_array().unwrap().clone();
        let keys = all.into_iter().filter(|one| one["kind"] == "key");
        keys.map(|s| json!([s["title"], s["value"], s["combo"], s["with"]]))
            .collect::<Vec<_>>()
    };
    let none = Value::Null;
    // The file from the mod says what each of them was.
    let first = Data::new("held-first");
    first.write(
        "SKSE/Plugins/Beside.ini",
        "[UI]\nuOpenUIKey = 24\nuOpenUIKeyShift = 0\n",
    );
    let mods = data.run("list", &[first.0.to_str().unwrap()]).unwrap();
    let mods: Value = serde_json::from_str(&mods).unwrap();
    let shift = &mods["mods"][0]["pages"][0]["settings"][2];
    let all = ["kind", "value", "default"].map(|name| shift[name].clone());
    assert_eq!(json!(all), json!(["toggle", true, false]));
    assert_eq!(
        shown(0),
        [
            json!([
                "uOpenUIKey",
                24,
                none,
                [
                    ["uOpenUIKeyCtrl:UI", [[1, 29]]],
                    ["uOpenUIKeyShift:UI", [[1, 42]]],
                    ["uOpenUIKeyAlt:UI", [[1, 56]]]
                ]
            ]),
            json!([
                "ToggleKey",
                210,
                none,
                [["ComboKey:OSD", [[1, 42], [2, 157]]]]
            ]),
        ]
    );
    assert_eq!(
        shown(1),
        [
            json!(["MapKeys", "42+24", true, none]),
            json!(["ToggleKeys", 0, true, none]),
            json!(["Dump Hotkey", "29+42+88", true, none]),
            json!(["MenuKey", 59, none, none]),
        ]
    );
    assert_eq!(
        shown(2),
        [
            json!(["ToggleKey", 207, true, none]),
            json!(["EditorKey", "42+207", true, none]),
        ]
    );
    let set = |name: &str, id: &str, input: &str| data.run("set", &[name, id, input]);
    set("One.ini", "ToggleKeys:Keys", "42+47").unwrap();
    set("One.ini", "Dump Hotkey:Keys", "29+59").unwrap();
    set("One.ini", "MenuKey:Menu", "199").unwrap();
    set("One.ini", "MenuKey:Menu", "42+199").unwrap_err();
    // The key 1 stays a key, since the file of the mod has the name of one there.
    let first = Data::new("chords-first");
    first.write("SKSE/Plugins/One.ini", data.text("SKSE/Plugins/One.ini"));
    let first = first.0.to_str().unwrap();
    for key in ["2", "199"] {
        data.run("set", &["One.ini", "MenuKey:Menu", key, first])
            .unwrap();
    }
    let text = data.text("SKSE/Plugins/One.ini");
    for line in [
        "ToggleKeys=0x2A+0x2F\n",
        "Dump Hotkey=17, 112\n",
        "MenuKey = HOME\n",
    ] {
        assert!(text.contains(line), "{text}");
    }
    let shaders = "CommunityShaders/SettingsUser.json";
    set(shaders, "Menu/EditorKey", "59").unwrap();
    set(shaders, "Menu/ToggleKey", "29+42+59").unwrap();
    assert_eq!(
        data.text(SHADERS),
        r#"{ "Menu": { "ToggleKey": [17, 16, 112], "EditorKey": 112, "Keys": [1, 2] }, "Version": "2-2-2-0" }"#
    );
}

#[test]
fn words_of_an_explanation_are_a_choice_and_a_colour_can_be_clear() {
    let data = Data::new("words");
    let _ = fs::remove_dir_all(data.0.join("MCM"));
    data.write("SKSE/Plugins/One.dll", "");
    data.write(
        "SKSE/Plugins/One.ini",
        "; SinglePress, Hold, DoublePress, OFF\nMode = SINGLEPRESS\n; Use fast, slow or none.\nPace=slow\n\
         ; Level of the log\n;\n;   debug\n;   verbose\n;   error\n;\nLogLevel=debug\n\
         ; How it is drawn\n; auto - takes the best one, or none\n; flip  - faster\nSwap=auto\n\
         ; Beside bread, cheese and milk\nFood=cheese\n; Plain, Wood\nFrame=Iron\n\
         ; The first one, or another\nWho=first\nTintColor=#918A81AD\n\
         ; How much it says (all, some, off)\nTalk=some\n; A light (such as oil, wax)\nLight=wax\n\
         ; stop = ends it (at once)\n; wait = goes on later\n; Works at once.\nPause=stop\n\
         ; auto = like the game, en = English\nWords=en\n; Low (dark), High. See below.\nGlow=High\n",
    );
    let mods = data.list()["mods"].clone();
    let all = mods[0]["pages"][0]["settings"].as_array().unwrap().clone();
    let shown: Vec<_> = all
        .iter()
        .map(|s| json!([s["title"], s["words"]]))
        .collect();
    let none = Value::Null;
    assert_eq!(
        shown,
        [
            json!(["Mode", ["SinglePress", "Hold", "DoublePress", "OFF"]]),
            json!(["Pace", none]),
            json!(["LogLevel", ["debug", "verbose", "error"]]),
            json!(["Swap", ["auto", "flip"]]),
            json!(["Food", none]),
            json!(["Frame", none]),
            json!(["Who", none]),
            json!(["TintColor", none]),
            json!(["Talk", ["all", "some", "off"]]),
            json!(["Light", none]),
            json!(["Pause", ["stop", "wait"]]),
            json!(["Words", ["auto", "en"]]),
            json!(["Glow", ["Low", "High"]]),
        ]
    );
    assert_eq!(
        json!([all[7]["kind"], all[7]["value"]]),
        json!(["color", "#918a81ad"])
    );
    let set = |id: &str, input: &str| data.run("set", &["One.ini", id, input]);
    set("TintColor", "#0a0b0c40").unwrap();
    set("TintColor", "#0a0b0c").unwrap_err();
    // Another text is not refused.
    set("Mode", "Twice").unwrap();
    let text = data.text("SKSE/Plugins/One.ini");
    assert!(
        text.contains("Mode = Twice\n") && text.contains("TintColor=#0A0B0C40\n"),
        "{text}"
    );
}
