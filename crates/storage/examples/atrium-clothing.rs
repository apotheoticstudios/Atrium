// Test-only stand-in for the program with the rules for clothing. Each active plugin is a mod with
// fine clothes. A rule is about the two people of its group. The first gets clothes, and the second
// is a follower. Whoever never changes keeps the own ones.
// A file `refuse` in Data makes it refuse. The files in the list behind `--over` count as deployed.
use serde_json::{json, Value};
use std::{collections::HashMap, env, fs, path::Path, process::exit};

const OWN: &str = "Atrium clothing.esp";

fn main() {
    let mut args: Vec<_> = env::args().skip(1).collect();
    if args[0] == "played" {
        let people = fs::read_to_string(&args[1]).unwrap().lines().count();
        let none: [&str; 0] = [];
        let answer = json!({ "people": people, "such_as": none, "problems": none, "notes": none });
        return println!("{answer}");
    }
    let mut file = |what| {
        let at = args.iter().position(|arg| arg == what).unwrap();
        args.drain(at..at + 2).next_back().unwrap()
    };
    let (over, colours) = (file("--over"), file("--colours"));
    let over = fs::read_to_string(over).unwrap();
    let over = over.lines().map(|line| line.split_once('\t').unwrap());
    let over: HashMap<_, _> = over.collect();
    let data = Path::new(&args[1]);
    let refuse = data.join("refuse");
    if refuse.exists() {
        eprintln!("There is a file {}.", refuse.display());
        exit(1);
    }
    let list = fs::read_to_string(&args[2]).unwrap();
    let active = list.lines().filter_map(|line| line.strip_prefix('*'));
    let place = |name: &str| over.get(name).map_or(data.join(name), |place| place.into());
    let active = active.filter(|name| *name != OWN && place(name).exists());
    let active: Vec<_> = active.collect();
    let answer = match &*args[0] {
        "choices" => {
            let rule = |group| json!({ "name": group, "who": { "groups": [group] }, "mods": ["*"], "kinds": [] });
            let own = |name| {
                json!({
                    "name": name, "game": false, "worn": 0, "kinds": { "fine": 2 },
                    "unsure": { "its name says fine and simple": 1 }, "outfits": 0
                })
            };
            let group = |name| json!({ "name": name, "npcs": 2 });
            json!({
                "everyone": [rule("Guards"), rule("Farmers")],
                "groups": [group("Guards"), group("Farmers")],
                "mods": active.iter().map(own).collect::<Vec<_>>(),
                "pieces": ["Only a page that does not exist needs these"]
            })
        }
        "picture" => {
            let list = fs::read_to_string(args[3].strip_prefix('@').unwrap()).unwrap();
            let output = Path::new(&args[4]);
            fs::create_dir_all(output).unwrap();
            let picture = |(at, id): (usize, &str)| {
                if !active.iter().any(|name| id.ends_with(name)) {
                    return json!({ "id": id, "why": "is not there" });
                }
                let file = format!("{at}.png");
                fs::write(output.join(&file), at.to_string()).unwrap();
                json!({ "id": id, "men": file, "why": "Not for women" })
            };
            list.lines().enumerate().map(picture).collect()
        }
        "model" => {
            let (sex, id) = (&args[3], &args[4]);
            if sex == "men" && active.iter().any(|name| id.ends_with(name)) {
                // One triangle.
                let points = "AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAAAAAAIA/";
                json!({ "textures": [], "shapes": [{
                    "points": points, "normals": "", "places": "", "triangles": "AAABAAIA",
                    "texture": null, "hole": null
                }] })
            } else {
                json!({ "why": "is not there" })
            }
        }
        "write" => {
            fs::create_dir_all(Path::new(&colours).parent().unwrap()).unwrap();
            fs::write(colours, "{}").unwrap();
            write(&active, &args[3], Path::new(&args[4]))
        }
        "why" => {
            let id = adult(&args[3]);
            // Its own file counts like those of other mods.
            let own = "~Atrium clothing_DISTR.ini";
            let ours = place(own).is_file().then(|| {
                json!({
                    "gives": { "id": "0x800", "name": active.join(", ") },
                    "place": format!("{own}, line 1"), "sure": false, "chance": 49.0
                })
            });
            let rags = json!({
                "gives": { "id": "0x801", "name": "Rags" }, "place": "the NPC itself", "sure": true
            });
            let mut day = Vec::from_iter(ours);
            day.push(rags);
            json!([{ "id": id, "name": "First", "editor_id": "", "day": day, "night": [], "pieces": [] }])
        }
        _ => exit(1),
    };
    println!("{answer}");
}

