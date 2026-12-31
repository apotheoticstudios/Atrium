// Test-only stand-in for the program that reads and writes the settings of mods. It knows files
// with lines such as `bOn=1`, and is odd, slow or stubborn where a test wants that.
use serde_json::json;
use std::{env, fs, path::Path, thread, time::Duration};

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let (what, data) = (args[0], Path::new(args[1]));
    // The part that runs in the game, and what is set in every save.
    let part = data.join("SKSE/Plugins/InGame.dll");
    let saves = data.join("SKSE/Plugins/AtriumSettings.txt");
    if what == "make" {
        fs::create_dir_all(part.parent().unwrap()).unwrap();
        fs::write(part, "code").unwrap();
        return fs::write(saves, "").unwrap();
    }
    if ["keep", "take", "forget"].contains(&what) {
        let text = format!("{}{what} {}\n", read(&saves).unwrap(), args[2..].join(" "));
        return fs::write(saves, text).unwrap();
    }
    if what == "list" {
        let mut problems = Vec::new();
        let mut mods = |folder, place| mods(&data.join(folder), place, &mut problems);
        let mut all = mods("MCM/Settings", "file");
        for one in &mut all {
            let theirs = brought(args.get(2), one["name"].as_str().unwrap());
            for setting in one["pages"][0]["settings"].as_array_mut().unwrap() {
                if let Some((_, value)) = theirs.iter().find(|(key, _)| setting["id"] == *key) {
                    setting["default"] = json!(value);
                }
            }
        }
        let mut plugins = mods("SKSE/Plugins", "plugin");
        for one in &mut plugins {
            for (key, value) in brought(args.get(2), one["name"].as_str().unwrap()) {
                let settings = one["pages"][0]["settings"].as_array_mut().unwrap();
                match settings.iter_mut().find(|setting| setting["id"] == *key) {
                    Some(setting) => setting["default"] = json!(value),
                    None => {
                        let mut new = setting(&key, &value, "plugin");
                        (new["default"], new["missing"]) = (json!(value), json!(true));
                        settings.push(new);
                    }
                }
            }
        }
        all.extend(plugins);
        // A test can give whole mods too, such as one with settings in a save.
        let whole = read(&data.join("MCM/Config/mods.json")).unwrap_or("[]".into());
        all.extend(serde_json::from_str::<Vec<serde_json::Value>>(&whole).unwrap());
        let game = json!([{ "title": "Sneak", "key": 29 }]);
        let engine = if part.exists() { "on" } else { "ready" };
        let saves = json!({
            "engine": engine, "lacks": [], "on": true, "take": false, "seen": false, "others": [],
            "text": read(&saves).unwrap_or_default(),
        });
        return println!(
            "{}",
            json!({ "mods": all, "game": game, "problems": problems, "saves": saves })
        );
    }
    let list = fs::read(args[2]).unwrap();
    let all: Vec<(String, String, Option<String>, bool)> = serde_json::from_slice(&list).unwrap();
    let refused = all.iter().map(|(name, id, value, is_missing)| {
        let first = args.get(3).filter(|_| *is_missing || value.is_none());
        set(data, first, name, id, value.as_deref()).err()
    });
    println!("{}", json!(refused.collect::<Vec<_>>()));
}

fn set(
    data: &Path,
    first: Option<&&str>,
    name: &str,
    id: &str,
    value: Option<&str>,
) -> Result<(), String> {
    let theirs = brought(first, name);
    let of_mod = theirs.iter().find(|(key, _)| key == id);
    let value = value.unwrap_or(of_mod.map_or("1", |(_, value)| value));
    if value == "refuse" {
        return Err("Not this value.".into());
    }
    let file = match name.ends_with(".ini") || name.ends_with(".json") {
        true => data.join("SKSE/Plugins").join(name),
        false => data.join("MCM/Settings").join(format!("{name}.ini")),
    };
    let mut text = read(&file)?;
    for (key, value) in &theirs {
        if !text
            .lines()
            .any(|line| line.starts_with(&format!("{key}=")))
        {
            text += &format!("\n{key}={value}");
        }
    }
    let lines = text.lines().map(|line| match line.split_once('=') {
        Some((key, _)) if key == id => format!("{key}={value}"),
        _ => line.to_owned(),
    });
    fs::write(&file, lines.collect::<Vec<_>>().join("\n")).unwrap();
    Ok(())
}

fn read(file: &Path) -> Result<String, String> {
    fs::read_to_string(file).map_err(|_| format!("{}: It is not UTF-8.", file.display()))
}
/// What the mod has in the file with this name.
fn brought(first: Option<&&str>, name: &str) -> Vec<(String, String)> {
    let Some(first) = first else {
        return Vec::new();
    };
    let first = Path::new(first);
    let file = match name.ends_with(".ini") || name.ends_with(".json") {
        true => first.join("SKSE/Plugins").join(name.to_lowercase()),
        false => first.join("MCM/Settings").join(format!("{name}.ini")),
    };
    let text = read(&file).unwrap_or_default();
    let lines = text.lines().filter_map(|line| line.split_once('='));
    lines
        .map(|(key, value)| (key.into(), value.into()))
        .collect()
}
fn setting(key: &str, value: &str, place: &str) -> serde_json::Value {
    json!({
        "id": key, "group": "", "title": key, "help": "", "place": place,
        "kind": "text", "value": value, "default": (place == "file").then_some("1"),
    })
}
fn mods(folder: &Path, place: &str, problems: &mut Vec<String>) -> Vec<serde_json::Value> {
    let files = fs::read_dir(folder).into_iter().flatten();
    let mut files: Vec<_> = files.map(|entry| entry.unwrap().path()).collect();
    files.retain(|file| file.extension().is_some_and(|end| end == "ini"));
    files.sort();
    let menu = place == "file";
    let mods = files.iter().filter_map(|file| {
        let text = read(file).map_err(|problem| problems.push(problem)).ok()?;
        let settings: Vec<_> = text
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| {
                match key {
                    "hang" => thread::sleep(Duration::from_secs(60)),
                    "odd" => println!("odd"),
                    _ => (),
                }
                setting(key, value, place)
            })
            .collect();
        let title = file.file_stem().unwrap().to_string_lossy();
        let name = file.file_name().unwrap().to_string_lossy();
        let name = if menu { &title } else { &name };
        let pages = json!([{ "title": "", "settings": settings }]);
        Some(json!({ "name": name, "title": title, "pages": pages }))
    });
    mods.collect()
}
