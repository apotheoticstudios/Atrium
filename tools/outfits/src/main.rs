//! Builds all clothing for the body that is installed, as BodySlide does.
#[allow(dead_code)]
#[path = "../../looks/src/archives.rs"]
mod archives;
mod blocks;
mod bodies;
mod causes;
#[allow(dead_code)]
#[path = "../../looks/src/cloth.rs"]
mod cloth;
#[allow(dead_code)]
#[path = "../../looks/src/figure.rs"]
mod figure;
mod fit;
/// Both tools draw a shape in the same way.
#[allow(dead_code)]
#[path = "../../looks/src/form.rs"]
mod form;
mod game;
mod json;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../looks/tests/setup/mesh.rs"]
mod made;
mod make;
/// The surface of a body is read there.
#[allow(dead_code)]
#[path = "../../looks/src/nif.rs"]
mod mesh;
mod nif;
mod parts;
mod plan;
mod project;
mod shape;
/// Both tools call a shape the same.
#[allow(dead_code)]
#[path = "../../looks/src/shape_kind.rs"]
mod shape_kind;
mod size;
mod state;
mod through;
mod via;
mod xml;

use bodies::Sex;
use causes::Cause;
use plan::{Answers, Automatic, Build, Doubt, Named, Plan, plan, types};
use project::{Fit, Mod, Project, Set};
use state::{State, Status};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf, absolute};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use std::{env, fs, io, thread};

const HELP: &str = "\
atrium-outfits plan  <Data folder> [<output folder>]
atrium-outfits build <Data folder> <output folder>
atrium-outfits shape <Data folder> <output folder> <mesh> <file>
atrium-outfits figures <Data folder> <output folder> <list>
atrium-outfits figure <Data folder> <output folder> <list>

`plan` changes nothing. With the output folder it says whether a new build is needed.
`build` builds what has changed. For the few outfits that it cannot build itself, it writes the group
file \"Atrium build.xml\" and starts BodySlide.
`shape` writes one mesh into the file as a build would make it, to look at it before that. It writes
nothing if it cannot tell. The mesh is named as for --leave.
`figures` says as JSON what shapes look like, without skin and in plain underwear. Each line of the list has the
name of a body, a tab, and the name of a preset. `figure` gives models for a window that turns them.

  --body <name>         Another body, if several are installed. Once for women, once for men
  --preset <name>       Another preset, if there are several. Once for each body. With a body in front
                        of it, such as \"3BA=Mine\", it is only for that one
  --set <name>          Another set, if several make the same mesh. Once for each mesh
  --prefer <type>       For all clothes that come with and without it: physics, skimpy or heels, or
                        no-physics, no-skimpy or no-heels. Once for each of these
  --leave <mesh>        Does not build this one, so it stays as its mod made it. Such as
                        \"meshes\\armor\\iron\\cuirass\"
  --answers <file>      The same for many. Each line has \"set\" or \"leave\", a tab, and the name.
                        With \"off\", it has a set and one of its parts, such as a hood, which the set
                        does not get
  --bodyslide <program> Another BodySlide than the one in the Data folder
  --json                Writes one JSON object, for a page in Atrium
  --beneath <file>      Names the files of the mods below the meshes of the last build, if these are
                        in the Data folder. Each line has a mesh, a tab, and the file or nothing.
                        With it, clothes without files for BodySlide that were made for the body get
                        its shape too
  --mods <file>         Names the mods. Each line has a file in the Data folder, a tab, and the mod.
                        A mod that comes later wins over those before it
  --plugins <file>      Names the active plugins, one in each line, in the order of the game. With it,
                        clothes that are only in an archive get the shape of the body too, also those
                        of the game itself
  --free <bytes>        How much space the drive has. Without enough for the build, nothing starts
  --alone               Does not start BodySlide if it is there. `bodySlide` in the JSON object is
                        how many outfits only that can build, and these stay new
  --until-closed        Stops, and BodySlide too, as soon as its standard input is closed

Ends with 0 if all is well, 1 after an error, 2 if meshes are missing.";

struct Input {
    build: bool,
    /// Only this mesh, into this file.
    shape: Option<(String, PathBuf)>,
    /// Only what the shapes in this list look like, and whether somebody turns them.
    figures: Option<(PathBuf, bool)>,
    json: bool,
    beneath: Option<PathBuf>,
    mods: Option<PathBuf>,
    plugins: Option<PathBuf>,
    free: Option<u64>,
    until_closed: bool,
    alone: bool,
    data: PathBuf,
    output: Option<PathBuf>,
    program: Option<PathBuf>,
    answers: Answers,
    /// The name of a set and one of its parts, which it does not get.
    off: Vec<(String, String)>,
}

fn input(mut args: impl Iterator<Item = String>) -> Result<Input, String> {
    let mut plain = Vec::new();
    let mut program = None;
    let (mut beneath, mut mods, mut plugins, mut free) = (None, None, None, None);
    let (mut json, mut until_closed, mut alone) = (false, false, false);
    let (mut answers, mut off) = (Answers::default(), Vec::new());
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value."));
        match arg.as_str() {
            "--body" => {
                let name = value()?;
                let known = || {
                    bodies::BODIES
                        .iter()
                        .map(|b| b.name)
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let body = bodies::by_name(&name);
                let unknown = || format!("The body {name} is not known. Known: {}.", known());
                answers.bodies.push(body.ok_or_else(unknown)?);
            }
            "--preset" => answers.presets.push(value()?),
            "--set" => answers.sets.push(value()?),
            "--prefer" => {
                let name = value()?;
                let unknown = || format!("The type {name} is not known.");
                answers.rules.push(types::rule(&name).ok_or_else(unknown)?);
            }
            "--leave" => answers.leave.push(value()?),
            "--answers" => {
                let file = value()?;
                let text = fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
                for line in text.lines() {
                    match line.split_once('\t') {
                        Some(("set", name)) => answers.sets.push(name.into()),
                        Some(("leave", mesh)) => answers.leave.push(mesh.into()),
                        Some(("off", part)) => {
                            let part = part.split_once('\t');
                            off.extend(part.map(|(set, zap)| (set.into(), zap.into())));
                        }
                        _ => return Err(format!("{file}: This line is not known: {line}")),
                    }
                }
            }
            "--bodyslide" => program = Some(PathBuf::from(value()?)),
            "--beneath" => beneath = Some(PathBuf::from(value()?)),
            "--mods" => mods = Some(PathBuf::from(value()?)),
            "--plugins" => plugins = Some(PathBuf::from(value()?)),
            "--free" => {
                let bytes = value()?;
                let odd = |_| format!("{bytes} is not a number of bytes.");
                free = Some(bytes.parse().map_err(odd)?);
            }
            "--json" => json = true,
            "--until-closed" => until_closed = true,
            "--alone" => alone = true,
            option if option.starts_with("--") => return Err(HELP.into()),
            _ => plain.push(arg),
        }
    }
    // BodySlide runs in another folder, where a relative path would mean something else.
    let full = |path: &str| absolute(path).map_err(|e| format!("{path}: {e}"));
    let (mut shape, mut figures) = (None, None);
    let (build, data, output) = match plain.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["plan", data] => (false, full(data)?, None),
        ["plan", data, output] => (false, full(data)?, Some(full(output)?)),
        ["build", data, output] => (true, full(data)?, Some(full(output)?)),
        ["shape", data, output, mesh, file] => {
            shape = Some((mesh.replace('/', "\\"), full(file)?));
            (false, full(data)?, Some(full(output)?))
        }
        [what @ ("figures" | "figure"), data, output, list] => {
            figures = Some((full(list)?, what == "figure"));
            (false, full(data)?, Some(full(output)?))
        }
        _ => return Err(HELP.into()),
    };
    let program = program
        .map(absolute)
        .transpose()
        .map_err(|e| e.to_string())?;
    Ok(Input {
        build,
        shape,
        figures,
        json,
        beneath,
        mods,
        plugins,
        free,
        until_closed,
        alone,
        data,
        output,
        program,
        answers,
        off,
    })
}

