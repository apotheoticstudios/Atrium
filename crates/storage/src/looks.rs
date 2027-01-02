//! Rules for which NPC gets which shape of the body, skin and paint. The program `atrium-looks`
//! turns them into files for its engine in the game. It is not a part of Atrium. Without it, the
//! window for that is not there.
use crate::{
    clothing::{self, in_window, Earlier, Files, Ready, OVER},
    health::winner,
    helper::Helper,
    library,
    outfits::Kept,
    people::People,
    preview::{data_path, Analysis},
    runs::{store_name, Places},
    unpack,
    update::OWN,
    Failure, Result, Store, Target,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, UNIX_EPOCH},
};

pub(crate) const PROGRAM: Helper = Helper {
    file: "atrium-looks",
    called: "The program for looks",
    code: "LOOKS",
};
const MISSING: Failure = Failure::new(
    "NO_LOOKS_PROGRAM",
    "The program for the looks of NPCs is not beside Atrium.",
);
pub(crate) const SUBJECT: &str = "Looks";
/// The rules, in the mod with the looks. So a copy of a profile has them too.
pub(crate) const LIST: &str = "Atrium looks.json";
/// The files of all skin mods. Most have the same ones, so Data only has those of one mod.
pub(crate) const SKINS: &str = "skins.txt";
/// Which mod each file with a tattoo is from.
pub(crate) const MODS: &str = "mods.txt";

/// Its engine writes this in the game, new at each start.
const LOG: &str = "AtriumLooks.log";

/// A shape that the program named, as it named it.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Shape {
    name: String,
    sex: String,
    file: String,
    /// From 0 to 100. Without one it is somebody heavy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    weight: Option<u8>,
}

/// Only the program knows what is in the rules of the user, which count from top to bottom.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    /// Whoever gets nothing by a rule gets what fits.
    #[serde(default)]
    everybody: bool,
    rules: Vec<Value>,
    /// The shape of the own character.
    #[serde(default)]
    player: Option<String>,
    /// By how many percent everybody is smaller or taller at most, or `true` in older lists. An older
    /// program does not know this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    heights: Option<Value>,
    /// Shapes, skins and tattoos that nobody gets by chance. The same goes for this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    without: Option<Value>,
    /// How many of 100 women and men get which kind of look. This one too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shares: Option<Value>,
    /// Old people get a shape by chance as well. And this one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    old: bool,
    /// By chance, looks go by what somebody does and how they live, if it is not `false`. This one too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    work: Option<bool>,
    /// Who shall have another look than the one by chance, and how often they were asked for. This one too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    again: Option<Value>,
    /// What the user corrected: which kind a look is, and whom it is made for. And this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    types: Option<Value>,
    /// The record of the profile, only for the program and in the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    people: Option<People>,
}
impl Rules {
    fn is_empty(&self) -> bool {
        !self.everybody && self.heights.is_none() && self.rules.is_empty() && self.player.is_none()
    }
}

