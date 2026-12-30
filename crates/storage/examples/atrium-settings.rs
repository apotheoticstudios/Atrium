// Test-only stand-in for the program that reads and writes the settings of mods. It knows files
// with lines such as `bOn=1`, and is odd, slow or stubborn where a test wants that.
use serde_json::json;
use std::{env, fs, path::Path, process::exit, thread, time::Duration};

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let (what, data) = (args[0], Path::new(args[1]));
    if what == "list" {
        let mut problems = Vec::new();
        let mut mods = |folder, place| mods(&data.join(folder), place, &mut problems);
        let mut all = mods("MCM/Settings", "file");
        all.extend(mods("SKSE/Plugins", "plugin"));
        return println!("{}", json!({ "mods": all, "problems": problems }));
    }
    let (name, id) = (args[2], args[3]);
    let value = args.get(4).copied().unwrap_or("1");
    if value == "refuse" {
        eprintln!("Not this value.");
        exit(1);
    }
    let file = match name.ends_with(".ini") {
        true => data.join("SKSE/Plugins").join(name),
        false => data.join("MCM/Settings").join(format!("{name}.ini")),
    };
    let text = read(&file).unwrap_or_else(|problem| {
        eprintln!("{problem}");
        exit(1);
    });
    let lines = text.lines().map(|line| match line.split_once('=') {
        Some((key, _)) if key == id => format!("{key}={value}"),
        _ => line.to_owned(),
    });
    fs::write(&file, lines.collect::<Vec<_>>().join("\n")).unwrap();
}

fn read(file: &Path) -> Result<String, String> {
    fs::read_to_string(file).map_err(|_| format!("{}: It is not UTF-8.", file.display()))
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
                json!({
                    "id": key, "group": "", "title": key, "help": "", "place": place,
                    "kind": "text", "value": value, "default": menu.then_some("1"),
                })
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