fn main() -> ExitCode {
    match input(env::args().skip(1)).and_then(run) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// Whether nobody waits for the build any more.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// What `--beneath` names. No path on Windows can have a tab.
fn beneath(file: &Path) -> io::Result<HashMap<String, Option<PathBuf>>> {
    let text = fs::read_to_string(file)?;
    let lines = text.lines().filter_map(|line| line.split_once('\t'));
    let file = |file: &str| (!file.is_empty()).then(|| file.into());
    Ok(lines
        .map(|(mesh, own)| (mesh.replace('/', "\\").to_lowercase(), file(own)))
        .collect())
}

/// What `--mods` names, and which of the files are meshes.
fn mods(file: &Path) -> io::Result<(HashMap<String, Mod>, Vec<String>)> {
    let text = fs::read_to_string(file)?;
    let mut places = HashMap::new();
    let mut meshes = Vec::new();
    let lines = text.lines().filter_map(|line| line.split_once('\t'));
    let own = lines.map(|(file, name)| {
        let next = places.len();
        let place = *places.entry(name).or_insert(next);
        let name = name.to_owned();
        let key = file.to_lowercase();
        meshes.extend((key.starts_with("meshes/")).then(|| file.replace('/', "\\")));
        (key, Mod { place, name })
    });
    Ok((own.collect(), meshes))
}

/// What the shapes in this list look like, in its order. Nothing of one that is not there or for another body.
fn shown(
    project: &Project,
    plan: &Plan,
    data: &Path,
    asked: &str,
    turns: bool,
) -> io::Result<String> {
    let asked: Vec<_> = asked
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect();
    let mut known = HashMap::new();
    for build in &plan.builds {
        let own = asked.iter().filter(|(body, _)| *body == build.body.name);
        let names: Vec<_> = own.map(|(_, name)| *name).collect();
        if names.is_empty() {
            continue;
        }
        let read = |file: &str| game::read(project, data, file);
        let all = size::shown(project, build, &names, read)?.into_iter();
        known.extend(all.map(|(name, shown)| ((build.body.name, name), shown)));
    }
    Ok(json::list(asked.iter().map(|one| {
        json::map(known.get(one).map(|shown| match shown {
            size::Shown::Figure(figure) if turns => ("model", json::texts(&figure.model())),
            size::Shown::Figure(figure) => ("picture", json::text(&figure.picture())),
            size::Shown::Form(form) => ("form", outline(form)),
        }))
    })))
}

fn outline(form: &form::Form) -> String {
    let ring = |ring: &form::Ring| json::list(ring.iter().map(|n| n.to_string()));
    json::list(form.iter().map(|rings| json::list(rings.iter().map(ring))))
}

fn run(input: Input) -> Result<u8, String> {
    if input.until_closed {
        thread::spawn(|| {
            let _ = io::copy(&mut io::stdin(), &mut io::sink());
            STOPPED.store(true, Ordering::Relaxed);
        });
    }
    let folder = input.data.join("CalienteTools").join("BodySlide");
    let mut project = Project::read(&folder).map_err(|e| e.to_string())?;
    if let Some(file) = &input.beneath {
        project.beneath = beneath(file).map_err(|e| format!("{}: {e}", file.display()))?;
        project.knows_meshes = true;
    }
    if let Some(file) = &input.mods {
        let mods = mods(file).map_err(|e| format!("{}: {e}", file.display()))?;
        (project.mods, project.meshes) = mods;
    }
    if let Some(file) = &input.plugins {
        let about = |e: io::Error| format!("{}: {e}", file.display());
        let plugins = fs::read_to_string(file).map_err(about)?;
        let plugins: Vec<_> = plugins.lines().map(str::to_owned).collect();
        game::look_into(&mut project, &input.data, &plugins).map_err(|e| e.to_string())?;
    }
    if project.sets.is_empty() {
        return Err(format!("There are no slider sets in {}.", folder.display()));
    }
    // Only up to 5.x there was one for 64 bits beside it. It can be left from then.
    let own = ["BodySlide.exe", "BodySlide x64.exe"].map(|name| folder.join(name));
    let own = own.into_iter().find(|program| program.exists());
    // An older one does not know `-q`. It would only show its help, and build nothing.
    let is_new = |program: &PathBuf| version(program).is_none_or(|version| version >= (6, 1));
    let program = input.program.or(own).filter(is_new);
    let plugins = input.data.join("SKSE").join("Plugins");
    let shaped =
        ["OBody.dll", "autoBodyAE.dll", "AtriumLooks.dll"].map(|file| plugins.join(file).exists());
    project.physics = plugins.join("hdtSMP64.dll").exists();
    let mut answers = input.answers;
    answers.body_gen = body_gen(&project, &input.data).map_err(|e| e.to_string())?;
    let state = input.output.as_deref().map(State::read).transpose();
    let mut state = state.map_err(|e| e.to_string())?;
    answers.before = state.as_ref().map_or(Vec::new(), |s| s.automatic.clone());
    let mut plan = plan(&project, &answers, shaped.contains(&true));
    if let Some((list, turns)) = &input.figures {
        let about = |e| format!("{}: {e}", list.display());
        let asked = fs::read_to_string(list).map_err(about)?;
        let all = shown(&project, &plan, &input.data, &asked, *turns);
        println!("{}", all.map_err(|e| e.to_string())?);
        return Ok(0);
    }
    // No body matters for a hat.
    let is_hat = |mesh: &str, set: &str| parts::part(mesh, set) == Some("helmet");
    let is_hat = |doubt: &Doubt| doubt.mesh.as_ref().is_some_and(|m| is_hat(m, &doubt.name));
    plan.guessed.retain(|doubt| !is_hat(doubt));
    no_change(&mut plan);
    parts::take_off(&mut plan, &input.off);
    let fitted = input.output.as_deref();
    let fitted = fitted.map(|folder| fit::add(&project, &mut plan, &answers.leave, folder));
    // The others without files for BodySlide.
    let no_files = fitted.transpose().map_err(|e| e.to_string())?;
    if let Some((mesh, file)) = &input.shape {
        let mut all = plan.builds.iter().flat_map(|build| {
            let sets = build.sets.iter();
            sets.map(move |set| (build, set))
        });
        let own = all.find(|(_, set)| set.output.eq_ignore_ascii_case(mesh));
        let own = own.map(|(build, set)| shape::shaped(&project, build, set));
        let own = own.transpose().map_err(|e| e.to_string())?.flatten();
        return match own.map(|own| fs::write(file, own)) {
            Some(Err(e)) => Err(format!("{}: {e}", file.display())),
            _ => Ok(0),
        };
    }
    if !answers.body_gen.is_empty() && !shaped.contains(&true) {
        let why = "sets the shapes in the game, so the preset is not used";
        plan.guessed.insert(0, doubt("RaceMenu's BodyGen", why));
    }
    let slide = plugins.join("AutoSlide.dll").exists();
    if slide && !switched_off(&[plugins.join("AutoSlide.ini")], "bEnabled") {
        let why = "changes the same meshes when the game starts, so use only one of the two";
        plan.guessed.insert(0, doubt("AutoSlide", why));
    }
    plan.without_game = game::without(&plan, &input.data);
    game::look_for_bare(&mut plan, &project, &input.data);
    plan.body_slide = program.is_some();
    if let Some(state) = state.as_ref().filter(|_| !input.build) {
        plan.guessed
            .extend(lost(&plan, state, &project, &input.data));
    }
    if !input.json {
        show(&project, &plan, state.as_ref());
    }
    let mut failed = state
        .as_ref()
        .map_or(Vec::new(), |s| failed_before(&plan, s));
    let (mut code, mut ran) = (0, false);
    if let Some(state) = state.as_mut().filter(|_| input.build) {
        // What is left of the last build still has to go, also out of the game if Atrium still has it.
        if plan.builds.is_empty() && !state.exists() {
            return Err("There is nothing to build: no body was found.".into());
        }
        let room = room(&project, &plan, state);
        if input.free.is_some_and(|free| free < room) {
            let size = |bytes: u64| format!("{:.1} GB", bytes as f64 / f64::from(1 << 30));
            return Err(format!(
                "This build needs about {}, but the drive only has {} free. Make some space, then try again.",
                size(room),
                size(input.free.unwrap_or_default())
            ));
        }
        let needed = needed(&plan, state) || !failed.is_empty();
        let program = program.as_deref();
        let built = build(&project, &plan, program, input.alone, state);
        Built { failed, ran } = built.map_err(|e| e.to_string())?;
        let builds = plan.builds.iter();
        let shapes = builds.map(|b| format!("{}={}", b.body.name, b.automatic.name));
        let shapes = shapes.collect();
        if state.automatic != shapes {
            state.automatic = shapes;
            state.write().map_err(|e| e.to_string())?;
        }
        if !failed.is_empty() {
            code = 2;
        }
        if !input.json && failed.is_empty() {
            println!(
                "\n{}",
                if state.rest > 0 {
                    "The others can only be built by BodySlide."
                } else if needed {
                    "All meshes are built."
                } else {
                    "Nothing has changed since the last build."
                }
            );
        }
    }
    // These are only known now.
    let state_now = state.as_ref().filter(|_| input.build);
    let lost = state_now.map_or(Vec::new(), |state| {
        lost(&plan, state, &project, &input.data)
    });
    let faults = project.faults().map_err(|e| e.to_string())?;
    if let Some(state) = state.as_ref().filter(|_| !input.build) {
        // If BodySlide built nothing at all, they are not given up, but it said why.
        for build in &plan.builds {
            let begun = build.sets.iter().filter(|set| state.begun(build, set));
            failed.extend(begun.filter(|set| faults.contains_key(&set.name)));
        }
    }
    // See `Link`.
    let plain = folder.to_string_lossy().is_ascii();
    if ran && !plain && !failed.is_empty() && faults.is_empty() {
        return Err(format!(
            "BodySlide finds nothing in {}. All folders on this path need names with plain letters, \
             none like \u{e4} or \u{44f}.",
            folder.display()
        ));
    }
    let output = input.output.as_deref().unwrap_or(Path::new(""));
    let causes = causes::causes(&project, &failed, &faults, output, plan.body_slide);
    if input.json {
        println!(
            "{}",
            as_json(
                &project,
                &plan,
                state.as_ref(),
                &causes,
                &faults,
                &lost,
                no_files
            )
        );
    } else {
        list(LOOK, &doubts(&lost));
        for cause in &causes {
            let said = faults.get(&cause.sets[0]);
            let said = said.map(|said| format!("BodySlide: {said}"));
            let lines: Vec<_> = cause.sets.iter().cloned().chain(said).collect();
            let fix = cause.fix.trim_end_matches('.');
            list(&format!("Not built. {} {fix}", cause.why), &lines);
        }
        list(
            "Not built, the mod has no files for BodySlide. These do not follow the body",
            &no_files.unwrap_or_default(),
        );
        if let Some(state) = state.filter(|_| !input.build) {
            let not = if needed(&plan, &state) { "" } else { "not " };
            println!("\nA new build is {not}needed.");
        }
    }
    Ok(code)
}

fn doubt(name: &str, why: &str) -> Doubt {
    Doubt {
        name: name.into(),
        why: why.into(),
        mesh: None,
    }
}

/// Puts skin that comes through the clothes back below them.
fn mend<'a>(
    project: &Project,
    build: &Build,
    set: &'a Set,
    state: &State,
    change: Option<shape::Change<'a>>,
) -> Option<(String, String)> {
    // The body itself is not worn.
    let is_worn = !plan::is_body(set);
    let through = is_worn.then(|| through::mend(project, build, set, state.folder(), change));
    // The meshes are fine without this, so a fault here is no fault of the build.
    Some((set.key(), through?.ok()??))
}

