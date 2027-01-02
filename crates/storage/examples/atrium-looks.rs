// Test-only stand-in for the program with the rules for looks. Each active plugin brings a skin
// with its name, and there is one shape. A rule is about the two people of its group.
// Both are left alone if one of them never changes, since the second is the first in a battle.
// A file `refuse` in Data makes it refuse. The files in the list behind `--over` count as deployed.
// Each mod in the list behind `--skins` is a skin too, and the files that are not in Data need a new
// place in the game. A tattoo in a texture is for whom the mod in the list behind `--mods` is.
use serde_json::{json, Value};
use std::{collections::HashMap, env, fs, path::Path, process::exit};

const GROUPS: [&str; 2] = ["Guards", "Farmers"];

fn main() {
    let mut args: Vec<_> = env::args().skip(1).collect();
    if args[0].starts_with("figure") {
        return figures(&args);
    }
    if args[0] == "picture" {
        return pictures(&args);
    }
    if args[0] == "played" {
        let people = fs::read_to_string(&args[1]).unwrap().lines().count();
        let none: [&str; 0] = [];
        let answer = json!({ "people": people, "such_as": none, "problems": none, "notes": none });
        return println!("{answer}");
    }
    let mut list = |what: &str| {
        let at = args.iter().position(|arg| arg == what).unwrap();
        let list: Vec<_> = args.drain(at..at + 2).collect();
        fs::read_to_string(&list[1]).unwrap()
    };
    let (over, mods, of_files) = (list("--over"), list("--skins"), list("--mods"));
    let mods: Vec<[&str; 3]> = mods
        .lines()
        .map(|line| Vec::from_iter(line.split('\t')).try_into().unwrap())
        .collect();
    let over = over.lines().map(|line| line.split_once('\t').unwrap());
    let over: HashMap<_, _> = over.collect();
    let data = Path::new(&args[1]);
    let place = |name: &str| over.get(name).map_or(data.join(name), |place| place.into());
    let refuse = data.join("refuse");
    if refuse.exists() {
        eprintln!("There is a file {}.", refuse.display());
        exit(1);
    }
    let list = fs::read_to_string(&args[2]).unwrap();
    let active = list.lines().filter_map(|line| line.strip_prefix('*'));
    let active = active.filter(|name| place(name).is_file());
    let mut skins: Vec<_> = active.map(|name| name.split_once('.').unwrap().0).collect();
    for [name, ..] in &mods {
        if !skins.contains(name) {
            skins.push(name);
        }
    }
    match &*args[0] {
        "choices" => {
            let skin = |name: &&str| {
                let mut skin = json!({ "name": name, "sexes": ["female"], "fits": true, "kind": "light",
                    "by": ["its colour"] });
                match mods.iter().any(|[of, ..]| of == name) {
                    true => skin["mod"] = json!(name),
                    false => skin["file"] = json!(format!("{name}.esp")),
                }
                skin
            };
            let group = |name| json!({ "name": name, "npcs": 2, "women": 1, "men": 1 });
            let mut paints = vec![
                json!({ "name": "Leaf", "places": ["hands"], "file": "Not there.esp",
                "sexes": ["female"], "fits": true, "texture": "textures\\leaf.dds",
                "kind": "tattoos/hands/plants", "by": ["its name"] }),
            ];
            paints.extend(of_files.lines().filter_map(inked));
            let answer = json!({
                "groups": GROUPS.map(group),
                "presets": [
                    { "name": "Slim", "sex": "female", "fits": true, "size": -12, "file": "Fair.ESP",
                        "kind": "slim/slender", "by": ["its name"], "tags": ["small"] },
                    { "name": "Old", "sex": "male", "fits": false, "kind": "other" },
                    { "name": "Zeroed", "sex": "female", "fits": true, "kind": "other",
                        "out": "is only for tests" }
                ],
                "skins": skins.iter().map(skin).collect::<Vec<_>>(),
                "paints": paints,
                "no_paints": "Not in this game",
                "kinds": kinds()
            });
            println!("{answer}");
        }
        "write" if args[5] == "--json" => {
            let rules: Value = serde_json::from_slice(&fs::read(&args[3]).unwrap()).unwrap();
            let mut all = rules["rules"].as_array().unwrap().iter();
            if let Some(rule) = all.find(|rule| rule["chance"] == 0) {
                eprintln!("{}: The rule {} has no chance.", args[3], rule["name"]);
                exit(1);
            }
            let mut plan = write(data, &skins, &rules, Path::new(&args[4]));
            let used = plan["npcs"].to_string();
            let mut files = Vec::new();
            for [name, path, from] in &mods {
                if used.contains(name) && !from.is_empty() {
                    let to = format!("textures\\atrium looks\\{name}\\{}", path.replace('/', "-"));
                    files.push(json!({ "to": to, "from": from }));
                }
            }
            plan["files"] = json!(files);
            println!("{plan}");
            // As the real one does it if something is not right.
            exit(if plan["problems"] == json!([]) { 0 } else { 2 });
        }
        "why" if args[5] == "--json" => {
            let rules = serde_json::from_slice(&fs::read(&args[3]).unwrap()).unwrap();
            let output = Path::new(&args[3]).with_extension("made");
            let plan = write(data, &skins, &rules, &output);
            let mut npcs = plan["npcs"].as_array().unwrap().iter();
            let Some(one) = npcs.find(|one| one["id"] == args[4]) else {
                eprintln!("No person who is surely an adult has the name {}.", args[4]);
                exit(1);
            };
            println!("{}", json!([one]));
        }
        _ => exit(1),
    }
}