/// What a tattoo looks like, on a plain ground and never on a body.
#[derive(Debug, Deserialize, Serialize)]
pub struct Picture {
    texture: String,
    /// The program says the name of the file. The window gets what is in it.
    file: Option<String>,
    /// Why there is none.
    why: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Looks {
    /// What is deployed is not what the rules give now.
    needed: bool,
    #[serde(flatten)]
    choices: Choices,
    /// None without rules.
    plan: Option<Plan>,
    /// All who are surely adults, if there is no plan that says it. So somebody can choose a look for one
    /// person without one for everybody.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    adults: Vec<Person>,
    /// The rules that the looks in the profile were made with.
    saved: Option<Rules>,
    people: People,
    /// Where "Undo changes" takes `people` back to, if they changed since then.
    people_before: Option<People>,
    /// What was saved before, the newest first.
    earlier: Vec<Earlier<Rules>>,
}
#[derive(Debug, Deserialize, Serialize)]
struct Choices {
    groups: Vec<Value>,
    presets: Vec<Value>,
    skins: Vec<Value>,
    paints: Vec<Value>,
    /// Why nobody gets a tattoo in this game, whatever the rules say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    no_paints: Option<String>,
    /// All kinds of looks with their names.
    kinds: Value,
}
#[derive(Debug, Deserialize, Serialize)]
struct Plan {
    rules: Vec<Value>,
    /// Mods without which the rules do nothing.
    needs: Vec<String>,
    problems: Vec<Value>,
    notes: Vec<String>,
    npcs: Vec<Person>,
    /// Files of the library that the mod also needs. The window does not need to know them.
    #[serde(default, skip_serializing)]
    files: Vec<Needed>,
}
#[derive(Debug, Deserialize)]
struct Needed {
    to: String,
    from: PathBuf,
}
#[derive(Debug, Deserialize, Serialize)]
struct Person {
    id: String,
    /// Of the same person, for a battle and so on.
    #[serde(default)]
    other_records: Vec<String>,
    name: String,
    /// None if the game decides it.
    #[serde(default)]
    woman: Option<bool>,
    /// The first of the groups that they are in. A program from before does not say it.
    #[serde(default)]
    group: Option<String>,
    /// The one that goes by their race.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    race: Option<String>,
    /// They can follow the player.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    follows: bool,
    /// How heavy they are, from 0 to 100. A program from before does not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    weight: Option<u8>,
    /// What they are, such as `cook`. A program from before does not say it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tags: Vec<String>,
    shape: Option<String>,
    /// If the game chooses one of several, one of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    example: Option<String>,
    skin: Option<String>,
    paints: Vec<String>,
    /// From where it is, or why there is none.
    shape_by: String,
    skin_by: String,
    /// Chance decided something of it for this one person.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    is_rolled: bool,
}

impl Choices {
    /// The program says from which file in Data something is, and Atrium knows whose file that is.
    fn name_mods(&mut self, ready: &Ready) {
        let files = ready.analysis.files.iter();
        let files: HashMap<_, _> = files.map(|file| (&*file.key, file)).collect();
        let all = [&mut self.presets, &mut self.skins, &mut self.paints];
        for one in all.into_iter().flatten().filter_map(Value::as_object_mut) {
            // The rules can name all that is from one file, so the window needs it too.
            let Some(path) = one.get("file").and_then(Value::as_str) else {
                continue;
            };
            let file = data_path(path).and_then(|(_, key)| files.get(&*key));
            let name = file.and_then(|file| ready.mods.get(&winner(file).variant_id));
            if let Some(name) = name {
                one.insert("mod".into(), name.clone().into());
            }
        }
    }
}

/// What the program looks at in Data: people and who dresses them, bodies with their presets, skins,
/// paints, and what is set for other mods that change people.
pub(crate) fn reads(key: &str) -> bool {
    let kind = key.rsplit_once('.').map_or("", |(_, kind)| kind);
    match key.split_once('/') {
        Some(("meshes", _)) => ["nif", "tri", "ini"].contains(&kind),
        Some(("textures", inside)) => {
            inside.starts_with("oskin/") || inside.starts_with("actors/character/")
        }
        // Some name the paints of their mod.
        Some(("scripts", _)) => kind == "pex",
        Some(("skse", _)) => ["dll", "ini", "json"].contains(&kind),
        Some(("calientetools", inside)) => inside.starts_with("bodyslide/"),
        _ => clothing::reads(key),
    }
}

/// Whether it is a texture for the skin of all men or women.
pub(crate) fn is_skin(key: &str) -> bool {
    let inside = key.strip_prefix("textures/actors/character/");
    let folder = inside.and_then(|inside| inside.split_once('/'));
    folder.is_some_and(|(folder, _)| folder.contains("male")) && key.ends_with(".dds")
}

/// A line for each skin texture of each mod, from the lowest to the highest priority: the mod, the
/// path in Data, and where the file is, or nothing if it is the one in Data.
pub(crate) fn skins(analysis: &Analysis, mods: &HashMap<String, String>, blobs: &Path) -> String {
    let mut lists: HashMap<&str, String> = HashMap::new();
    for file in analysis.files.iter().filter(|file| is_skin(&file.key)) {
        for one in &file.providers {
            let place = if one.digest == winner(file).digest {
                PathBuf::new()
            } else {
                blobs.join(&one.digest)
            };
            let list = lists.entry(&one.variant_id).or_default();
            let name = &mods[&one.variant_id];
            let _ = writeln!(list, "{name}\t{}\t{}", one.path, place.display());
        }
    }
    let all = analysis.order.iter();
    all.filter_map(|id| lists.remove(&**id)).collect()
}

/// A line for each file that can have a tattoo: the path in Data, a tab, and what its mod is called.
/// Often only that says for whom they are.
pub(crate) fn mods(analysis: &Analysis, names: &HashMap<String, String>) -> String {
    let mut list = String::new();
    for file in &analysis.files {
        let has_tattoos = file.key.starts_with("textures/actors/character/");
        if !has_tattoos && !file.key.ends_with(".bsa") {
            continue;
        }
        if let Some(name) = names.get(&winner(file).variant_id) {
            let name = name.replace(char::is_control, " ");
            let _ = writeln!(list, "{}\t{name}", file.key);
        }
    }
    list
}

impl Store {
    /// By their variant IDs. No two mods have the same name.
    pub(crate) fn mod_names(&self) -> Result<HashMap<String, String>> {
        let mut all = self.0.prepare("SELECT id,name FROM variants")?;
        let all = all.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(all.collect::<rusqlite::Result<_>>()?)
    }

    /// What the rules do with the mods that are deployed, and what they can name.
    pub(crate) fn looks(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        mut rules: Rules,
    ) -> Result<Looks> {
        let people = self.people(&target.id)?;
        rules.people = Some(people.clone());
        let ready = self.ready_for(&PROGRAM, program.ok_or(MISSING)?, target, false)?;
        let (choices, written) = thread::scope(|scope| {
            let written = scope.spawn(|| {
                let adults = match rules.is_empty() {
                    true => plan_of(&ready, &rules)?.npcs,
                    false => Vec::new(),
                };
                write(&ready, &rules).map(|(plan, files)| (plan, files, adults))
            });
            let choices = ready.ask(ready.command("choices"));
            (choices, written.join())
        });
        let written = written.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        let (plan, files, adults) = written?;
        let (needed, saved) = self.compare_made(target, SUBJECT, files, LIST)?;
        // On another computer it came with a collection, and is no mod that Atrium made there.
        let brought = || {
            let (_, key) = data_path(LIST)?;
            let file = ready.analysis.files.iter().find(|file| file.key == key)?;
            let text = fs::read(self.1.join("blobs").join(&winner(file).digest)).ok()?;
            serde_json::from_slice(&text).ok()
        };
        let saved = saved.or_else(brought).map(|rules: Rules| Rules {
            people: None,
            ..rules
        });
        let mut choices: Choices = PROGRAM.parse(&choices?)?;
        choices.name_mods(&ready);
        Ok(Looks {
            needed,
            choices,
            plan,
            adults,
            saved,
            people_before: self.people_before(&target.id, SUBJECT)?,
            people,
            earlier: self.earlier_lists(SUBJECT, LIST, |rules: &mut Rules| rules.people = None)?,
        })
    }