/// Notes a mesh that could not be built. An older one of it can be for another shape than the rest.
fn give_up(build: &Build, set: &Set, state: &mut State) {
    // If another program has it open, it stays. The list still names it.
    let _ = state.delete(&set.output);
    state.note(build, set, Some(false));
}

/// Says so if neither the body nor the chosen shape has a slider of an outfit.
fn no_change(plan: &mut Plan) {
    let moved = |set: &Set| {
        let own = set.sliders.iter().filter(|own| own.shapes);
        own.map(|own| own.name.clone()).collect::<HashSet<_>>()
    };
    for build in plan.builds.iter().filter(|build| !build.preset.plain) {
        let worn = build.worn.as_ref().unwrap_or(&build.preset);
        let Ok(values) = size::values(build, worn) else {
            continue;
        };
        let bodies = build.sets.iter().filter(|set| plan::is_body(set));
        let mut known: HashSet<_> = bodies.flat_map(moved).collect();
        known.extend(values.into_keys());
        plan.guessed.retain_mut(|doubt| {
            let is_it = |set: &&Set| Some(&set.output) == doubt.mesh.as_ref();
            let set = build.sets.iter().find(is_it);
            let still = set.filter(|set| moved(set).is_disjoint(&known));
            let Some(set) = still.filter(|_| doubt.why == plan::UNSURE) else {
                return true;
            };
            doubt.why = "your shape does not change it, since it was not made for your body".into();
            // No shape moves hands, feet and heads much, so these are fine as they are.
            matches!(parts::part(&set.output, &set.name), None | Some("body"))
        });
    }
}

