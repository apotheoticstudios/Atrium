//! Runs the program on menus of SkyUI that nobody has seen in the game yet, with made-up scripts.
#[path = "../../plugins/tests/made_up/mod.rs"]
mod made_up;

use made_up::{Made, archive, field, number};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

/// A compiled script from a short text. Each function starts with `function`, its state (`-` is
/// none), its name, its parameters and `|` with its variables, all with their type. Then comes one
/// step on each line.
struct Pex {
    texts: Vec<String>,
}

/// In the order of their numbers, with how many arguments they have. Nothing here uses the others.
#[rustfmt::skip]
const STEPS: [(&str, u8, usize); 18] = [
    ("add", 1, 3), ("mod", 9, 3), ("not", 10, 2), ("assign", 13, 2), ("cast", 14, 2),
    ("equal", 15, 3), ("jump", 20, 1), ("if", 21, 2), ("unless", 22, 2), ("call", 23, 3),
    ("parent", 24, 2), ("static", 25, 3), ("return", 26, 1), ("get", 28, 3), ("set", 29, 3),
    ("array", 30, 2), ("element", 32, 3), ("put", 33, 3),
];

impl Pex {
    /// `variables` and `properties` are lines such as `int number 5`.
    fn made(name: &str, parent: &str, variables: &str, properties: &str, code: &str) -> Vec<u8> {
        let mut pex = Self { texts: Vec::new() };
        let mut body = [&pex.text(name)[..], &[0; 4], &pex.text(parent), &[0; 8]].concat();
        let lines = |text: &str| {
            let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
            lines.map(words).collect::<Vec<_>>()
        };
        let own = lines(properties);
        let place = |name: &str| format!("::{name}_var");
        let autos = own
            .iter()
            .map(|it| vec![it[0].clone(), place(&it[1]), "none".into()]);
        let all: Vec<_> = autos.chain(lines(variables)).collect();
        body.extend(count(all.len()));
        for one in &all {
            body.extend([pex.text(&one[1]), pex.text(&one[0])].concat());
            body.extend([0; 4]);
            body.extend(pex.arg(&one[2]));
        }
        body.extend(count(own.len()));
        for one in &own {
            body.extend([pex.text(&one[1]), pex.text(&one[0])].concat());
            body.extend([0; 6]);
            body.push(7);
            body.extend(pex.text(&place(&one[1])));
        }
        let all = lines(code);
        let functions: Vec<_> = all.chunk_by(|_, next| next[0] != "function").collect();
        let mut states: Vec<_> = functions.iter().map(|it| it[0][1].clone()).collect();
        states.sort();
        states.dedup();
        body.extend(count(states.len()));
        for state in &states {
            body.extend(pex.text(state.trim_matches('-')));
            let own = functions.iter().filter(|it| it[0][1] == *state);
            body.extend(count(own.clone().count()));
            for function in own {
                let head = &function[0];
                body.extend(pex.text(&head[2]));
                body.extend([0; 9]);
                let mut parts = head[3..].splitn(2, |word| word == "|");
                for _ in 0..2 {
                    let typed = parts.next().unwrap_or_default();
                    body.extend(count(typed.len() / 2));
                    for one in typed.chunks(2) {
                        body.extend([pex.text(&one[1]), pex.text(&one[0])].concat());
                    }
                }
                body.extend(count(function.len() - 1));
                for step in &function[1..] {
                    let (_, op, fixed) = STEPS.iter().find(|(name, ..)| *name == step[0]).unwrap();
                    body.push(*op);
                    let (first, more) = step[1..].split_at(*fixed);
                    body.extend(first.iter().flat_map(|arg| pex.arg(arg)));
                    if (23..=25).contains(op) {
                        body.extend(pex.arg(&more.len().to_string()));
                    }
                    body.extend(more.iter().flat_map(|arg| pex.arg(arg)));
                }
            }
        }
        let mut file = vec![0xfa, 0x57, 0xc0, 0xde, 3, 2, 0, 1];
        file.extend([0; 8 + 6]);
        file.extend(count(pex.texts.len()));
        for text in &pex.texts {
            file.extend(count(text.len()));
            file.extend(text.as_bytes());
        }
        // Nothing for its author, no flags, and one script.
        file.extend([0, 0, 0, 0, 1]);
        [file, body].concat()
    }