    /// Pictures of tattoos by their textures, as the program names them.
    pub(crate) fn tattoo_pictures(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        textures: &[String],
    ) -> Result<Vec<Picture>> {
        let ready = self.ready_for(&PROGRAM, program.ok_or(MISSING)?, target, false)?;
        let folder = self.pictures()?;
        let list = ready.folder.path().join("textures.txt");
        fs::write(&list, textures.join("\n"))?;
        let mut command = Command::new(&ready.program);
        command.arg("picture").arg(&ready.data);
        command.arg(list).arg(&folder);
        command.arg("--over").arg(ready.folder.path().join(OVER));
        let mut all: Vec<Picture> = ready.parse(&ready.ask(command)?)?;
        for file in all.iter_mut().flat_map(|picture| &mut picture.file) {
            *file = in_window(&folder.join(&*file))?;
        }
        Ok(all)
    }

    /// The program covers each body before it gives anything away, so nothing here looks at it.
    pub(crate) fn shape_figures(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        shapes: &[Shape],
        turns: bool,
    ) -> Result<Value> {
        let ready = self.ready_for(&PROGRAM, program.ok_or(MISSING)?, target, false)?;
        let list = ready.folder.path().join("shapes.json");
        let text = serde_json::to_vec(shapes).map_err(|e| PROGRAM.failed(e.to_string()))?;
        fs::write(&list, text)?;
        let mut command = Command::new(&ready.program);
        command.arg(if turns { "figure" } else { "figures" });
        command.arg(&ready.data).arg(list);
        command.arg("--over").arg(ready.folder.path().join(OVER));
        ready.parse(&ready.ask(command)?)
    }

    /// What the engine did when Skyrim ran last, in the words of the program, and when that was.
    /// None if it was never in the game.
    pub(crate) fn looks_played(
        &self,
        program: Option<PathBuf>,
        places: &Places,
    ) -> Result<Option<Value>> {
        self.last_game(&PROGRAM, program.ok_or(MISSING), LOG, places)
    }

    /// What a program reads in a log of the last game. None if there is no such log.
    pub(crate) fn last_game(
        &self,
        helper: &'static Helper,
        program: Result<PathBuf>,
        log: &str,
        places: &Places,
    ) -> Result<Option<Value>> {
        let game = self.selected_game()?.filter(|game| game.valid);
        let (Some(game), Some(documents)) = (game, &places.documents) else {
            return Ok(None);
        };
        let settings = documents.join("My Games");
        let settings = settings.join(store_name(Path::new(&game.folder)));
        let log = settings.join("SKSE").join(log);
        let Ok(about) = fs::metadata(&log) else {
            return Ok(None);
        };
        let at = about.modified()?.duration_since(UNIX_EPOCH);
        let mut command = Command::new(program?);
        command.arg("played").arg(&log);
        let patience = Duration::from_secs(20);
        let answer = helper.ask(&mut command, &[0], &settings, patience)?;
        let mut answer: Value = helper.parse(&answer)?;
        answer["at"] = at.map_or(0, |at| at.as_millis() as u64).into();
        Ok(Some(answer))
    }