/// Notes a mesh that was built, and compares it with the one of the mod.
fn note(project: &Project, build: &Build, set: &Set, state: &mut State) {
    state.note(build, set, Some(true));
    let mesh = set.meshes().pop().unwrap_or_default();
    let old = project.of_mod(&mesh);
    let lost = old.and_then(|old| nif::lost(&old, &state.path(&mesh)));
    if let Some(lost) = lost.filter(|lost| !lost.is_empty()) {
        state.lost.insert(set.key(), lost.join(" and "));
    }
    let physics = nif::physics(&state.path(&mesh));
    state.physics.extend(physics.map(|file| (set.key(), file)));
}

fn lost(plan: &Plan, state: &State, project: &Project, data: &Path) -> Vec<Doubt> {
    let sets = || plan.builds.iter().flat_map(|b| &b.sets);
    let doubt = |set: &Set, why| Doubt {
        name: set.name.clone(),
        why,
        mesh: Some(set.output.clone()),
    };
    let lost = sets().filter_map(|set| {
        let parts = state.lost.get(&set.key())?;
        let why = format!("the new mesh lacks {parts}, which the one of its mod has");
        Some(doubt(set, why))
    });
    // Without FSMP no cloth moves, and the page says that already.
    let physics = |set: &Set| state.physics.get(&set.key()).filter(|_| project.physics);
    let gone = game::missing(sets().filter_map(physics), data);
    let stiff = sets().filter_map(|set| {
        let file = physics(set).filter(|file| gone.contains(*file))?;
        let file = file.rsplit('\\').next().unwrap_or(file);
        let why = format!("its physics file {file} is missing, so nothing on it moves in the game. Reinstall its mod");
        Some(doubt(set, why))
    });
    lost.chain(stiff).collect()
}

/// For whom RaceMenu itself adds shapes, by its files for BodyGen.
fn body_gen(project: &Project, data: &Path) -> io::Result<Vec<Sex>> {
    let plugins = data.join("SKSE").join("Plugins");
    let race_menu = ["skee64", "skeevr"].into_iter();
    let race_menu = race_menu.filter(|name| plugins.join(format!("{name}.dll")).exists());
    let on = race_menu.map(|name| {
        let files = ["", "_custom"].map(|end| plugins.join(format!("{name}{end}.ini")));
        !switched_off(&files, "bEnableBodyGen")
    });
    if !on.into_iter().any(|on| on) {
        return Ok(Vec::new());
    }
    let folder = data
        .join("meshes")
        .join("actors")
        .join("character")
        .join("BodyGenData");
    let mut of_plugins = project::entries(&folder)?;
    // It only looks for the names of plugins that are there.
    of_plugins.retain(|path| data.join(path.file_name().unwrap_or_default()).is_file());
    let read = |file: &str| {
        let texts = of_plugins.iter().map(|path| {
            let text = fs::read(path.join(file)).unwrap_or_default();
            String::from_utf8_lossy(&text).to_lowercase() + "\n"
        });
        texts.collect::<String>()
    };
    // The skeleton XPMSE has it choose for everybody where weapons are worn. That is no shape.
    let sliders = project.sets.iter().flat_map(|set| &set.sliders);
    let sliders: HashSet<_> = sliders.map(|slider| slider.name.to_lowercase()).collect();
    let moves = |shape: &str| {
        let mut names = shape
            .split(['/', ',', '|'])
            .filter_map(|one| one.split('@').next());
        names.any(|name| sliders.contains(name.trim()))
    };
    let templates = read("templates.ini");
    let templates = templates.lines().filter_map(|line| line.split_once('='));
    let shapes: HashSet<_> = templates
        .filter(|(_, shape)| moves(shape))
        .map(|(name, _)| name.trim())
        .collect();
    let lines = read("morphs.ini");
    Ok(lines
        .lines()
        .flat_map(|line| for_all(line, &shapes))
        .collect())
}

/// Whom a line in `morphs.ini` gives a shape, such as `all|female|nordrace = slim|curvy`. One for a
/// person, a faction, a rare race or the people of one mod does not count: all the others still need
/// a shape.
fn for_all(line: &str, shapes: &HashSet<&str>) -> Vec<Sex> {
    let (who, names) = line.split_once('=').unwrap_or_default();
    let mut who = who.split('|').map(str::trim).peekable();
    who.next_if_eq(&"skyrim.esm");
    let shaped = names
        .split([',', '|'])
        .any(|name| shapes.contains(name.trim()));
    if who.next() != Some("all") || !shaped {
        return Vec::new();
    }
    let sexes = match who.next_if(|sex| ["female", "male"].contains(sex)) {
        Some("female") => vec![Sex::Female],
        Some(_) => vec![Sex::Male],
        None => vec![Sex::Female, Sex::Male],
    };
    let race = who.next().unwrap_or("nordrace");
    if race == "nordrace" {
        sexes
    } else {
        Vec::new()
    }
}