fn write(active: &[&str], rules: &str, output: &Path) -> Value {
    let rules: Value = serde_json::from_slice(&fs::read(rules).unwrap()).unwrap();
    let nobody = |name: &&&str| rules["clothes"].get(**name).is_some_and(Value::is_null);
    let mods: Vec<_> = active.iter().filter(|name| !nobody(name)).collect();
    let (mut npcs, mut not) = (Vec::new(), Vec::new());
    for rule in rules["rules"].as_array().unwrap() {
        let group = rule["who"]["groups"][0].as_str().unwrap();
        let named = |name: &&&&str| rule["mods"] == json!(["*"]) || rule["mods"] == json!([name]);
        let mut gets: Vec<_> = mods.iter().filter(named).map(|name| **name).collect();
        gets.extend(
            rule["kinds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|k| k.as_str().unwrap()),
        );
        let people = &rules["people"];
        let id = |name: &str| format!("0x{name}~{group}.esp");
        for (name, other) in [("First", "Second"), ("Second", "First")] {
            let mut one = json!({
                "id": id(name), "other_records": [id(other)],
                "name": format!("{name} of the {group}"), "rule": group, "group": group
            });
            let never = people["never"].as_array().unwrap().contains(&one["id"]);
            if never || (name == "Second" && people["followers"] != true) {
                let why = ["They can follow you.", "You chose it."][usize::from(never)];
                one["why"] = json!(why);
                not.push(one);
            } else if !mods.is_empty() {
                let piece = format!("0x801~{}", mods[0]);
                one["gets"] = json!({ "id": "0x800", "name": gets.join(", "), "pieces": [piece] });
                one["or"] = json!([{ "id": format!("0x802~{}", mods[0]), "name": "Robe" }]);
                one["keeps"] = json!([{ "id": format!("0x803~{group}.esp"), "name": "Shield" }]);
                npcs.push(one);
            }
        }
    }
    fs::create_dir_all(output).unwrap();
    for name in ["!Atrium clothing_DISTR.ini", "~Atrium clothing_DISTR.ini"] {
        fs::write(output.join(name), json!(npcs).to_string()).unwrap();
    }
    // Skyrim does not start if this one needs a mod that is gone.
    fs::write(output.join(OWN), plugin(&mods)).unwrap();
    let none = mods.is_empty().then_some("There is no mod with clothes.");
    let gown = |name| json!({ "id": format!("0x804~{name}"), "name": "Gown", "men": false, "women": true });
    let bare = mods.iter().filter(|_| rules["covered"] == true).map(gown);
    let bare: Vec<_> = bare.collect();
    let picked = json!({ "Bandits": 1 });
    json!({ "problems": Vec::from_iter(none), "npcs": npcs, "not": not, "as_picked": picked, "bare": bare, "left_out": 1 })
}

/// The real one looks at the race.
fn adult(id: &str) -> &str {
    if id.contains("Child") {
        eprintln!("Nobody who is surely an adult has the name {id}.");
        exit(1);
    }
    id
}

/// A light plugin with nothing but the names of those that it needs.
fn plugin(needs: &[&&str]) -> Vec<u8> {
    let field = |kind: &[u8], value: &[u8]| {
        let length = u16::try_from(value.len()).unwrap().to_le_bytes();
        [kind, &length, value].concat()
    };
    let mut fields = field(b"HEDR", &[0; 12]);
    for name in needs {
        fields.extend(field(b"MAST", format!("{name}\0").as_bytes()));
        fields.extend(field(b"DATA", &[0; 8]));
    }
    let mut bytes = b"TES4".to_vec();
    for number in [fields.len() as u32, 0x200, 0, 0, 44] {
        bytes.extend(number.to_le_bytes());
    }
    bytes.extend(fields);
    bytes
}