    /// Makes a mod of the files for these rules and turns it on in the profile, in place of the
    /// last one. Without rules the caller has to turn that one off.
    pub(crate) fn keep_looks(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        mut rules: Rules,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Kept> {
        crate::check(&self.0, target)?;
        rules.people = Some(self.people(&target.id)?);
        let reads = self.sees(&target.id, &OWN[2])?;
        let ready = self.ready_for(&PROGRAM, program.ok_or(MISSING)?, target, true)?;
        let (plan, files) = write(&ready, &rules)?;
        let needs = plan.map(|plan| plan.needs.join(". ")).unwrap_or_default();
        if !needs.is_empty() {
            return Err(Failure {
                code: "LOOKS_NEED_MOD",
                message: format!("This is not in the game folder: {needs}.").into(),
            });
        }
        let _guard = library::wait(&self.1, progress)?;
        crate::check(&self.0, target)?;
        let kept = self.keep_files(target, SUBJECT, files, progress)?;
        self.saw(&target.id, &OWN[2], reads.as_deref(), kept.on())?;
        Ok(kept)
    }
}

/// What the program says about these rules. It writes the files for them beside the list.
fn plan_of(ready: &Ready, rules: &Rules) -> Result<Plan> {
    let [list, output] = [LIST, "output"].map(|name| ready.folder.path().join(name));
    let text = serde_json::to_vec(rules).map_err(|e| PROGRAM.failed(e.to_string()))?;
    fs::write(&list, text)?;
    let mut command = ready.command("write");
    command.arg(&list).arg(&output).arg("--json");
    // It ends with 2 if something is not right, and says what.
    let said = ready.ask_fine(&mut command, &[0, 2]);
    let said = said.map_err(|failure| {
        let place = format!("{}: ", list.display());
        let Some(why) = failure.message.strip_prefix(&place) else {
            return failure;
        };
        // By these words the window knows that it helps to clear the list.
        PROGRAM.failed(format!(
            "Atrium cannot read your choices. Clear the list, then choose again or take back an \
             earlier one. The reason: {why}"
        ))
    })?;
    PROGRAM.parse(&said)
}

/// Who gets what, and the files for it by their keys. None of these without rules. If nobody gets
/// anything, the list has to be there for later, and the files still say who stays as they are.
fn write(ready: &Ready, rules: &Rules) -> Result<(Option<Plan>, Files)> {
    if rules.is_empty() {
        return Ok(Default::default());
    }
    let mut plan = plan_of(ready, rules)?;
    let [list, output] = [LIST, "output"].map(|name| ready.folder.path().join(name));
    let made = atrium_scan::list(&output, |_| false, |_| true);
    let made = made.map_err(|failure| Failure {
        code: failure.code,
        message: failure.message,
    })?;
    let mut files = Files::new();
    let mut add = |name: String, file: PathBuf| {
        if let Some((path, key)) = data_path(&name) {
            files.insert(key, (path, file, name, false));
        }
    };
    for (inside, entries) in &made.folders {
        for entry in entries.iter().filter(|entry| !entry.link) {
            let name = format!("{inside}/{}", entry.name);
            let name = name.trim_start_matches('/').to_owned();
            let file = output.join(&name);
            add(name, file);
        }
    }
    add(LIST.to_owned(), list);
    // shortcut: the mod is made from copies of them, although the library has them. If saving is
    // ever slow, `make_version` can leave them where they are.
    for Needed { to, from } in std::mem::take(&mut plan.files) {
        add(to.replace('\\', "/"), from);
    }
    Ok((Some(plan), files))
}

/// Which program it is, and which part for the game is beside it. A newer Atrium brings others, and
/// looks and clothes have to be made again with them. The looks leave that part out before Skyrim
/// 1.6.1170, so for them the game can become too old or new enough too.
pub(crate) fn edition(program: Option<PathBuf>, skyrim: Option<&str>) -> String {
    let too_old = skyrim.is_some_and(|version| {
        let numbers = version.split('.').map_while(|number| number.parse().ok());
        numbers.collect::<Vec<u32>>() < vec![1, 6, 1170]
    });
    let all = program.map(|program| [program.with_file_name("AtriumLooks.dll"), program]);
    let about = |file: PathBuf| {
        let file = fs::metadata(file).ok()?;
        Some(format!("{} {:?}\n", file.len(), file.modified().ok()))
    };
    let mut all: String = all.into_iter().flatten().filter_map(about).collect();
    if too_old {
        all += "without our part for the game\n";
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        plugins::tests::{plugin, World},
        read_rows,
        runs::Made,
    };
    use serde_json::json;

    const TEXT: &str = "SKSE/Plugins/AtriumLooks.txt";
    const RACEMENU: &str = "SKSE/Plugins/skee64.dll";

    fn stand_in() -> Option<PathBuf> {
        crate::helper::stand_in("atrium-looks")
    }
    fn deploy(world: &mut World) {
        let target = Some(world.target());
        let plan = world.store.preview_deployment(target, |_| true).unwrap();
        assert_eq!(plan.blockers.len(), 0, "{:?}", plan.blockers);
        world.store.apply_deployment(&plan.id, |_| true).unwrap();
    }
    fn data(world: &World) -> PathBuf {
        world.dir.path().join("Skyrim Special Edition/Data")
    }
    /// Two mods with a skin, and RaceMenu.
    fn world() -> World {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
        world.store.choose_game().unwrap();
        world.add("RaceMenu", &[(RACEMENU, b"made up")]);
        for name in ["Fair", "Rough"] {
            let file = format!("{name}.esp");
            world.add(name, &[(&file, &plugin(0, &["Skyrim.esm"]))]);
        }
        deploy(&mut world);
        world
    }
    fn rules(rules: Value) -> Rules {
        serde_json::from_value(rules).unwrap()
    }
    fn copy(of: &Rules) -> Rules {
        rules(json!(of))
    }
    fn guards() -> Rules {
        let guards = json!({ "name": "Guards", "presets": ["Slim"], "skins": ["*"], "paints": [] });
        rules(json!({ "rules": [guards] }))
    }
    fn ask(world: &mut World, rules: &Rules) -> Result<Value> {
        // The window can have an old revision.
        let target = Target {
            revision: 0,
            ..world.target()
        };
        Ok(json!(world.store.looks(
            stand_in(),
            &target,
            copy(rules)
        )?))
    }
    fn keep(world: &mut World, rules: &Rules) -> Result<Kept> {
        let target = world.target();
        let store = &mut world.store;
        let kept = store.keep_looks(stand_in(), &target, copy(rules), &mut |_| true)?;
        if matches!(kept.made, Made::Added | Made::Updated) {
            world.rows = read_rows(&world.store.0, &target.id).unwrap();
            world.saved();
        }
        Ok(kept)
    }

    #[test]
    fn rules_become_a_mod_with_looks() {
        let mut world = world();
        let none = ask(&mut world, &Rules::default()).unwrap();
        assert_eq!(
            (&none["needed"], &none["plan"], &none["saved"]),
            (&json!(false), &Value::Null, &Value::Null)
        );
        // Each person is there before anybody has a look.
        let first = &none["adults"][0];
        assert_eq!(
            (&first["name"], &first["shape"]),
            (&json!("First of the Guards"), &Value::Null)
        );
        assert_eq!(ask(&mut world, &guards()).unwrap().get("adults"), None);
        let farmers = json!({ "name": "Farmers", "npcs": 2, "women": 1, "men": 1 });
        assert_eq!(none["groups"][1], farmers);
        let rough = json!({
            "name": "Rough", "sexes": ["female"], "fits": true, "mod": "Rough", "file": "Rough.esp",
            "kind": "light", "by": ["its colour"]
        });
        assert_eq!(none["skins"][1], rough);
        assert_eq!(none["presets"][0]["mod"], "Fair");
        assert_eq!(none["no_paints"], "Not in this game");
        // Nobody knows from where it is.
        let leaf = json!({
            "name": "Leaf", "places": ["hands"], "sexes": ["female"], "fits": true,
            "texture": "textures\\leaf.dds", "file": "Not there.esp",
            "kind": "tattoos/hands/plants", "by": ["its name"]
        });
        assert_eq!(none["paints"][0], leaf);
        assert_eq!(none["kinds"]["names"]["plants"], "Flowers and plants");

        let all = ask(&mut world, &guards()).unwrap();
        assert_eq!(all["needed"], true);
        let first = json!({
            "id": "0xFirst~Guards.esp", "other_records": ["0xSecond~Guards.esp"],
            "name": "First of the Guards", "group": "Guards", "tags": ["guard", "nord"], "woman": true,
            "shape": "Slim", "example": "Slim", "shape_by": "by a rule",
            "skin": "Fair, Rough", "skin_by": "by a rule", "paints": [], "is_rolled": true
        });
        assert_eq!(all["plan"]["npcs"][0], first);
        // Only looking changes nothing.
        assert_eq!(read_rows(&world.store.0, "default").unwrap(), world.rows);

        let kept = keep(&mut world, &guards()).unwrap();
        assert_eq!((&*kept.name, kept.made), ("Looks Output", Made::Added));
        deploy(&mut world);
        let text = fs::read_to_string(data(&world).join(TEXT)).unwrap();
        assert!(text.contains("Fair, Rough"), "{text}");
        // A copy of the profile has no rules in its window yet, but the mod knows them.
        let copy = ask(&mut world, &Rules::default()).unwrap();
        assert_eq!(copy["saved"], json!(guards()));
        assert_eq!(ask(&mut world, &guards()).unwrap()["needed"], false);
        assert_eq!(keep(&mut world, &guards()).unwrap().made, Made::Same);

        // Other rules, or other mods, take the place of the last ones.
        let everybody = rules(json!({ "everybody": true, "rules": [] }));
        let heights = json!({ "rules": [], "heights": 7, "without": { "skins": ["Rough"] } });
        let heights = rules(heights);
        assert_eq!(ask(&mut world, &heights).unwrap()["needed"], true);
        assert_eq!(keep(&mut world, &heights).unwrap().made, Made::Updated);
        deploy(&mut world);
        let now = ask(&mut world, &Rules::default()).unwrap();
        assert_eq!(now["saved"], json!(heights));
        assert_eq!(now["saved"]["without"]["skins"][0], "Rough");
        let all = json!(everybody);
        for new in [
            "heights", "without", "shares", "old", "work", "again", "types",
        ] {
            assert!(all.get(new).is_none(), "{new}");
        }
        let shares = json!({ "start": "natural", "women": { "paints": { "Tattoos/Arms": 10 } } });
        let general = json!({ "everybody": true, "rules": [], "player": null, "shares": shares, "old": true, "work": true, "again": { "0x1A~A.esp": 2 }, "heights": true,
            "types": { "presets": { "Slim": { "kind": "curvy", "for": "" } } } });
        assert_eq!(json!(rules(general.clone())), general);
        assert_eq!(ask(&mut world, &everybody).unwrap()["needed"], true);
        assert_eq!(keep(&mut world, &everybody).unwrap().made, Made::Updated);
        assert_eq!(world.rows.len(), 4);
        world.rows[1].enabled = false;
        world.save();
        deploy(&mut world);
        assert_eq!(ask(&mut world, &everybody).unwrap()["needed"], true);
        assert_eq!(keep(&mut world, &everybody).unwrap().made, Made::Updated);
        // Each list that was saved is still there once.
        let now = ask(&mut world, &Rules::default()).unwrap();
        let earlier = now["earlier"].as_array().unwrap();
        let lists: Vec<_> = earlier.iter().map(|one| &one["rules"]).collect();
        assert_eq!(lists, [&all, &json!(heights), &json!(guards())]);
    }

    #[test]
    fn a_tattoo_is_for_whom_its_mod_says() {
        let mut world = world();
        for (name, file) in [("Ink CBBE", "Rose"), ("Ink for HIMBO", "Anchor")] {
            let file = format!("textures/actors/character/ink/{file}.dds");
            world.add(name, &[(&file, name.as_bytes())]);
        }
        deploy(&mut world);
        let now = ask(&mut world, &Rules::default()).unwrap();
        let paints = now["paints"].as_array().unwrap()[1..].iter();
        let whose: Vec<_> = paints
            .map(|one| json!([one["name"], one["sexes"][0], one["mod"]]))
            .collect();
        let anchor = json!(["anchor", "male", "Ink for HIMBO"]);
        assert_eq!(whose, [anchor, json!(["rose", "female", "Ink CBBE"])]);
    }

    #[test]
    fn a_newer_part_for_the_game_is_a_change() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("atrium-looks");
        let now = || edition(Some(program.clone()), None);
        assert_eq!(edition(None, Some("1.6.1170.0")), "");
        assert_eq!(edition(None, Some("1.7.104.0")), "");
        assert_ne!(edition(None, Some("1.6.640.0")), "");
        assert_ne!(edition(None, Some("1.5.97.0")), "");
        fs::write(&program, "one").unwrap();
        let alone = now();
        fs::write(folder.path().join("AtriumLooks.dll"), "one").unwrap();
        let both = now();
        assert!(!alone.is_empty() && both != alone && now() == both);
        fs::write(folder.path().join("AtriumLooks.dll"), "another").unwrap();
        assert_ne!(now(), both);
    }