/// Whether a switch is off in the settings of a mod. The last file that has it counts.
fn switched_off(files: &[PathBuf], key: &str) -> bool {
    let mut off = false;
    for file in files {
        let text = fs::read(file).unwrap_or_default();
        for (name, value) in String::from_utf8_lossy(&text)
            .lines()
            .filter_map(|line| line.split_once('='))
        {
            if name.trim().eq_ignore_ascii_case(key) {
                let value = value.split([';', '#']).next().unwrap_or_default().trim();
                off = value == "0" || value.eq_ignore_ascii_case("false");
            }
        }
    }
    off
}

/// Such as 6 and 1. Windows keeps the version of a program behind this mark (`VS_FIXEDFILEINFO`).
fn version(program: &Path) -> Option<(u16, u16)> {
    const MARK: [u8; 8] = [0xbd, 0x04, 0xef, 0xfe, 0, 0, 1, 0];
    let bytes = fs::read(program).ok()?;
    let at = bytes.windows(8).position(|part| part == MARK)? + 8;
    let [a, b, c, d] = *bytes.get(at..)?.first_chunk()?;
    Some((u16::from_le_bytes([c, d]), u16::from_le_bytes([a, b])))
}

/// The sets of a body that are not as they should be in the output folder.
fn to_do<'a>(build: &'a Build, state: &State, status: Status) -> Vec<&'a Set> {
    let sets = build.sets.iter();
    sets.filter(|s| state.status(build, s) == status).collect()
}

fn needed(plan: &Plan, state: &State) -> bool {
    let new = |b: &Build| !to_do(b, state, Status::New).is_empty();
    plan.builds.iter().any(new) || !state.old(&plan.builds).is_empty()
}

fn failed_before<'a>(plan: &'a Plan, state: &State) -> Vec<&'a Set> {
    let builds = plan.builds.iter();
    builds
        .flat_map(|b| to_do(b, state, Status::Failed))
        .collect()
}

/// About how many bytes a build writes. Rather a little too many: for 1,792 outfits it said 3.5 GB, and
/// 3.0 were written. Atrium's library then takes the files without a copy.
fn room(project: &Project, plan: &Plan, state: &State) -> u64 {
    let size = |file: &Path| fs::metadata(file).map_or(0, |file| file.len());
    let sets = plan
        .builds
        .iter()
        .flat_map(|b| b.sets.iter().map(move |set| (b, set)));
    let (mut room, mut packed) = (0, HashMap::<_, HashSet<_>>::new());
    for (_, set) in sets.filter(|(build, set)| state.status(build, set) != Status::Built) {
        // The morphs of clothes without files of their own take no more than their meshes.
        let times = if set.morphs { 2 } else { 1 };
        if let Some(archive) = set.fit.as_ref().and_then(Fit::archive) {
            let files = set.meshes().into_iter().map(|m| (m.to_lowercase(), times));
            packed.entry(archive).or_default().extend(files);
            continue;
        }
        let meshes = project.shapes(set).map_or(0, |file| size(&file)) * set.meshes().len() as u64;
        room += if set.fit.is_some() || set.via.is_some() {
            meshes * times
        } else {
            // What moves one point takes 14 bytes in there, and 8 in the morphs.
            let moves = project
                .moves(set)
                .iter()
                .map(|file| size(file))
                .sum::<u64>();
            meshes + if set.morphs { moves * 8 / 14 } else { 0 }
        };
    }
    for (archive, files) in packed {
        let files: HashMap<_, _> = files.into_iter().collect();
        // Another program says if it is damaged.
        let _ = archives::read(
            archive,
            |name| files.contains_key(name),
            |name, own| room += own.len() as u64 * files[name],
        );
    }
    room
}

struct Built<'a> {
    failed: Vec<&'a Set>,
    /// BodySlide did something.
    ran: bool,
}

