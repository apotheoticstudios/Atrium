// Test-only stand-in for the program that builds outfits. Each `.osp` file names a mesh, and a build
// writes the preset and the first letters of that name into it. Only BodySlide can build those with a
// name that begins with "Odd". Files with other names in the same folder make it hang or refuse, or
// are the list of what has no set.
use serde_json::json;
use std::{env, fs, io, path::Path, process::exit};

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let (data, output) = (Path::new(&args[1]), Path::new(&args[2]));
    let after = |option: &str| {
        args.iter()
            .position(|arg| arg == option)
            .map(|at| &args[at + 1])
    };
    if let ["shape", .., mesh, file] = &*args.iter().map(String::as_str).collect::<Vec<_>>() {
        // It cannot tell how one with this name will look.
        if !mesh.contains("strange") {
            fs::write(file, after("--preset").unwrap()).unwrap();
        }
        return;
    }
    if args[0].starts_with("figure") {
        let list = fs::read_to_string(args.last().unwrap()).unwrap();
        let figure = |line: &str| match (&*args[0], line.replace('\t', " ")) {
            (_, name) if name.ends_with("Gone") => json!({}),
            ("figure", name) => json!({ "model": [name, "", ""] }),
            (_, name) => json!({ "picture": name }),
        };
        println!(
            "{}",
            list.lines().map(figure).collect::<serde_json::Value>()
        );
        return;
    }
    let alone = args.iter().any(|arg| arg == "--alone");
    let program = after("--bodyslide").is_some_and(|file| Path::new(file).is_file());
    assert!(args[0] == "plan" || alone != program);
    let sets = data.join("CalienteTools/BodySlide/SliderSets");
    let refuse = sets.join("refuse");
    if refuse.exists() {
        eprintln!("There is a file {}.", refuse.display());
        exit(1);
    }
    let mut names: Vec<_> = fs::read_dir(&sets)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    names.retain(|file| file.extension().is_some_and(|end| end == "osp"));
    names.sort();
    let meshes = names.iter().filter_map(|file| {
        let mesh = fs::read_to_string(file).unwrap();
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        (!mesh.is_empty()).then_some((mesh, name))
    });
    let preset = after("--preset").map_or("Mine", |answer| answer.trim_start_matches("3BA="));
    let meshes: Vec<_> = meshes
        .map(|(mesh, name)| (mesh, format!("{preset}: {name}")))
        .collect();
    let record = output.join("Atrium build.txt");
    let wanted = format!("{meshes:?}");
    let mut rest = 0;
    if args[0] == "build" {
        if sets.join("hang").exists() {
            fs::write(output.join("Atrium progress.txt"), "1 2").unwrap();
            fs::write(sets.join("begun"), "").unwrap();
            io::copy(&mut io::stdin(), &mut io::sink()).unwrap();
            fs::write(sets.join("ended"), "").unwrap();
            exit(1);
        }
        let _ = fs::remove_dir_all(output.join("meshes"));
        let mut built = meshes.clone();
        built.retain(|(_, text)| !alone || !text.contains(": Odd"));
        rest = meshes.len() - built.len();
        for (mesh, text) in &built {
            let mesh = output.join(mesh);
            fs::create_dir_all(mesh.parent().unwrap()).unwrap();
            fs::write(mesh, text).unwrap();
        }
        fs::write(&record, format!("{built:?}")).unwrap();
    }
    let same = fs::read_to_string(&record).unwrap_or_default() == wanted;
    let build = json!({
        "body": "3BA", "preset": preset, "presets": ["Mine", "Other"], "sets": meshes.len(),
        "automatic": { "name": "Mine", "why": "Last used in BodySlide" }, "from": {},
        "sizes": { "Mine": -4, "Other": 12 },
        "changed": if same { 0 } else if rest > 0 { rest } else { meshes.len() }
    });
    let without = fs::read_to_string(sets.join("without")).ok();
    let without = without.map(|list| list.lines().map(str::to_owned).collect::<Vec<_>>());
    let beneath = fs::read_to_string(after("--beneath").unwrap()).unwrap();
    let given = after("--answers").map(|file| fs::read_to_string(file).unwrap());
    let given = given.unwrap_or_default();
    let left = given
        .lines()
        .filter_map(|line| line.strip_prefix("leave\t"));
    let left: Vec<_> = left
        .map(|mesh| json!({ "mesh": mesh, "sets": [], "mod": null, "bare": false, "part": "body" }))
        .collect();
    let answer = json!({
        "needed": !same, "installed": [["3BA"], []], "automatic": [null, null],
        "builds": [build], "choices": [], "types": { "physics": 0, "skimpy": 0, "heels": 0 }, "fsmp": false, "pieces": [], "failed": [], "causes": [], "guessed": [], "without": [], "withoutGame": ["3BA"], "left": left, "unknownBodies": [], "noFiles": without,
        "children": [], "twice": [], "unreadable": [], "bodySlide": rest,
        // For the tests of the library.
        "beneath": beneath,
        "answers given": given,
        "mods given": fs::read_to_string(after("--mods").unwrap()).unwrap(),
        "plugins given": fs::read_to_string(after("--plugins").unwrap()).unwrap(),
        "answers": args[3..].iter().filter(|arg| {
            let own = ["--json", "--beneath", "--mods", "--plugins", "--answers", "--until-closed", "--bodyslide", "--alone"];
            let files = ["--beneath", "--mods", "--plugins", "--answers", "--bodyslide"].map(after);
            !own.contains(&arg.as_str()) && !files.contains(&Some(*arg))
        }).collect::<Vec<_>>(),
    });
    println!("{answer}");
}