    #[test]
    fn who_never_changes_belongs_to_the_profile() {
        let mut world = world();
        let nobody = json!({ "never": [], "followers": false });
        assert_eq!(ask(&mut world, &guards()).unwrap()["people"], nobody);
        keep(&mut world, &guards()).unwrap();
        deploy(&mut world);
        assert_eq!(ask(&mut world, &guards()).unwrap()["needed"], false);

        let first = "0xFirst~Guards.esp";
        let both = || vec![first.to_owned(), "0xSecond~Guards.esp".to_owned()];
        let id = world.target().id;
        world.store.never_change(&id, both(), true).unwrap();
        world.store.followers_too(&id, true).unwrap();
        world
            .store
            .never_change(&id, both()[1..].to_vec(), false)
            .unwrap();
        let now = ask(&mut world, &guards()).unwrap();
        let people = json!({ "never": [first], "followers": true });
        assert_eq!((&now["people"], &now["needed"]), (&people, &json!(true)));
        assert_eq!(now["people_before"], nobody);
        let npcs = &now["plan"]["npcs"];
        assert_eq!(npcs[0]["shape"], Value::Null);
        assert_eq!(npcs[1]["shape"], "Slim");

        // The list has it for another PC, and the window does not get it as a rule.
        keep(&mut world, &guards()).unwrap();
        deploy(&mut world);
        let now = ask(&mut world, &guards()).unwrap();
        assert_eq!(now["needed"], false);
        assert_eq!(now["saved"], json!(guards()));
        let text = fs::read_to_string(data(&world).join(LIST)).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap()["people"],
            people
        );
        assert_eq!(now["people_before"], Value::Null);
        world.store.0.execute("DELETE FROM people", []).unwrap();
        assert_eq!(ask(&mut world, &guards()).unwrap()["people"], people);