/// Builds what it can, and runs BodySlide once for each body with others, unless it is `alone`.
fn build<'a>(
    project: &Project,
    plan: &'a Plan,
    program: Option<&Path>,
    alone: bool,
    state: &mut State,
) -> io::Result<Built<'a>> {
    let (mut work, mut missing) = (Vec::new(), Vec::new());
    for build in &plan.builds {
        let failed = to_do(build, state, Status::Failed);
        let sets = [to_do(build, state, Status::New), failed.clone()].concat();
        // From half a mesh, BodySlide makes one that looks whole, without a word.
        let damaged = |set: &&Set| {
            let shapes = project.shapes(set);
            shapes.is_some_and(|file| !file.is_file() || nif::whole(&file) == Some(false))
        };
        let (damaged, sets): (Vec<_>, Vec<_>) = sets.into_iter().partition(damaged);
        for set in damaged {
            give_up(build, set, state);
            missing.push(set);
        }
        if !sets.is_empty() {
            work.push((build, sets, failed));
        }
    }
    let old = state.old(&plan.builds);
    if work.is_empty() && old.is_empty() && missing.is_empty() {
        // A build that was stopped can have left files.
        project.take_off([].into_iter())?;
        return Ok(Built {
            failed: missing,
            ran: false,
        });
    }
    for mesh in old {
        state.delete(&mesh)?;
    }
    // If this is stopped in between, these count as not built.
    for (build, sets, _) in &work {
        for set in sets {
            state.note(build, set, None);
            let morphs = state.path(&morphs(set));
            if is_left_over(&morphs) {
                let _ = fs::remove_file(morphs);
            }
        }
    }
    state.write()?;
    let mut progress = Progress {
        file: state.progress(),
        done: 0,
        all: work.iter().map(|(_, sets, _)| sets.len()).sum(),
    };
    let mut left = Vec::new();
    for (build, sets, failed) in work {
        let worn = build.worn.as_ref();
        let values = size::values(build, &build.preset)?;
        let worn = worn.map(|worn| size::values(build, worn)).transpose()?;
        let made = AtomicUsize::new(0);
        let make = |set: &&'a Set| {
            if STOPPED.load(Ordering::Relaxed) {
                return None;
            }
            let worn = worn.as_ref().filter(|_| build.is_worn(set));
            let values = worn.unwrap_or(&values);
            let own = via::with(project, set, |set| {
                let own = make::make(project, build, set, values, state.folder())?;
                Ok(own.map(|own| mend(project, build, set, state, Some(own))))
            });
            if matches!(own, Ok(Some(_))) {
                progress.show(made.fetch_add(1, Ordering::Relaxed) + 1);
            }
            own.transpose()
        };
        let all = project::in_parallel(&sets, make);
        progress.done += made.into_inner();
        let (mut others, mut full) = (Vec::new(), None);
        for (set, made) in sets.into_iter().zip(all) {
            match made {
                Some(Ok(through)) => {
                    note(project, build, set, state);
                    state.through.extend(through);
                }
                Some(Err(why)) => full = Some(why),
                // BodySlide does not know it.
                None if (set.fit.is_some() || set.via.is_some())
                    && !STOPPED.load(Ordering::Relaxed) =>
                {
                    give_up(build, set, state);
                    missing.push(set);
                }
                None => others.push(set),
            }
        }
        state.write()?;
        if let Some(why) = full {
            return Err(why);
        }
        // BodySlide takes one preset for all that it builds at once.
        let (worn, bare): (Vec<_>, Vec<_>) = others.into_iter().partition(|s| build.is_worn(s));
        for sets in [bare, worn].into_iter().filter(|sets| !sets.is_empty()) {
            left.push((build, sets, failed.clone()));
        }
    }
    if STOPPED.load(Ordering::Relaxed) {
        return Err(io::Error::other("The build was stopped."));
    }
    let chosen = || left.iter().flat_map(|(_, sets, _)| sets.iter().copied());
    let _taken = project.take_off(chosen())?;
    let _renamed = project.rename(chosen())?;
    let program = program.filter(|_| !alone && !left.is_empty());
    let Some(program) = program else {
        for (build, sets, _) in left {
            for set in sets {
                if plan.body_slide {
                    // So it counts as new.
                    state.delete(&set.output)?;
                    state.rest += 1;
                } else {
                    give_up(build, set, state);
                    missing.push(set);
                }
            }
        }
        state.write()?;
        return Ok(Built {
            failed: missing,
            ran: false,
        });
    };
    project.own_files()?;
    let group = |build: &Build, sets: &[&Set]| {
        let worn = if build.is_worn(sets[0]) {
            " clothes"
        } else {
            ""
        };
        format!("Atrium build {}{worn}", build.body.name)
    };
    let groups = left.iter().map(|(b, sets, _)| (group(b, sets), &sets[..]));
    project.write_groups(groups)?;

    let link = Link::to(&project.folder);
    let folder = link.as_ref().map_or(&project.folder, |link| &link.0);
    let seen = |path: &Path| match path.strip_prefix(&project.folder) {
        Ok(inside) => folder.join(inside),
        Err(_) => path.to_owned(),
    };
    for (build, sets, failed) in left {
        let files = sets
            .iter()
            .flat_map(|set| [set.meshes(), vec![morphs(set)]]);
        let files: Vec<_> = files.flatten().collect();
        for file in &files {
            make::own(&state.path(file))?;
        }
        // Not by the clock: the one of a network drive can be another.
        let output = state.folder().to_owned();
        let time = |mesh: &str| {
            let file = fs::metadata(output.join(project::local(mesh)));
            file.and_then(|m| m.modified()).ok()
        };
        let files = files.into_iter().map(|file| (file.clone(), time(&file)));
        let before: HashMap<_, _> = files.collect();
        let is_new = |mesh: &String| time(mesh).is_some_and(|now| before[mesh] != Some(now));
        let mut left: Vec<_> = sets.iter().map(|set| set.meshes()).collect();
        let mut look = || {
            left.retain(|meshes| !meshes.iter().all(is_new));
            progress.show(sets.len() - left.len())
        };
        let start_it = |file: &Path, name: &str| {
            let preset = format!("{}?{name}", seen(file).display());
            let mut command = Command::new(seen(program));
            command
                .current_dir(folder)
                .args(arguments(&group(build, &sets), &preset, state.folder()))
                .args(build.extended.then_some("--conformaddons"))
                .stdin(Stdio::null())
                .stdout(Stdio::null());
            project.with_game(|| finish(&mut command, &mut look))
        };
        let finished = project
            .with_preset(build.preset_of(sets[0]), &build.starts, start_it)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", program.display())))?;
        // One that was cut off is worse than none: the game can stop at it.
        let is_whole = |mesh: &String| nif::whole(&state.path(mesh)).unwrap_or(finished);
        let is_built = |mesh: &String| is_new(mesh) && is_whole(mesh);
        // If BodySlide cannot write the morphs, it only says so in its log, and the mesh has the
        // link to them all the same. In the game it would never change its shape.
        let has_morphs = |set: &Set| {
            let mesh = set.meshes().pop().unwrap_or_default();
            let names = nif::names(&state.path(&mesh)).unwrap_or_default();
            !set.morphs || !names.contains(&b"BODYTRI"[..]) || is_new(&morphs(set))
        };
        let built: Vec<bool> = sets
            .iter()
            .map(|set| set.meshes().iter().all(is_built) && has_morphs(set))
            .collect();
        let whole = sets.iter().zip(&built).filter(|(_, built)| **built);
        let whole: Vec<_> = whole.map(|(set, _)| *set).collect();
        let through = project::in_parallel(&whole, |set| mend(project, build, set, state, None));
        // If it wrote nothing at all, the fault is not in the sets, so they stay new.
        let works = finished && built.contains(&true);
        for (set, built_now) in sets.iter().zip(&built) {
            if *built_now {
                note(project, build, set, state);
            } else if works || finished && failed.contains(set) {
                give_up(build, set, state);
            } else if set.meshes().iter().any(is_new) {
                // Half of it. With this note it is built again.
                let _ = state.delete(&set.output);
                state.note(build, set, None);
            }
        }
        state.through.extend(through.into_iter().flatten());
        state.write()?;
        if !finished {
            return Err(io::Error::other("The build was stopped."));
        }
        progress.done += sets.len();
        let not_built = sets.iter().zip(&built).filter(|(_, built)| !**built);
        missing.extend(not_built.map(|(set, _)| *set));
    }
    Ok(Built {
        failed: missing,
        ran: true,
    })
}

/// The file for the morphs of a set.
fn morphs(set: &Set) -> String {
    set.output.clone() + ".tri"
}

/// Whether a file is empty or begins with zeros, as after a build that was stopped or a power cut.
/// BodySlide takes it for one of somebody else, and would never write the morphs again.
fn is_left_over(file: &Path) -> bool {
    let mut start = Vec::new();
    let read = fs::File::open(file).and_then(|file| file.take(4).read_to_end(&mut start));
    read.is_ok() && (start.len() < 4 || start == [0; 4])
}

/// Says in a small file how many of the outfits are built, such as "137 412".
struct Progress {
    file: PathBuf,
    /// By the builds for other bodies before this one.
    done: usize,
    all: usize,
}

impl Progress {
    /// Nobody needs it, so a build does not stop if this cannot be written.
    fn show(&self, now: usize) {
        let _ = fs::write(&self.file, format!("{} {}", self.done + now, self.all));
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.file);
    }
}