/// A texture of a tattoo, for whom its mod says.
fn inked(line: &str) -> Option<Value> {
    let (file, of_mod) = line.split_once('\t')?;
    let (_, name) = file.split_once("/ink/")?;
    Some(
        json!({ "name": name.strip_suffix(".dds")?, "places": ["body"], "file": file,
        "sexes": [if of_mod.contains("HIMBO") { "male" } else { "female" }], "sexes_by": "its mod",
        "fits": true, "kind": "tattoos/body", "by": ["its place in RaceMenu"] }),
    )
}

/// Only a few of them.
fn kinds() -> Value {
    json!({
        "presets": ["slim", "slim/slender", "curvy", "other"],
        "skins": ["light", "dark", "other"],
        "paints": ["tattoos", "tattoos/hands", "tattoos/hands/plants", "tattoos/body", "nails"],
        "names": {
            "slim": "Slim", "slender": "Slender", "curvy": "Curvy", "other": "Other", "light": "Light",
            "dark": "Dark", "tattoos": "Tattoos", "hands": "Hands", "plants": "Flowers and plants",
            "body": "Body", "nails": "Nails", "small": "Small"
        },
        "made_for": ["Orcs", "Guards"],
        "tags": {
            "work": [["cook", "Cooks"], ["smith", "Smiths"], ["guard", "Guards"]],
            "standing": [["rich", "Rich people"], ["common", "Common people"]],
            "origin": [["nord", "Nords"]], "fights": [], "age": [], "being": [], "role": [], "place": []
        }
    })
}