        // A copy of the profile has a record of its own.
        world.store.never_change(&id, both(), true).unwrap();
        let action = crate::Action::Create {
            name: "Copy".into(),
            source: Some(world.target()),
        };
        let copy = world.store.execute(action).unwrap().selected_id.unwrap();
        world.store.never_change(&id, both(), false).unwrap();
        assert_eq!(world.store.people(&copy).unwrap().never.len(), 2);
        assert_eq!(world.store.people(&id).unwrap().never.len(), 0);
    }

    #[test]
    fn the_card_says_what_is_saved_about_one_adult() {
        let mut world = world();
        let clothing = crate::helper::stand_in("atrium-clothing");
        let first = "0xFirst~Guards.esp";
        let card = |world: &mut World, clothing, looks, id| {
            let target = world.target();
            Ok::<_, Failure>(json!(world.store.person(clothing, looks, &target, id)?))
        };
        // Other mods and the game dress people without a list too.
        let before = card(&mut world, clothing.clone(), stand_in(), first).unwrap();
        assert_eq!(before["clothes"]["day"][0]["gives"]["name"], "Rags");
        assert_eq!(before["look"], Value::Null);
        // It is not deployed yet.
        keep(&mut world, &guards()).unwrap();
        let after = card(&mut world, clothing.clone(), stand_in(), first).unwrap();
        assert_eq!(after["clothes"], before["clothes"]);
        assert_eq!(after["look"]["shape"], "Slim");
        // What is pressed counts with the next save.
        let id = world.target().id;
        world
            .store
            .never_change(&id, vec![first.into()], true)
            .unwrap();
        let now = card(&mut world, None, stand_in(), first).unwrap();
        assert_eq!(
            (&now["clothes"], &now["look"]),
            (&Value::Null, &after["look"])
        );
        keep(&mut world, &guards()).unwrap();
        let now = card(&mut world, None, stand_in(), first).unwrap();
        assert_eq!(now["look"]["shape_by"], "you chose it");

        for (clothing, looks, code) in [
            (clothing.clone(), stand_in(), "CLOTHING"),
            (clothing, None, "CLOTHING"),
            (None, stand_in(), "LOOKS"),
        ] {
            let child = card(&mut world, clothing, looks, "0xChild~Guards.esp").unwrap_err();
            assert_eq!(child.code, code);
            assert!(child.message.contains("surely an adult"), "{child:?}");
        }
    }

    /// Which kind of tool this is, and what it works with.
    fn sum(world: &World) -> (Option<&'static str>, Option<String>) {
        let program = Path::new("atrium-looks.exe");
        world.store.tool_inputs(program, "default").unwrap()
    }