    fn text(&mut self, text: &str) -> [u8; 2] {
        let known = self.texts.iter().position(|known| known == text);
        count(known.unwrap_or_else(|| {
            self.texts.push(text.into());
            self.texts.len() - 1
        }))
    }

    fn arg(&mut self, arg: &str) -> Vec<u8> {
        if let Some(text) = arg.strip_prefix('"') {
            return [&[2][..], &self.text(text)].concat();
        }
        if let Ok(number) = arg.parse::<i32>() {
            return [&[3][..], &number.to_be_bytes()].concat();
        }
        if let Ok(number) = arg.parse::<f32>() {
            return [&[4][..], &number.to_be_bytes()].concat();
        }
        match arg {
            "none" => vec![0],
            "true" => vec![5, 1],
            "false" => vec![5, 0],
            _ => [&[1][..], &self.text(arg)].concat(),
        }
    }
}

fn count(number: usize) -> [u8; 2] {
    u16::try_from(number).unwrap().to_be_bytes()
}

/// A text in quotes is one word, and keeps the first of them as a mark.
fn words(line: &str) -> Vec<String> {
    let parts = line.split('"').enumerate();
    let words = parts.flat_map(|(at, part)| match at % 2 {
        1 => vec![format!("\"{part}")],
        _ => part.split_whitespace().map(String::from).collect(),
    });
    words.collect()
}