/// Waits for BodySlide, or ends it when nobody waits for the build. Then it answers `false`.
fn finish(command: &mut Command, look: &mut impl FnMut()) -> io::Result<bool> {
    let mut child = command.spawn()?;
    let mut last = Instant::now();
    look();
    while child.try_wait()?.is_none() {
        if STOPPED.load(Ordering::Relaxed) {
            child.kill()?;
            child.wait()?;
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(50));
        // With thousands of meshes a look takes a while too.
        if last.elapsed() > Duration::from_millis(500) {
            look();
            last = Instant::now();
        }
    }
    Ok(true)
}

/// Seen with the real one after 6.2.0: if a folder on the path to BodySlide has letters like "\u{e4}",
/// it builds nothing and cannot even write its log. Through a link with a plain path it can.
struct Link(PathBuf);

impl Link {
    /// `None` if there is no need for one, or if it cannot be made.
    #[cfg(windows)]
    fn to(folder: &Path) -> Option<Self> {
        use std::os::windows::process::CommandExt;
        if folder.to_string_lossy().is_ascii() {
            return None;
        }
        let link = Self(project::plain_link()?.into());
        // Left from a build that was stopped. It deletes a link or an empty folder, nothing else.
        let _ = fs::remove_dir(&link.0);
        // Filled in by `cmd` at the very end, so no sign in a path can mean anything to it.
        let made = Command::new("cmd")
            .raw_arg("/d /v:on /c mklink /J \"!ATRIUM_LINK!\" \"!ATRIUM_FOLDER!\"")
            .env("ATRIUM_LINK", &link.0)
            .env("ATRIUM_FOLDER", folder)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let made = made.is_ok_and(|status| status.success());
        (made && link.0.join("SliderSets").is_dir()).then_some(link)
    }