    #[test]
    fn it_should_run_again_if_what_it_reads_is_new() {
        let mut world = world();
        let mut last = sum(&world);
        assert_eq!(last.0, Some("looks"));
        for (file, counts) in [
            ("Names.bsa", true),
            ("Strings/Fair_English.STRINGS", true),
            ("Meshes/Fair/Robe_1.nif", true),
            ("Meshes/Fair/Robe.tri", true),
            ("Meshes/Fair/Robe.hkx", false),
            ("Textures/Fair/Robe.dds", false),
            ("Textures/OSkin/Fair/femalebody_1.dds", true),
            ("Textures/Actors/Character/Female/femalebody_1.dds", true),
            ("Scripts/Fair.pex", true),
            ("Scripts/Source/Fair.psc", false),
            ("Others_DISTR.ini", true),
            ("SKSE/Plugins/OBody/obody_includes/Fair.json", true),
            ("CalienteTools/BodySlide/SliderPresets/Fair.xml", true),
            ("Interface/Fair.swf", false),
        ] {
            world.add(&file.replace('/', " "), &[(file, b"new")]);
            let next = sum(&world);
            assert_eq!(next != last, counts, "{file}");
            last = next;
        }
    }

    /// Two mods with the same file, so the game folder only has that of one.
    #[test]
    fn a_skin_that_loses_gets_a_place_of_its_own() {
        const BODY: &str = "textures/Actors/Character/Female/femalebody_1.dds";
        const OTHER: &str = "textures/Actors/Character/Overlays/female.dds";
        let mut world = world();
        world.add("Pale", &[(BODY, b"pale"), (OTHER, b"other")]);
        world.add(
            "Rosy",
            &[
                (BODY, b"rosy"),
                (OTHER, b"another"),
                ("Fair.esp", &plugin(0, &["Skyrim.esm"])),
            ],
        );
        let before = sum(&world);
        let both =
            json!({ "name": "Guards", "presets": [], "skins": ["Pale", "Rosy"], "paints": [] });
        let both = rules(json!({ "rules": [both] }));
        let now = ask(&mut world, &both).unwrap();
        let pale = json!({
            "name": "Pale", "sexes": ["female"], "fits": true, "mod": "Pale", "kind": "light",
            "by": ["its colour"]
        });
        assert_eq!(now["skins"][2], pale);
        assert_eq!(now["plan"].get("files"), None);
        // Its file won until now.
        assert_eq!(now["presets"][0]["mod"], "Rosy");
        keep(&mut world, &both).unwrap();
        deploy(&mut world);
        // That of the other one is there already, where it always was.
        let looks = data(&world).join("textures/atrium looks");
        let folders = fs::read_dir(&looks).unwrap();
        let folders: Vec<_> = folders.map(|one| one.unwrap().file_name()).collect();
        assert_eq!(folders, ["Pale"]);
        let mut files = fs::read_dir(looks.join("Pale")).unwrap();
        let file = files.next().unwrap().unwrap().path();
        assert_eq!(fs::read(file).unwrap(), b"pale");
        assert!(files.next().is_none());
        assert_eq!(fs::read(data(&world).join(BODY)).unwrap(), b"rosy");
        assert_eq!(ask(&mut world, &both).unwrap()["needed"], false);
        // What this tool made is no reason to run it again.
        assert_eq!(sum(&world), before);

        // One more below them, which loses too.
        world.add("Dark", &[(BODY, b"dark")]);
        world.rows.rotate_right(1);
        world.save();
        assert_ne!(sum(&world), before);
        let now = ask(&mut world, &both).unwrap();
        let skins = now["skins"].as_array().unwrap().iter();
        let names: Vec<_> = skins.map(|skin| skin["name"].as_str().unwrap()).collect();
        assert_eq!(names[2..], ["Dark", "Pale", "Rosy"]);

        // A tool can make such a file too, and our own mod has the part in the game.
        let before = sum(&world);
        let made = world.dir.path().join("made");
        fs::write(&made, "made").unwrap();
        let files = [BODY, "SKSE/Plugins/AtriumLooks.dll"].map(|name| {
            let (path, key) = data_path(name).unwrap();
            (key, (path, made.clone(), name.into(), false))
        });
        let files = Files::from(files);
        let (target, store) = (world.target(), &mut world.store);
        store
            .keep_files(&target, "PGPatcher", files, &mut |_| true)
            .unwrap();
        assert_eq!(sum(&world), before);
    }

    #[test]
    fn it_sees_mods_before_they_are_deployed() {
        let mut world = world();
        world.add("Oak", &[("Oak.esp", &plugin(0, &["Skyrim.esm"]))]);
        world.rows[1].enabled = false;
        world.save();
        let now = ask(&mut world, &guards()).unwrap();
        let skins = now["skins"].as_array().unwrap().iter();
        let names: Vec<_> = skins.map(|skin| skin["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Rough", "Oak"]);
        assert_eq!(now["plan"]["npcs"][0]["skin"], "Rough, Oak");
    }