/// Its name, its type and its value.
type Property<'a> = (&'a str, u8, Vec<u8>);
type Scripts<'a> = &'a [(&'a str, &'a [Property<'a>])];

/// The scripts of a quest, with the values that its plugin gives them.
fn scripts(all: Scripts) -> Vec<u8> {
    field("VMAD", &attached(all))
}

fn short(number: usize) -> [u8; 2] {
    u16::try_from(number).unwrap().to_le_bytes()
}

fn short_text(text: &str) -> Vec<u8> {
    [&short(text.len())[..], text.as_bytes()].concat()
}

fn attached(all: Scripts) -> Vec<u8> {
    let text = short_text;
    let mut data = [short(5), short(2), short(all.len())].concat();
    for (name, values) in all {
        data.extend([&text(name)[..], &[0], &short(values.len())].concat());
        for (property, kind, value) in *values {
            data.extend([&text(property)[..], &[*kind, 1], value].concat());
        }
    }
    data
}

/// An alias of a quest, as a value.
fn alias(quest: u32, id: u16) -> Vec<u8> {
    [&[0, 0][..], &id.to_le_bytes(), &quest.to_le_bytes()].concat()
}

/// An object, which is no alias of a quest.
fn form(id: u32) -> Vec<u8> {
    [&[0, 0, 0xff, 0xff][..], &id.to_le_bytes()].concat()
}

/// A Data folder that goes when the test ends.
struct Data(PathBuf);

impl Drop for Data {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const ENGINE: &str = "SKSE/Plugins/AtriumSettings.dll";
const WISHES: &str = "SKSE/Plugins/AtriumSettings.txt";

impl Data {
    /// `Lamp.esp` with the menu `LampMenu` and a script that keeps some of its settings.
    fn new(test: &str) -> Self {
        let data = Self(Path::new(env!("CARGO_TARGET_TMPDIR")).join(test));
        let _ = fs::remove_dir_all(&data.0);
        let values = [
            ("Oil", 1, form(0x801)),
            ("Main", 1, form(0x802)),
            ("Wick", 4, 1.5_f32.to_le_bytes().to_vec()),
        ];
        let plugin = Made::new(0, &[])
            .record("GLOB", 0x801, "LampOil", &[number("FLTV", 7.0)])
            .record("QUST", 0x802, "LampMain", &[scripts(&[("LampMain", &[])])])
            .record(
                "QUST",
                0x803,
                "LampQuest",
                &[scripts(&[("LampMenu", &values)])],
            );
        data.write("Lamp.esp", plugin.bytes());
        let main = Pex::made("LampMain", "Quest", "", "bool Loud", "");
        data.write("Scripts/LampMain.pex", main);
        data.write("Scripts/lampmenu.pex", menu());
        data
    }

    fn write(&self, file: &str, bytes: impl AsRef<[u8]>) {
        let file = self.0.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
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

    /// The page, the headline, the name, the kind, the place and the value of each line.
    fn short(&self) -> Value {
        let list = self.list();
        assert_eq!(list["problems"], json!([]));
        let mut all = Vec::new();
        for page in list["mods"][0]["pages"].as_array().unwrap() {
            for one in page["settings"].as_array().unwrap() {
                let names = [&page["title"], &one["group"], &one["title"], &one["kind"]];
                all.push(json!([names, one["place"], one["value"]]));
            }
        }
        all.into()
    }

    fn setting(&self, title: &str) -> Value {
        let list = self.list();
        let pages = list["mods"][0]["pages"].as_array().unwrap();
        let mut settings = pages
            .iter()
            .flat_map(|page| page["settings"].as_array().unwrap());
        settings.find(|one| one["title"] == title).unwrap().clone()
    }
}

/// Two pages with all that a menu can have.
fn menu() -> Vec<u8> {
    let variables = "
        bool burns true
        int style 0
        int stories 0
        int hotkey 38
        int oidBurns 0
        int oidOil 0
        int oidStyle 0
        int oidTales 0
        int oidGold 0
        int oidAsk 0
        string[] shapes none";
    let properties = "
        GlobalVariable Oil
        LampMain Main
        float Wick";
    let code = r#"
        function - OnConfigInit | string[] all
            assign ::ModName_var "Quiet Lamp"
            array all 2
            put all 0 "Light"
            put all 1 "More"
            assign ::Pages_var all
            array shapes 2
            put shapes 0 "Round"
            put shapes 1 "Square"
        function - Name int number | bool is string text
            equal is number 0
            unless is 3
            assign text "Dim"
            jump 2
            assign text "Bright"
            return text
        function - OnPageReset string page | bool is int none float oil string text
            equal is page "Light"
            unless is 22
            call SetCursorFillMode self none 1
            call AddHeaderOption self none "Flame" 0
            call AddToggleOption self oidBurns "Burns" burns 0
            call GetValue ::Oil_var oil
            call AddSliderOption self oidOil "Oil" oil "$Drops" 0
            call AddSliderOption self none "Wick" ::Wick_var "{1}" 0
            call Name self text style
            call AddTextOption self oidStyle "Style" text 0
            call AddMenuOptionST self none "SHAPE" "Shape" "Round" 0
            call AddHeaderOption self none "Not a choice" 0
            call AddTextOption self oidTales "Tales told" stories 0
            call AddTextOption self oidGold "Reset" "Dim" 0
            call AddTextOption self oidAsk "Remove" "Now" 0
            call AddToggleOption self none "Uninstall" false 0
            call IsRunning ::Main_var is
            unless is 5
            call AddColorOption self none "Glow" 16744448 0
            call AddInputOption self none "Name" "Old" 0
            call AddToggleOption self none "Hidden" false 2
            jump 1
            return none
            equal is page "More"
            unless is 6
            unless burns 5
            call AddKeyMapOption self none "Hotkey" hotkey 4
            get Loud ::Main_var is
            call AddToggleOption self none "Loud" is 0
            jump 1
        function - OnOptionHighlight int option | bool is int none
            equal is option oidBurns
            unless is 2
            call SetInfoText self none "Whether it burns"
        function - OnOptionSliderOpen int option | bool is int none
            equal is option oidOil
            unless is 5
            call SetSliderDialogStartValue self none 7.0
            call SetSliderDialogDefaultValue self none 5.0
            call SetSliderDialogRange self none 0.0 10.0
            call SetSliderDialogInterval self none 0.5
        function - OnOptionSelect int option | bool is int none string text
            equal is option oidStyle
            unless is 7
            add style style 1
            mod style style 2
            call Name self text style
            call SetTextOptionValue self none option text false
            jump 13
            jump 12
            equal is option oidTales
            unless is 4
            add stories stories 1
            call SetTextOptionValue self none option stories false
            jump 7
            equal is option oidGold
            unless is 2
            jump 4
            equal is option oidAsk
            unless is 2
            call ShowMessage self is "Really?" true "Yes" "No"
            jump 1
        function SHAPE OnMenuOpenST | int none
            call SetMenuDialogOptions self none shapes
            call SetMenuDialogDefaultIndex self none 1
        function SHAPE OnHighlightST | int none
            call SetInfoText self none "What it looks like"
    "#;
    Pex::made("LampMenu", "SKI_ConfigBase", variables, properties, code)
}

#[test]
fn a_menu_is_there_before_the_game_has_shown_it() {
    let data = Data::new("unseen");
    let of = |place: &str| {
        let row = |page: &str, group: &str, name: &str, kind: &str, value: Value| {
            let place = if kind == "shown" { "game" } else { place };
            json!([[page, group, name, kind], place, value])
        };
        json!([
            row("Light", "Flame", "Burns", "toggle", json!(true)),
            row("Light", "Flame", "Oil", "slider", json!(7.0)),
            // It does not say between which numbers.
            json!([["Light", "Flame", "Wick", "slider"], "game", 1.5]),
            row("Light", "Flame", "Style", "list", json!("Dim")),
            row("Light", "Flame", "Shape", "list", json!("Round")),
            // Each press shows another number, one is a button by its name, and one asks something.
            row("Light", "Not a choice", "Tales told", "shown", json!("0")),
            row("Light", "Not a choice", "Reset", "shown", json!("Dim")),
            row("Light", "Not a choice", "Remove", "shown", json!("Now")),
            row("Light", "Not a choice", "Uninstall", "shown", json!("")),
            // Only the game knows whether these are there, and never the one that is hidden.
            row("Light", "Not a choice", "Glow", "color", json!("#ff8000")),
            row("Light", "Not a choice", "Name", "text", json!("Old")),
            row("More", "", "Hotkey", "key", json!(38)),
            row("More", "", "Loud", "toggle", json!(false)),
        ])
    };
    // Without our part in the game, nothing can change them.
    assert_eq!(data.short(), of("game"));
    let list = data.list();
    assert_eq!(list.get("saves"), None);
    let menu = &list["mods"][0];
    assert_eq!(
        [&menu["name"], &menu["title"], &menu["unseen"]],
        [&json!("lampmenu"), &json!("Quiet Lamp"), &json!(true)]
    );
    assert_eq!(
        data.setting("Burns")["why"],
        "The mod keeps it in the save, not in a file."
    );

    data.write(ENGINE, "1");
    assert_eq!(data.short(), of("save"));
    assert_eq!(data.setting("Burns")["help"], "Whether it burns");
    let oil = data.setting("Oil");
    assert_eq!([&oil["min"], &oil["max"], &oil["step"]], [0.0, 10.0, 0.5]);
    let texts = "\u{feff}$Drops\t{0} drops\r\n".encode_utf16();
    let texts: Vec<_> = texts.flat_map(u16::to_le_bytes).collect();
    data.write("Interface/Translations/Lamp_english.txt", texts);
    assert_eq!(data.setting("Oil")["format"], "{0} drops");
    // The menu only lets this one go without a key.
    assert_eq!(data.setting("Hotkey")["clears"], true);
    assert_eq!(data.setting("Burns").get("clears"), None);
    let shape = data.setting("Shape");
    assert_eq!(
        [&shape["options"], &shape["help"]],
        [&json!(["Round", "Square"]), &json!("What it looks like")]
    );
    assert_eq!(data.setting("Style")["options"], json!(["Dim", "Bright"]));
}

#[test]
fn what_nobody_has_seen_yet_can_be_set() {
    let data = Data::new("unseen-set");
    let set = |id: &str, value: &str| data.run("set", &["LampMenu", id, value]);
    let refused = set("Light\tFlame\tOil", "3").unwrap_err();
    assert!(refused.contains("only be changed in the game"), "{refused}");
    data.write(ENGINE, "1");
    set("Light\tFlame\tOil", "3").unwrap();
    set("Light\tFlame\tStyle", "Bright").unwrap();
    set("More\t\tHotkey", "20").unwrap();
    assert!(set("Light\tFlame\tOil", "11").is_err());
    assert!(set("Light\tFlame\tStyle", "Loud").is_err());
    assert!(set("Light\tNot a choice\tReset", "Bright").is_err());
    assert_eq!(
        data.text(WISHES),
        "Atrium wishes 1\n\
         set\tlampmenu\tLight\tFlame\tOil\tslider\t3\t7.0\n\
         set\tlampmenu\tLight\tFlame\tStyle\tturn\tBright\tDim\n\
         set\tlampmenu\tMore\t\tHotkey\tkey\t20\t38\n"
    );
    assert_eq!(data.setting("Style")["value"], "Bright");

    // After the game has seen it, that counts. It can have a name in other letters.
    let seen = "Atrium menus 1\nmenu\tLampMenu\tLamp.esp\tQuiet Lamp\t\npage\tlight\ngroup\tFLAME\n\
                shown\tstyle\tBright\t\nslider\tOil\t3\t\t5\t0\t20\t0.5\nshown\tTales told\t4\t\n";
    data.write("SKSE/Plugins/AtriumSettings.menus.txt", seen);
    let menu = &data.list()["mods"][0];
    assert_eq!(menu.get("unseen"), None);
    let style = data.setting("style");
    assert_eq!(
        [
            &style["kind"],
            &style["value"],
            &style["default"],
            &style["kept"]
        ],
        [
            &json!("list"),
            &json!("Bright"),
            &json!("Dim"),
            &json!(true)
        ]
    );
    assert_eq!(data.setting("Oil")["max"], 20.0);
    assert_eq!(data.setting("Tales told")["kind"], "shown");
    data.run("set", &["LampMenu", "light\tFLAME\tstyle", "Dim"])
        .unwrap();
    let wishes = data.text(WISHES);
    assert!(
        wishes.contains("style\tturn\tDim\tDim\n") && !wishes.contains("Bright"),
        "{wishes}"
    );

    // It did not answer in the game.
    let silent = "Atrium menus 1\nmenu\tLampMenu\tLamp.esp\tQuiet Lamp\t\nfailed\t\t\t\tsilent\n";
    data.write("SKSE/Plugins/AtriumSettings.menus.txt", silent);
    assert_eq!(data.list()["mods"][0]["silent"], true);
    assert_eq!(data.setting("Oil")["value"], 3.0);
}

#[test]
fn a_script_is_found_in_an_archive_and_a_wrong_one_does_no_harm() {
    let data = Data::new("unseen-packed");
    let loose = data.0.join("Scripts/lampmenu.pex");
    let good = fs::read(&loose).unwrap();
    // Whatever is wrong with it, there is no menu, and no error.
    for end in [0, 1, 40, good.len() / 2, good.len() - 1] {
        fs::write(&loose, &good[..end]).unwrap();
        assert_eq!(data.list()["mods"], json!([]), "{end}");
    }
    fs::remove_file(&loose).unwrap();
    assert_eq!(data.list()["mods"], json!([]));
    let files = [("lampmenu.pex", 0, &good[..])];
    data.write("Lamp.bsa", archive(105, 0x3, &[("scripts", &files)]));
    assert_eq!(data.list()["mods"][0]["title"], "Quiet Lamp");

    // One that never ends, and one that calls itself.
    let endless = r#"
        function - OnConfigInit | int none
            jump 0
        function - OnPageReset string page | int none
            call AddToggleOption self none "Burns" true 0
            call OnPageReset self none page
    "#;
    data.write(
        "Scripts/lampmenu.pex",
        Pex::made("LampMenu", "SKI_ConfigBase", "", "", endless),
    );
    assert_eq!(data.list()["mods"][0]["title"], "lampmenu");
    // MCM Helper has its settings in files.
    let helper = Pex::made("LampMenu", "MCM_ConfigBase", "", "", endless);
    data.write("Scripts/lampmenu.pex", helper);
    data.write(
        "Scripts/MCM_ConfigBase.pex",
        Pex::made("MCM_ConfigBase", "SKI_ConfigBase", "", "", ""),
    );
    assert_eq!(data.list()["mods"], json!([]));
}

#[test]
fn a_menu_asks_the_scripts_on_the_aliases_of_its_quest() {
    let data = Data::new("unseen-alias");
    // What a stage does stands between the scripts of the quest and those of its aliases.
    let stage = [
        &[0; 9][..],
        &short_text("LampStages"),
        &short_text("Fragment_0"),
    ]
    .concat();
    let own = [
        ("Keeper", 1, alias(0x803, 7)),
        ("Early", 1, form(0x804)),
        ("Late", 1, form(0x805)),
    ];
    let all = [
        &attached(&[("LampMenu", &own)])[..],
        &[&[2][..], &short(1), &short_text("LampStages"), &stage].concat(),
        &short(1),
        &alias(0x803, 7),
        &attached(&[("LampKeeper", &[("Wick", 4, 1.5_f32.to_le_bytes().to_vec())])]),
    ];
    let quest = [
        field("VMAD", &all.concat()),
        field("ALST", &3_u32.to_le_bytes()),
        field("ALID", b"Nobody\0"),
        field("ALST", &7_u32.to_le_bytes()),
        field("ALID", b"Player\0"),
    ];
    // Whether it starts with the game.
    let other = |flags| {
        let fields = scripts(&[("LampKeeper", &[])]);
        [fields, field("DNAM", &[flags, 0])]
    };
    let plugin = Made::new(0, &[])
        .record("QUST", 0x803, "LampQuest", &quest)
        .record("QUST", 0x804, "LampEarly", &other(1))
        .record("QUST", 0x805, "LampLate", &other(0));
    data.write("Lamp.esp", plugin.bytes());
    let keeper = r#"
        function - OnInit
            assign ::Ready_var true
    "#;
    let properties = "
        float Wick
        bool Ready";
    data.write(
        "Scripts/LampKeeper.pex",
        Pex::made("LampKeeper", "ReferenceAlias", "", properties, keeper),
    );
    let code = r#"
        function - OnPageReset string page | int none float value bool is Alias one LampKeeper keeper
            call GetAliasByName self one "player"
            cast keeper one
            get Ready keeper is
            if is 2
            jump -2
            get Wick keeper value
            call AddSliderOption self none "By name" value "{1}" 0
            call GetNthAlias self one 1
            cast keeper one
            get Wick keeper value
            call AddSliderOption self none "By place" value "{1}" 0
            call GetAlias self one 7
            cast keeper one
            get Wick keeper value
            call AddSliderOption self none "By number" value "{1}" 0
            get Wick ::Keeper_var value
            call AddSliderOption self none "As a value" value "{1}" 0
            call GetAlias self one 3
            cast keeper one
            get Wick keeper value
            call AddSliderOption self none "Without a script" value "{1}" 0
            get Ready ::Early_var is
            call AddToggleOption self none "Early" is 0
            get Ready ::Late_var is
            call AddToggleOption self none "Late" is 0
    "#;
    let properties = "
        LampKeeper Keeper
        LampKeeper Early
        LampKeeper Late";
    let menu = Pex::made("LampMenu", "SKI_ConfigBase", "", properties, code);
    data.write("Scripts/lampmenu.pex", menu);

    let short = data.short();
    let lines = short.as_array().unwrap().iter();
    let lines: Vec<_> = lines.map(|line| json!([line[0][2], line[2]])).collect();
    let wanted = json!([
        ["By name", 1.5],
        ["By place", 1.5],
        ["By number", 1.5],
        ["As a value", 1.5],
        ["Without a script", 0.0],
        ["Early", true],
        ["Late", false],
    ]);
    assert_eq!(json!(lines), wanted);
}

#[test]
fn a_line_without_a_name_has_the_one_of_the_line_that_it_belongs_to() {
    let data = Data::new("unseen-names");
    let code = r#"
        function - OnPageReset string page | int none
            call AddHeaderOption self none "Lamp" 0
            call AddHeaderOption self none "Post" 0
            call AddToggleOption self none "Burns" true 0
            call AddInputOption self none "" "Oil" 0
            call SetCursorPosition self none 4
            call AddToggleOption self none "Smokes" true 0
            call AddToggleOption self none "Leans" true 0
            call AddSliderOption self none "" 1.0 "{0}" 0
            call AddTextOption self none "" "Clean it" 0
            call SetCursorFillMode self none 2
            call SetCursorPosition self none 8
            call AddToggleOption self none "Hums" true 0
            call AddSliderOption self none "" 2.0 "{0}" 0
    "#;
    let menu = Pex::made("LampMenu", "SKI_ConfigBase", "", "", code);
    data.write("Scripts/lampmenu.pex", menu);
    let short = data.short();
    let lines = short.as_array().unwrap().iter();
    let lines: Vec<_> = lines
        .map(|line| json!([line[0][1], line[0][2], line[2]]))
        .collect();
    let wanted = json!([
        ["Lamp", "Burns", true],
        ["Lamp", "Smokes", true],
        // It begins a row, so it belongs to nothing.
        ["Lamp", "", 1.0],
        ["Lamp", "Hums", true],
        ["Lamp", "Hums", 2.0],
        ["Post", "Burns", "Oil"],
        ["Post", "Leans", true],
        ["Post", "Clean it", ""],
    ]);
    assert_eq!(json!(lines), wanted);
}

#[test]
fn the_menus_are_only_read_again_after_a_change() {
    let data = Data::new("unseen-once");
    let first = data.0.join("first");
    fs::create_dir_all(&first).unwrap();
    let first = first.to_str().unwrap();
    let list = || data.run("list", &[first]).unwrap();
    let new = data.run("list", &[]).unwrap();
    // The second time, it is from the file. Another name in there shows that.
    assert_eq!([list(), list()], [new.clone(), new.clone()]);
    let kept = "first/atrium-menus.json";
    data.write(kept, data.text(kept).replace("Quiet Lamp", "Kept Lamp"));
    assert_eq!(list(), new.replace("Quiet Lamp", "Kept Lamp"));

    let code = fs::read(data.0.join("Scripts/LampMain.pex")).unwrap();
    data.write("Scripts/Other.pex", code);
    assert_eq!(list(), new);
    // Half a file is as good as none.
    let text = data.text(kept);
    data.write(kept, &text[..text.len() / 2]);
    assert_eq!(list(), new);
}

#[test]
fn a_line_is_there_once_even_if_its_headline_is_not_always_there() {
    let data = Data::new("unseen-headline");
    let code = r#"
        function - OnPageReset string page | bool is string text int none
            call IsRunning ::Main_var is
            unless is 2
            call AddHeaderOption self none "Lamp" 0
            call AddToggleOption self oidBurns "Burns" true 0
            call GetName ::Main_var text
            call AddTextOption self none "Called" text 0
        function - OnOptionHighlight int option | bool is int none
            equal is option oidBurns
            unless is 2
            call SetInfoText self none "Whether it burns"
    "#;
    let menu = Pex::made(
        "LampMenu",
        "SKI_ConfigBase",
        "int oidBurns 0",
        "LampMain Main",
        code,
    );
    data.write("Scripts/lampmenu.pex", menu);
    let short = data.short();
    let lines = short.as_array().unwrap().iter();
    let lines: Vec<_> = lines.map(|line| json!([line[0][2], line[2]])).collect();
    // The name of the lamp is only known in the game, and nothing says that both are one line.
    let called = json!(["Called", null]);
    assert_eq!(json!(lines), json!([["Burns", true], called, called]));
}