    #[cfg(not(windows))]
    fn to(_: &Path) -> Option<Self> {
        None
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

fn arguments(group: &str, preset: &str, output: &Path) -> Vec<String> {
    let output = output.display().to_string();
    // Without -tri a mesh can keep a link to the morphs of another body.
    ["-gbuild", group, "-p", preset, "-t", &output, "-tri", "-q"]
        .map(str::to_owned)
        .to_vec()
}

/// Everything that a page shows. `needed`, `changed` and `noFiles` are null if they are not known.
fn as_json(
    project: &Project,
    plan: &Plan,
    state: Option<&State>,
    causes: &[Cause],
    faults: &HashMap<String, String>,
    lost: &[Doubt],
    no_files: Option<Vec<String>>,
) -> String {
    use json::{list, object, text, texts};
    let or_null = |value: Option<String>| value.unwrap_or("null".into());
    let maybe = |value: Option<&String>| or_null(value.map(|value| text(value)));
    let automatic =
        |own: &Automatic| object([("name", text(&own.name)), ("why", maybe(own.why.as_ref()))]);
    let names = |all: &[Named]| list(all.iter().map(|(name, _)| text(name)));
    let from = |all: &[Named]| {
        let known = all
            .iter()
            .filter_map(|(name, own)| Some((name, text(own.as_ref()?))));
        json::map(known)
    };
    let builds = plan.builds.iter().map(|b| {
        let changed = state.map(|s| to_do(b, s, Status::New).len().to_string());
        // Only a hint, so a file that cannot be read is no fault.
        let sizes = size::sizes(project, b).unwrap_or_default();
        let kinds = sizes.iter();
        let kinds = kinds.filter_map(|size| Some((&size.name, size.kind.as_ref()?)));
        object([
            ("body", text(b.body.name)),
            ("preset", text(&b.preset.name)),
            ("automatic", automatic(&b.automatic)),
            ("presets", names(&b.presets)),
            ("from", from(&b.presets)),
            (
                "pairs",
                json::map(b.pairs.iter().map(|(name, worn)| (name, text(worn)))),
            ),
            (
                "sizes",
                json::map(sizes.iter().map(|size| (&size.name, size.more.to_string()))),
            ),
            (
                "kinds",
                json::map(kinds.map(|(name, kind)| (name, text(kind)))),
            ),
            ("sets", b.sets.len().to_string()),
            ("changed", or_null(changed)),
        ])
    });
    // For a symbol. It is only there if it is certain.
    let with_part = |mesh: &str, set: &str, fields: &[(&'static str, String)]| {
        let part = parts::part(mesh, set).map(|part| ("part", text(part)));
        json::map(fields.iter().cloned().chain(part))
    };
    let choices = plan.choices.iter().map(|choice| {
        let names: Vec<_> = choice.sets.iter().map(|(name, _)| &**name).collect();
        let fields = [
            ("mesh", text(&choice.mesh)),
            ("chosen", text(&choice.chosen)),
            ("automatic", automatic(&choice.automatic)),
            ("sets", texts(&names)),
            ("versions", texts(&plan::versions(&names))),
            ("from", from(&choice.sets)),
            (
                "shapes",
                json::map(choice.shapes.iter().map(|(name, file)| (name, text(file)))),
            ),
        ];
        with_part(&choice.mesh, &choice.chosen, &fields)
    });
    let guessed = plan.guessed.iter().chain(lost).map(|one| {
        let fields = [
            ("set", text(&one.name)),
            ("why", text(&one.why)),
            ("mesh", maybe(one.mesh.as_ref())),
        ];
        match &one.mesh {
            Some(mesh) => with_part(mesh, &one.name, &fields),
            None => json::map(fields),
        }
    });
    let mut through: Vec<_> = plan
        .builds
        .iter()
        .flat_map(|build| build.sets.iter().map(move |set| (build, set)))
        .filter_map(|(build, set)| {
            let (size, part) = state?.through.get(&set.key())?.split_once(' ')?;
            let size: u32 = size.parse().ok()?;
            // Of another shape, it says nothing about this one.
            let is_now = state?.status(build, set) == Status::Built;
            is_now.then_some((size, part, set))
        })
        .collect();
    through.sort_by_key(|(size, _, _)| std::cmp::Reverse(*size));
    let through = through.into_iter().map(|(size, part, set)| {
        let fields = [
            ("set", text(&set.name)),
            ("mesh", text(&set.output)),
            ("size", size.to_string()),
            ("where", text(part)),
        ];
        with_part(&set.output, &set.name, &fields)
    });
    let without = plan.without.iter().map(|(mesh, sets)| {
        with_part(
            mesh,
            &sets[0],
            &[("mesh", text(mesh)), ("sets", texts(sets))],
        )
    });
    let left = plan.left.iter().map(|left| {
        let (first, own) = &left.sets[0];
        let fields = [
            ("mesh", text(&left.mesh)),
            ("sets", names(&left.sets)),
            ("mod", maybe(own.as_ref())),
            ("bare", left.bare.to_string()),
        ];
        with_part(&left.mesh, first, &fields)
    });
    // To find one of them by its name.
    let mut pieces: Vec<_> = plan
        .builds
        .iter()
        .flat_map(|b| b.sets.iter().map(move |set| (b, set)))
        .collect();
    pieces.sort_by_key(|(_, set)| set.name.to_lowercase());
    let pieces = pieces.into_iter().map(|(build, set)| {
        let own = project.owner(&set.path).map(|own| &own.name);
        let mut fields = vec![
            ("set", text(&set.name)),
            ("mesh", text(&set.output)),
            ("mod", maybe(own)),
            ("body", text(build.body.name)),
        ];
        let why = state.and_then(|state| state.why(build, set));
        fields.extend(why.map(|why| ("why", text(why))));
        let parts = parts::outer(set).into_iter();
        let parts = json::map(parts.map(|(zap, name)| (zap, text(&name))));
        fields.extend((parts != "{}").then_some(("parts", parts)));
        // For a picture, as many mods have no mesh before the first build.
        fields.extend(set.fit.is_some().then(|| ("fitted", "true".into())));
        fields.extend(set.via.as_ref().map(|via| ("via", text(via.from))));
        let shape = Some(set).filter(|set| !project.has_mesh(set));
        let shape = shape.and_then(|set| project.starts_from(set));
        fields.extend(shape.map(|file| ("shape", text(&file))));
        with_part(&set.output, &set.name, &fields)
    });
    let packed = no_files.iter().flatten().filter_map(|mesh| {
        let own = project.packed.get(mesh).and(project.owner_of_mesh(mesh))?;
        Some((mesh.as_str(), text(&own.name)))
    });
    let packed: Vec<_> = packed.collect();
    let failed = causes.iter().flat_map(|cause| &cause.sets);
    let failed = failed.map(|set| object([("set", text(set)), ("why", maybe(faults.get(set)))]));
    // Each reason once, with everything that was not built because of it.
    let causes = causes.iter().map(|cause| {
        object([
            ("why", text(&cause.why)),
            ("fix", text(cause.fix)),
            ("mod", maybe(cause.from.as_ref())),
            ("sets", texts(&cause.sets)),
        ])
    });
    object([
        (
            "needed",
            or_null(state.map(|s| needed(plan, s).to_string())),
        ),
        // For women and for men. An answer with another body is from an earlier time.
        (
            "installed",
            list(plan.installed.iter().map(|all| texts(all))),
        ),
        // The one of these that is taken without an answer. Null if there is no choice.
        (
            "automatic",
            list(
                plan.automatic
                    .iter()
                    .map(|own| or_null(own.as_ref().map(automatic))),
            ),
        ),
        ("builds", list(builds)),
        ("choices", list(choices)),
        // How many of them each rule can be about, and what the one for physics depends on.
        (
            "types",
            json::map(
                types::TYPES
                    .iter()
                    .zip(plan.types)
                    .map(|((_, name), count)| (name, count.to_string())),
            ),
        ),
        ("fsmp", project.physics.to_string()),
        ("failed", list(failed)),
        ("causes", list(causes)),
        ("guessed", list(guessed)),
        ("through", list(through)),
        ("without", list(without)),
        ("withoutGame", texts(&plan.without_game)),
        ("left", list(left)),
        ("pieces", list(pieces)),
        ("bodySlide", state.map_or(0, |state| state.rest).to_string()),
        ("unknownBodies", texts(&plan.unknown_bodies)),
        // Atrium knows the mods of those that are not in an archive.
        ("mods", json::map(packed)),
        ("noFiles", or_null(no_files.map(|all| texts(&all)))),
        ("children", texts(&plan.children)),
        ("twice", texts(&project.twice)),
        ("unreadable", texts(&project.unreadable)),
    ])
}

fn show(project: &Project, plan: &Plan, state: Option<&State>) {
    for build in &plan.builds {
        let (body, sets, preset) = (build.body.name, build.sets.len(), &build.preset.name);
        let changed = state.map(|s| to_do(build, s, Status::New).len());
        let changed = changed.map_or(String::new(), |n| format!(", {n} new or changed"));
        println!("{body}: {sets} sets with the preset \"{preset}\"{changed}");
        let others = build.presets.iter().map(|(name, _)| name);
        let others: Vec<_> = others.filter(|name| *name != preset).collect();
        if !others.is_empty() {
            list("Other presets for --preset", &others);
        }
    }
    for (names, own) in plan.installed.iter().zip(&plan.automatic) {
        if own.is_some() {
            list(
                "Several bodies are installed. Another one with --body",
                names,
            );
        }
    }
    let choices = plan.choices.iter().map(|choice| {
        let others = choice.sets.iter().map(|(name, _)| name.as_str());
        let others: Vec<_> = others.filter(|name| *name != choice.chosen).collect();
        format!("{}: or {}", choice.chosen, others.join(", "))
    });
    list(
        "Several sets for one mesh. Another one with --set",
        &choices.collect::<Vec<_>>(),
    );
    list(LOOK, &doubts(&plan.guessed));
    let meshes = |all: &[(String, Vec<String>)]| -> Vec<String> {
        all.iter()
            .map(|(mesh, sets)| format!("{mesh}: {}", sets.join(", ")))
            .collect()
    };
    list(
        "Not built, this body is not known. If it can wear the clothing of a known one, name that with --body",
        &plan.unknown_bodies,
    );
    list(
        "Not built, not made for a body that is installed",
        &meshes(&plan.without),
    );
    list(
        "The clothes of the game itself have no version for these bodies, so they keep their old shape. \
         Most bodies have one in their installer or as another mod, called \"vanilla outfits\"",
        &plan.without_game,
    );
    let left = plan.left.iter().map(|left| {
        let sets: Vec<_> = left.sets.iter().map(|(name, _)| &**name).collect();
        let bare = if left.bare {
            ". Its mod has no finished mesh, so nobody sees it"
        } else {
            ""
        };
        format!("{}: {}{bare}", left.mesh, sets.join(", "))
    });
    list("Not built, as you wanted it", &left.collect::<Vec<_>>());
    list("Never built, for children", &plan.children);
    list(
        "Several sets have this name, and BodySlide only sees the first",
        &project.twice,
    );
    list(
        "Not built, the file or the name cannot be read, or the mesh would be outside of the output folder",
        &project.unreadable,
    );
}

const LOOK: &str = "Built, but look at them in the game";

fn doubts(all: &[Doubt]) -> Vec<String> {
    let all = all.iter();
    all.map(|one| format!("{}: {}", one.name, one.why))
        .collect()
}

fn list(title: &str, lines: &[impl AsRef<str>]) {
    if !lines.is_empty() {
        println!("\n{title}:");
        lines
            .iter()
            .for_each(|line| println!("  {}", line.as_ref()));
    }
}
