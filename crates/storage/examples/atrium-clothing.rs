// Test-only stand-in for the program with the rules for clothing. Each active plugin is a mod with
// fine clothes. A rule is about the two people of its group. The first gets clothes, and the second
// is a follower. Whoever never changes keeps the own ones. The sliders are about both groups.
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
    // What the user says, which the rules have too.
    let tags = args.iter().position(|arg| arg == "--tags").map(|at| {
        let file = args.drain(at..at + 2).next_back().unwrap();
        serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
    });
    let tags: Value = tags.unwrap_or_default();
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
            let one = |number, name: &str, what| json!({ "id": format!("0x81{number}~{name}"), "name": what });
            let own = |name: &&str| {
                json!({
                    "name": name, "game": false, "worn": 0, "outfits": 0, "left_out": 1,
                    "clothes": { "fine": [one(0, name, "Gown"), one(1, name, "Suit")] },
                    "unsorted": { "nothing in its name says what it is": [one(2, name, "Thing")] }
                })
            };
            let main = |id, name| json!({ "id": id, "name": name });
            let mains = [
                main("light", "Light armor"),
                main("robes", "Robes"),
                main("fine", "Fine clothes"),
                main("simple", "Simple clothes"),
                json!({ "id": "hats", "name": "Hats and hoods", "top": true }),
            ];
            let styles = [
                json!({ "id": "elven", "name": "Elven", "of": ["light"], "for": "Only for cooks" }),
            ];
            let group = |name| json!({ "name": name, "npcs": 2 });
            let npcs: Vec<_> = ["Guards", "Farmers"]
                .iter()
                .flat_map(|group| people(group))
                .map(|mut one| {
                    let (work, standing) = is(&one["id"], &tags);
                    // Nobody is told that somebody is like most others.
                    let all = [work, standing, "nord".to_owned()];
                    one["tags"] = all.into_iter().filter(|tag| tag != "common").collect();
                    one
                })
                .collect();
            json!({
                "everyone": [rule("Guards"), rule("Farmers")],
                "types": { "mains": mains, "styles": styles, "tags": names() },
                "groups": [group("Guards"), group("Farmers")],
                "mods": active.iter().map(own).collect::<Vec<_>>(),
                "npcs": npcs,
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
            // This file counts instead of the mesh in Data.
            let new = over.get(&*format!("{id}_1.nif"));
            let is_new = new.is_some_and(|file| fs::read_to_string(file).unwrap() == "3BA=Other");
            if is_new || sex == "men" && active.iter().any(|name| id.ends_with(name)) {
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
        "names" => {
            let gown = json!({ "name": "Gown", "people": 1 });
            let mesh = |name: &&str| (format!("meshes\\{}", name.to_lowercase()), gown.clone());
            active.iter().map(mesh).collect()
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
            let (work, standing) = is(&json!(id), &tags);
            let tag = |id, why| json!({ "id": id, "why": why });
            json!([{
                "id": id, "name": "First", "editor_id": "", "day": day, "night": [], "pieces": [],
                "tags": {
                    "work": [tag(work, "wears \"Rags\"")],
                    "standing": tag(standing, "has no sign of anything else"),
                    "origin": tag("nord".into(), "has the race \"NordRace\"")
                },
                "all_tags": names()
            }])
        }
        _ => exit(1),
    };
    println!("{answer}");
}

fn write(active: &[&str], list: &str, output: &Path) -> Value {
    let rules: Value = serde_json::from_slice(&fs::read(list).unwrap()).unwrap();
    let mut each = rules["rules"].as_array().unwrap().iter();
    if let Some(rule) = each.find(|rule| rule["chance"] == 0) {
        eprintln!("{list}: The rule {} has no chance.", rule["name"]);
        exit(1);
    }
    let nobody = |name: &&&str| rules["clothes"].get(**name).is_some_and(Value::is_null);
    let mods: Vec<_> = active.iter().filter(|name| !nobody(name)).collect();
    let (mut npcs, mut not) = (Vec::new(), Vec::new());
    let mut all = rules["rules"].as_array().unwrap().clone();
    let general = &rules["general"];
    let shares = ["women", "men"].map(|who| &general[who]);
    let some = |one: &Value| one.as_object().is_some_and(|all| !all.is_empty());
    if general["others"] == true || shares.into_iter().any(some) {
        for group in ["Guards", "Farmers"] {
            let has = |rule: &Value| rule["who"]["groups"][0] == group;
            let keeps = general["keeps"].as_array();
            if !all.iter().any(has) && !keeps.is_some_and(|all| all.contains(&json!(group))) {
                all.push(json!({ "name": "General", "who": { "groups": [group] }, "mods": ["*"], "kinds": [] }));
            }
        }
    }
    for rule in &all {
        // All of one tag are in one group here.
        let group = match rule["who"]["tags"][0].as_str() {
            Some("cook") => "Farmers",
            _ => rule["who"]["groups"][0].as_str().unwrap(),
        };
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
        for mut one in self::people(group) {
            one["rule"] = rule["name"].clone();
            one["what"] = json!("outfit");
            let never = people["never"].as_array().unwrap().contains(&one["id"]);
            let is_second = one["name"].as_str().unwrap().starts_with("Second");
            if never || (is_second && people["followers"] != true) {
                let why = ["They can follow you.", "You chose it."][usize::from(never)];
                one["why"] = json!(why);
                not.push(one);
            } else if !mods.is_empty() {
                let piece = format!("0x801~{}", mods[0]);
                one["gets"] = json!({ "id": "0x800", "name": gets.join(", "), "pieces": [piece] });
                one["or"] =
                    json!([{ "id": format!("0x802~{}", mods[mods.len() - 1]), "name": "Robe" }]);
                one["keeps"] = json!([{ "id": format!("0x803~{group}.esp"), "name": "Shield" }]);
                npcs.push(one);
            }
        }
    }
    fs::create_dir_all(output).unwrap();
    for name in ["!Atrium clothing_DISTR.ini", "~Atrium clothing_DISTR.ini"] {
        fs::write(output.join(name), json!(npcs).to_string()).unwrap();
    }
    if rules["sold"] == true {
        let folder = output.join("SKSE/Plugins/SkyPatcher/container");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("Atrium clothing.ini"), format!("{mods:?}")).unwrap();
    }
    // Skyrim does not start if this one needs a mod that is gone.
    fs::write(output.join(OWN), plugin(&mods)).unwrap();
    let none = mods.is_empty().then_some("There is no mod with clothes.");
    let gown = |name| json!({ "id": format!("0x804~{name}"), "name": "Gown", "men": false, "women": true });
    let bare = mods.iter().filter(|_| rules["covered"] == true).map(gown);
    let bare: Vec<_> = bare.collect();
    let picked = json!({ "Bandits": 1 });
    let look = mods
        .first()
        .map(|name| json!({ "id": format!("0x801~{name}"), "name": "Gown", "place": "body" }));
    let counts = |who: &Value| {
        let types = who.as_object().into_iter().flatten();
        let types: HashMap<_, _> = types.map(|(kind, _)| (kind, 1)).collect();
        json!({ "people": 2, "all": 2, "types": types, "others": 1 })
    };
    let [women, men] = shares.map(counts);
    let named = |rule: &Value| rule["mods"][0].as_str().map(str::to_string);
    let gone = all.iter().filter_map(|rule| Some((named(rule)?, rule)));
    let gone = gone.filter(|(name, _)| name != "*" && !active.contains(&&**name));
    let gone = gone.map(|(name, rule)| json!({ "needs": [name], "rules": [rule["name"]] }));
    let mut plan = json!({
        "problems": Vec::from_iter(none), "gone": Vec::from_iter(gone), "npcs": npcs, "not": not, "as_picked": picked, "bare": bare,
        "looks": { "0x800": Vec::from_iter(look) }, "left_out": 1
    });
    if rules["sold"] == true {
        plan["shops"] = json!(3);
    }
    if general.is_object() {
        plan["general"] = json!({ "women": women, "men": men });
    }
    plan
}

/// The two of a group.
fn people(group: &str) -> [Value; 2] {
    let id = |name: &str| format!("0x{name}~{group}.esp");
    [("First", "Second"), ("Second", "First")].map(|(name, other)| {
        json!({
            "id": id(name), "other_records": [id(other)],
            "name": format!("{name} of the {group}"), "group": group, "wears": "Rags"
        })
    })
}

/// The work and the standing of somebody.
fn is(id: &Value, tags: &Value) -> (String, String) {
    let id = id.as_str().unwrap();
    let work = if id.contains("Guards") {
        "guard"
    } else {
        "cook"
    };
    let said = |what: &str, found: &str| tags[id][what].as_str().unwrap_or(found).to_owned();
    (said("work", work), said("standing", "common"))
}

fn names() -> Value {
    json!({
        "work": [["cook", "Cooks"], ["smith", "Smiths"], ["guard", "Guards"]],
        "standing": [["rich", "Rich people"], ["common", "Common people"]],
        "origin": [["nord", "Nords"]], "fights": [], "age": [], "being": [], "role": [], "place": []
    })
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