    #[test]
    fn it_says_what_the_last_game_did() {
        let world = world();
        let documents = world.dir.path().join("Documents");
        let places = Places {
            documents: Some(documents.clone()),
            ..Places::default()
        };
        assert!(world.store.looks_played(None, &places).unwrap().is_none());
        let folder = documents.join("My Games/Skyrim Special Edition/SKSE");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(LOG), "Anna\nBert\n").unwrap();
        let played = world.store.looks_played(stand_in(), &places).unwrap();
        let played = played.unwrap();
        assert_eq!(played["people"], 2);
        assert!(played["at"].as_u64().unwrap() > 1_700_000_000_000);
    }

    #[test]
    fn shapes_have_figures() {
        let mut world = world();
        let (target, shape) = (world.target(), |name: &str| Shape {
            name: name.into(),
            sex: "female".into(),
            file: "Fair.ESP".into(),
            weight: None,
        });
        let mut light = shape("Slim");
        light.weight = Some(30);
        let shapes = [shape("Slim"), light, shape("Gone")];
        let mut ask = |turns| {
            let all = world
                .store
                .shape_figures(stand_in(), &target, &shapes, turns);
            all.unwrap()
        };
        let pictures = ["Slim Fair.ESP", "Slim Fair.ESP 30"].map(|of| json!({ "picture": of }));
        assert_eq!(ask(false), json!([pictures[0], pictures[1], {}]));
        let model = json!({ "model": ["Slim", "", ""] });
        assert_eq!(ask(true), json!([model, model, {}]));
    }

    #[test]
    fn tattoos_have_pictures() {
        let mut world = world();
        let textures = ["textures\\leaf.dds", "textures\\gone.dds"];
        let (target, all) = (world.target(), textures.map(String::from));
        let pictures = world.store.tattoo_pictures(stand_in(), &target, &all);
        let (none, leaf) = (Value::Null, "data:image/png;base64,MA==");
        let expected = json!([
            { "texture": textures[0], "file": leaf, "why": none },
            { "texture": textures[1], "file": none, "why": "is not there" },
        ]);
        assert_eq!(json!(pictures.unwrap()), expected);
    }

    #[test]
    fn without_rules_it_says_which_mod_to_turn_off() {
        let mut world = world();
        let player = rules(json!({ "rules": [], "player": "Slim" }));
        let kept = keep(&mut world, &player).unwrap();
        assert_eq!(kept.made, Made::Added);
        deploy(&mut world);
        let none = Rules::default();
        assert_eq!(ask(&mut world, &none).unwrap()["needed"], true);
        let now = keep(&mut world, &none).unwrap();
        assert_eq!((now.made, &now.id), (Made::Nothing, &kept.id));

        // Nobody gets anything by this one. It waits until the mods are back.
        let nobody = json!({ "name": "Guards", "presets": [], "skins": [], "paints": [] });
        let nobody = rules(json!({ "rules": [nobody] }));
        assert_eq!(ask(&mut world, &nobody).unwrap()["needed"], true);
        assert_eq!(keep(&mut world, &nobody).unwrap().made, Made::Updated);
        deploy(&mut world);
        let now = ask(&mut world, &nobody).unwrap();
        assert_eq!(
            (&now["needed"], &now["saved"]),
            (&json!(false), &json!(nobody))
        );
    }

    #[test]
    fn a_list_that_came_with_a_collection_goes_on() {
        let mut world = world();
        let people = json!({ "never": ["0x1~Skyrim.esm"], "followers": true });
        let list = json!({ "rules": guards().rules, "people": people });
        let list = list.to_string();
        world.add("Looks of a friend", &[(LIST, list.as_bytes())]);
        deploy(&mut world);
        // Who never changes is a choice of the friend.
        let now = ask(&mut world, &Rules::default()).unwrap();
        assert_eq!(
            (&now["saved"], &now["needed"]),
            (&json!(guards()), &json!(false))
        );
        assert_eq!(now["people"]["never"], json!([]));

        // From the first save on, the own one counts.
        assert_eq!(ask(&mut world, &guards()).unwrap()["needed"], true);
        let mut own = guards();
        own.rules[0]["presets"] = json!(["Old"]);
        keep(&mut world, &own).unwrap();
        let now = ask(&mut world, &own).unwrap();
        assert_eq!(
            (&now["saved"], &now["needed"]),
            (&json!(own), &json!(false))
        );
    }

    #[test]
    fn it_says_why_nobody_can_have_a_look() {
        let mut world = world();
        let target = world.target();
        let gone = world.store.looks(None, &target, guards()).unwrap_err();
        assert_eq!(gone.code, "NO_LOOKS_PROGRAM");
        let refuse = data(&world).join("refuse");
        fs::write(&refuse, "").unwrap();
        let refused = ask(&mut world, &guards()).unwrap_err();
        let said = "There is a file refuse.";
        assert_eq!((refused.code, &*refused.message), ("LOOKS", said));
        fs::remove_file(refuse).unwrap();
        // Nobody has to see where the list was for a moment.
        let mut never = guards();
        never.rules[0]["chance"] = json!(0);
        let refused = ask(&mut world, &never).unwrap_err().message.to_string();
        assert!(refused.starts_with("Atrium cannot read your choices. "));
        assert!(refused.ends_with(" The reason: The rule \"Guards\" has no chance."));

        world.rows[0].enabled = false;
        world.save();
        deploy(&mut world);
        let need = "RaceMenu, which Atrium looks needs";
        let plan = &ask(&mut world, &guards()).unwrap()["plan"];
        assert_eq!(plan["needs"], json!([need]));
        assert_eq!(plan["problems"][0]["lines"], json!([need]));
        let refused = keep(&mut world, &guards()).unwrap_err();
        let said = format!("This is not in the game folder: {need}.");
        assert_eq!(
            (refused.code, &*refused.message),
            ("LOOKS_NEED_MOD", &*said)
        );
        // Taking the looks away needs no such mod.
        let kept = keep(&mut world, &Rules::default()).unwrap();
        assert_eq!(kept.made, Made::Nothing);

        let old = world.target();
        world.save();
        let store = &mut world.store;
        let stale = store.keep_looks(stand_in(), &old, guards(), &mut |_| true);
        assert_eq!(stale.unwrap_err().code, "STALE_PROFILE");
    }
}