fn write(data: &Path, skins: &[&str], rules: &Value, output: &Path) -> Value {
    let all = |list: &Value, known: &[&str]| -> Option<String> {
        let names = list.as_array()?.iter().map(|name| name.as_str().unwrap());
        let names = names.flat_map(|name| match name {
            "*" | "*women" | "*women/slim" | "*/tattoos/plants" => known.to_vec(),
            "*men" => vec![],
            name => vec![name],
        });
        let names: Vec<_> = names.collect();
        (!names.is_empty()).then(|| names.join(", "))
    };
    let (mut counts, mut npcs) = (Vec::new(), Vec::new());
    let rules_of_user = rules["rules"].as_array().unwrap();
    for group in GROUPS {
        // Farmers are cooks here.
        let work = if group == "Guards" { "guard" } else { "cook" };
        let rule = rules_of_user
            .iter()
            .find(|r| r["name"] == group || r["who"]["tags"][0] == work);
        let everybody = rules["everybody"] == true;
        let [shape, skin, paint] = match rule {
            Some(rule) => [
                all(&rule["presets"], &["Slim"]),
                all(&rule["skins"], skins),
                all(&rule["paints"], &["Leaf"]),
            ],
            None if everybody => [Some("Slim".into()), all(&json!(["*"]), skins), None],
            None => [None, None, None],
        };
        let n = |look: &Option<String>| if look.is_some() { 2 } else { 0 };
        if rule.is_some() {
            counts.push(json!({
                "name": rule.map(|rule| &rule["name"]), "shapes": n(&shape), "skins": n(&skin), "paints": n(&paint)
            }));
        }
        let by = if rule.is_some() || everybody {
            "by a rule"
        } else {
            "no rule that fits has one"
        };
        let ids = ["First", "Second"].map(|name| format!("0x{name}~{group}.esp"));
        for (at, name) in ["First", "Second"].into_iter().enumerate() {
            let never = rules["people"]["never"].as_array().unwrap();
            let gets = !never.contains(&json!(ids[at]));
            let by = if gets { by } else { "you chose it" };
            let said = &rules["people"]["tags"][&ids[at]];
            let is = |what: &str, found: &str| said[what].as_str().unwrap_or(found).to_owned();
            let all = [
                is("work", work),
                is("standing", "common"),
                "nord".to_owned(),
            ];
            let tags: Vec<_> = all.into_iter().filter(|tag| tag != "common").collect();
            npcs.push(json!({
                "id": ids[at], "other_records": [ids[1 - at]],
                "name": format!("{name} of the {group}"), "group": group, "woman": at == 0,
                "tags": tags,
                "shape": shape.as_ref().filter(|_| gets), "shape_by": by,
                "example": shape.as_ref().filter(|_| gets), "is_rolled": gets,
                "skin": skin.as_ref().filter(|_| gets), "skin_by": by,
                "paints": Vec::from_iter(paint.as_ref().filter(|_| gets))
            }));
        }
    }
    let plugins = output.join("SKSE/Plugins");
    fs::create_dir_all(&plugins).unwrap();
    fs::write(plugins.join("AtriumLooks.txt"), json!(npcs).to_string()).unwrap();
    let ready = data.join("SKSE/Plugins/skee64.dll").exists();
    let needs = Vec::from_iter((!ready).then_some("RaceMenu, which Atrium looks needs"));
    let problem = |need| json!({ "title": "Not there, so nobody gets it", "lines": [need] });
    json!({
        "rules": counts, "left_out": 1, "notes": [], "needs": needs,
        "problems": needs.iter().map(problem).collect::<Vec<_>>(), "npcs": npcs
    })
}

/// The names of the shape and its file instead of what it looks like, and the weight if there is one.
fn figures(args: &[String]) {
    let shapes: Vec<Value> = serde_json::from_slice(&fs::read(&args[2]).unwrap()).unwrap();
    let figure = |shape: &Value| match (&*args[0], shape["name"].as_str().unwrap()) {
        (_, "Gone") => json!({}),
        ("figure", name) => json!({ "model": [name, "", ""] }),
        (_, name) => {
            let weight = shape["weight"].as_u64().map(|weight| format!(" {weight}"));
            let file = shape["file"].as_str().unwrap();
            json!({ "picture": format!("{name} {file}{}", weight.unwrap_or_default()) })
        }
    };
    println!("{}", shapes.iter().map(figure).collect::<Value>());
}

/// Writes the number of the texture instead of a picture.
fn pictures(args: &[String]) {
    let [_, data, list, output, over, _] = args else {
        panic!("{args:?}")
    };
    assert!(over == "--over" && Path::new(data).is_dir());
    fs::create_dir_all(output).unwrap();
    let list = fs::read_to_string(list).unwrap();
    let picture = |(at, texture): (usize, &str)| {
        if texture.contains("gone") {
            return json!({ "texture": texture, "why": "is not there" });
        }
        let file = format!("tattoo {at}.png");
        fs::write(Path::new(output).join(&file), at.to_string()).unwrap();
        json!({ "texture": texture, "file": file })
    };
    let all: Value = list.lines().enumerate().map(picture).collect();
    println!("{all}");
}
