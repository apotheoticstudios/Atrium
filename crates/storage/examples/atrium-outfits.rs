// Test-only stand-in for the program that builds outfits. Each `.osp` file names a mesh, and a build
// writes the preset and the first letters of that name into it. Files with other names in the same
// folder make it hang or refuse, or are the list of what has no set.
use serde_json::{json, Value};
use std::{env, fs, io, path::Path, process::exit};

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let (data, output) = (Path::new(&args[1]), Path::new(&args[2]));
    let after = |option: &str| {
        args.iter()
            .position(|arg| arg == option)
            .map(|at| &args[at + 1])
    };
    assert!(args[0] == "plan" || Path::new(after("--bodyslide").unwrap()).is_file());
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
    let preset = after("--preset").map(|answer| answer.trim_start_matches("3BA="));
    let meshes: Vec<_> = meshes
        .map(|(mesh, name)| (mesh, format!("{}: {name}", preset.map_or("", |name| name))))
        .collect();
    let record = output.join("Atrium build.txt");
    let wanted = format!("{meshes:?}");
    if args[0] == "build" && preset.is_some() {
        if sets.join("hang").exists() {
            fs::write(output.join("Atrium progress.txt"), "1 2").unwrap();
            fs::write(sets.join("begun"), "").unwrap();
            io::copy(&mut io::stdin(), &mut io::sink()).unwrap();
            fs::write(sets.join("ended"), "").unwrap();
            exit(1);
        }
        let _ = fs::remove_dir_all(output.join("meshes"));
        for (mesh, text) in &meshes {
            let mesh = output.join(mesh);
            fs::create_dir_all(mesh.parent().unwrap()).unwrap();
            fs::write(mesh, text).unwrap();
        }
        fs::write(&record, &wanted).unwrap();
    }
    let same = fs::read_to_string(&record).unwrap_or_default() == wanted;
    let presets = json!(["Mine", "Other"]);
    let question = json!({ "answer": "--preset", "body": "3BA", "choices": presets });
    let build = json!({
        "body": "3BA", "preset": preset, "presets": presets, "sets": meshes.len(),
        "sizes": { "Mine": -4, "Other": 12 },
        "changed": if same { 0 } else { meshes.len() }
    });
    let without = fs::read_to_string(sets.join("without")).ok();
    let without = without.map(|list| list.lines().map(str::to_owned).collect::<Vec<_>>());
    let beneath = fs::read_to_string(after("--beneath").unwrap()).unwrap();
    let asks = preset.is_none();
    let given = after("--answers").map(|file| fs::read_to_string(file).unwrap());
    let given = given.unwrap_or_default();
    let left = given
        .lines()
        .filter_map(|line| line.strip_prefix("leave\t"));
    let left: Vec<_> = left
        .map(|mesh| json!({ "mesh": mesh, "sets": [], "mod": null, "bare": false, "part": "body" }))
        .collect();
    let answer = json!({
        "needed": if asks { Value::Null } else { json!(!same) },
        "installed": [["3BA"], []],
        "builds": if asks { json!([]) } else { json!([build]) },
        "questions": if asks { json!([question]) } else { json!([]) },
        "failed": [], "guessed": [], "without": [], "withoutGame": ["3BA"], "left": left, "unknownBodies": [], "noFiles": without,
        "children": [], "twice": [], "unreadable": [], "bodySlide": true,
        // For the tests of the library.
        "beneath": beneath,
        "answers given": given,
        "mods given": fs::read_to_string(after("--mods").unwrap()).unwrap(),
        "answers": args[3..].iter().filter(|arg| {
            let own = ["--json", "--beneath", "--mods", "--answers", "--until-closed", "--bodyslide"];
            let files = ["--beneath", "--mods", "--answers", "--bodyslide"].map(after);
            !own.contains(&arg.as_str()) && !files.contains(&Some(*arg))
        }).collect::<Vec<_>>(),
    });
    println!("{answer}");
    exit(if asks { 3 } else { 0 });
}
