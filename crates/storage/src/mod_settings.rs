//! The settings of mods, which the program `atrium-settings` reads and writes. It is not a part of
//! Atrium. Without it, the page for them is not there.
use crate::{
    check,
    events::now,
    helper::{inside, Helper},
    launcher::is_regular,
    library,
    path_key::fold,
    preview::{self, Analysis, Provider},
    read_rows,
    runs::Gathered,
    unpack, Failure, Inspect, Result, Store, Target,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

pub(crate) const PROGRAM: Helper = Helper {
    file: "atrium-settings",
    called: "The settings program",
    code: "MOD_SETTINGS",
};
const MISSING: Failure = Failure::new(
    "NO_SETTINGS_PROGRAM",
    "The program for the settings of mods is not beside Atrium.",
);
/// A list of 27,000 settings takes it half a second.
const PATIENCE: Duration = Duration::from_secs(30);
/// What the record calls the files of a mod with settings, however somebody names the mod.
const SAVED: &str = "Settings that were changed in Atrium";

/// A mod with changed settings.
#[derive(Debug, Serialize)]
pub struct SettingsMod {
    name: String,
    files: usize,
    /// Files that are not in it, because others must not get what is in them.
    private: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ModSettings {
    mods: Vec<Mod>,
    /// Files that cannot be read, and why.
    problems: Vec<String>,
}
#[derive(Debug, Deserialize, Serialize)]
struct Mod {
    name: String,
    title: String,
    pages: Vec<Page>,
    /// No mod brought the file with the settings, so a deployment leaves it where it is.
    #[serde(default)]
    shared: bool,
}
#[derive(Debug, Deserialize, Serialize)]
struct Page {
    title: String,
    settings: Vec<Setting>,
}
#[derive(Debug, Deserialize, Serialize)]
struct Setting {
    id: String,
    place: String,
    value: Value,
    default: Value,
    /// Only the page needs to know these.
    #[serde(flatten)]
    rest: Map<String, Value>,
}
impl Mod {
    /// Whether these are from the file of an SKSE plugin, which has no menu that names them.
    fn is_plugin(&self) -> bool {
        let mut all = self.pages.iter().flat_map(|page| &page.settings);
        all.next().is_some_and(|setting| setting.place == "plugin")
    }
    fn file(&self) -> String {
        let name = self.name.to_lowercase();
        match self.is_plugin() {
            true => format!("skse/plugins/{name}"),
            false => format!("mcm/settings/{name}.ini"),
        }
    }
}

impl Store {
    /// The settings of all mods, as they are in the folder with the files of this profile.
    pub(crate) fn mod_settings(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
    ) -> Result<ModSettings> {
        let program = program.ok_or(MISSING)?;
        let data = self.deployed_data(&target.id, false)?;
        let mut all = list(&program, &data)?;
        let mut managed = self.0.prepare(
            "SELECT EXISTS(SELECT 1 FROM managed_files WHERE path_key IN (?1,'data/'||?1))",
        )?;
        for one in &mut all.mods {
            one.shared = !managed.query_row([one.file()], |r| r.get(0))?;
        }
        drop(managed);
        if all.mods.iter().any(Mod::is_plugin) {
            self.name_plugins(&program, target, &mut all.mods)?;
        }
        Ok(all)
    }

    /// Changes a setting, or takes back what the mod had there if there is no value.
    pub(crate) fn set_mod_setting(
        &self,
        program: Option<PathBuf>,
        target: &Target,
        [name, id]: [&str; 2],
        value: Option<&str>,
    ) -> Result<()> {
        let program = program.ok_or(MISSING)?;
        let _guard = library::lock(&self.1)?;
        let data = self.deployed_data(&target.id, true)?;
        let what = [if value.is_some() { "set" } else { "reset" }];
        let rest = [name, id].into_iter().chain(value);
        run(&program, &what, &data, rest, PATIENCE).map(drop)
    }

    /// Makes a mod of all settings that are not as the mods brought them, so that a collection can
    /// have them. From the next deployment on, this profile has its own.
    pub(crate) fn save_mod_settings(
        &mut self,
        target: &Target,
        progress: &mut unpack::Report<'_>,
    ) -> Result<SettingsMod> {
        let analysis = self.checked(target)?;
        let _guard = library::wait(&self.1, progress)?;
        check(&self.0, target)?;
        let data = self.deployed_data(&target.id, true)?;
        let saved = self.saved_settings()?;
        let brought = brought(&analysis, &saved);
        let (mut files, mut private) = (BTreeMap::new(), Vec::new());
        for folder in ["MCM/Settings", "SKSE/Plugins"] {
            let inside = match fs::read_dir(data.join(folder)) {
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                inside => inside?,
            };
            for file in inside {
                let file = file?;
                let path = format!("{folder}/{}", file.file_name().to_string_lossy());
                let key = fold(&path);
                let file = file.path();
                if !is_settings(&key) || !is_regular(&file) {
                    continue;
                }
                let of_mod = brought.get(&*key).map(|winner| &winner.digest);
                if of_mod.is_some() && preview::digest(&file).as_ref() == of_mod {
                    continue;
                }
                if is_private(&String::from_utf8_lossy(&fs::read(&file)?)) {
                    private.push(path);
                } else {
                    files.insert(key, (path.clone(), file, path, false));
                }
            }
        }
        if files.is_empty() {
            return Err(Failure::new(
                "NO_CHANGED_SETTINGS",
                "All settings are as the mods brought them.",
            ));
        }
        private.sort();
        let rows = read_rows(&self.0, &target.id)?;
        let before = rows.iter().find_map(|row| saved.get(&row.variant_id));
        let sql = "SELECT 'Settings of ' || name FROM profiles WHERE id=?1";
        let name = match before {
            Some(name) => name.clone(),
            None => self.0.query_row(sql, [&target.id], |r| r.get(0))?,
        };
        let made = SettingsMod {
            name: name.clone(),
            files: files.len(),
            private,
        };
        let mut event = self.2.begin("capture", &name, Some(target));
        let from = Gathered {
            name,
            filename: SAVED.into(),
            time: now(),
            asked: true,
            // The files that are there stay the user's own, so other profiles keep them.
            game: false,
        };
        let done = self.make_version(from, files, Some(target), progress);
        if let Ok(done) = &done {
            event.detail("variantId", done.variant_id.as_str());
        }
        event.end(done)?;
        Ok(made)
    }

    fn checked(&mut self, target: &Target) -> Result<Analysis> {
        let request = Inspect {
            target: target.clone(),
            draft: None,
        };
        Ok(self.inspect(request, None)?.analysis.unwrap_or_default())
    }

    /// The names of all mods with settings that Atrium made, by the ID of the version.
    fn saved_settings(&self) -> Result<HashMap<String, String>> {
        let sql = "SELECT v.id,v.name FROM variants v JOIN archives a ON a.variant_id=v.id
                   WHERE a.filename=?1";
        let mut find = self.0.prepare(sql)?;
        let all = find.query_map([SAVED], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(all.collect::<rusqlite::Result<_>>()?)
    }

    /// Files of SKSE plugins do not say which mod they are from or what was in them at first. The
    /// library knows both.
    fn name_plugins(&mut self, program: &Path, target: &Target, mods: &mut [Mod]) -> Result<()> {
        let analysis = self.checked(target)?;
        let saved = self.saved_settings()?;
        let folder = tempfile::tempdir()?;
        let plugins = folder.path().join("SKSE/Plugins");
        fs::create_dir_all(&plugins)?;
        let mut from: HashMap<String, &Provider> = HashMap::new();
        for (key, winner) in brought(&analysis, &saved) {
            let Some(name) = key.strip_prefix("skse/plugins/") else {
                continue;
            };
            from.insert(name.to_owned(), winner);
            // One that the library has lost has no default either.
            let _ = fs::copy(
                self.1.join("blobs").join(&winner.digest),
                plugins.join(name),
            );
        }
        let first = list(program, folder.path())?;
        let mut defaults = HashMap::new();
        for one in first.mods {
            let name = one.name.to_lowercase();
            for setting in one.pages.into_iter().flat_map(|page| page.settings) {
                defaults.insert((name.clone(), setting.id), setting.value);
            }
        }
        let mut names = HashMap::new();
        for variant in from.values().map(|winner| &winner.variant_id) {
            let sql = "SELECT name FROM variants WHERE id=?1";
            let name: String = self.0.query_row(sql, [variant], |r| r.get(0))?;
            names.insert(variant, name);
        }
        let own = mods.iter_mut().filter(|one| one.is_plugin());
        for one in own {
            let name = one.name.to_lowercase();
            if let Some(winner) = from.get(&name) {
                let named = &names[&winner.variant_id];
                let same = |other: &&&Provider| other.variant_id == winner.variant_id;
                one.title = match from.values().filter(same).count() {
                    1 => named.clone(),
                    _ => format!("{named}: {}", one.title),
                };
            }
            for setting in one.pages.iter_mut().flat_map(|page| &mut page.settings) {
                if let Some(default) = defaults.remove(&(name.clone(), setting.id.clone())) {
                    setting.default = default;
                }
            }
        }
        Ok(())
    }
}

/// Whether the page shows the settings in this file.
fn is_settings(key: &str) -> bool {
    let (folder, name) = key.rsplit_once('/').unwrap_or_default();
    match folder {
        "mcm/settings" => name.ends_with(".ini") || name.ends_with(".json"),
        "skse/plugins" => name.ends_with(".ini") || name.ends_with(".toml"),
        _ => false,
    }
}

/// The settings as the mods brought them, by the path in Data. A mod that Atrium made of changed
/// settings brought none.
fn brought<'a>(
    analysis: &'a Analysis,
    saved: &HashMap<String, String>,
) -> HashMap<&'a str, &'a Provider> {
    let mut all = HashMap::new();
    for file in &analysis.files {
        let key = file.key.strip_prefix("data/").unwrap_or(&file.key);
        let others = file.providers.iter();
        let mut others = others.filter(|p| !saved.contains_key(&p.variant_id));
        let winner = others.clone().find(|p| p.variant_id == file.winner_id);
        if let Some(winner) = winner.or_else(|| others.next_back()) {
            if is_settings(key) {
                all.insert(key, winner);
            }
        }
    }
    all
}

/// Whether a file has a key or a password, or a folder with the name of the user.
fn is_private(text: &str) -> bool {
    let has = |text: &str, words: &[&str]| words.iter().any(|word| text.contains(word));
    text.lines().any(|line| {
        let line = line.trim_start().to_lowercase();
        let Some((key, value)) = line.split_once('=') else {
            return false;
        };
        let key = key.replace(['_', '-', ' '], "");
        let secret = ["apikey", "password", "passwort", "secret", "token"];
        let there = !value.trim().trim_matches('"').is_empty();
        let home = [r"\users\", "/users/", "/home/"];
        !line.starts_with([';', '#']) && (has(&key, &secret) && there || has(value, &home))
    })
}

fn list(program: &Path, data: &Path) -> Result<ModSettings> {
    let text = run(program, &["list"], data, [], PATIENCE)?;
    let mut all: ModSettings = PROGRAM.parse(&text)?;
    for problem in &mut all.problems {
        *problem = inside(data, problem);
    }
    Ok(all)
}

/// What the program says. If it refuses, the failure has its reason.
fn run<'a>(
    program: &Path,
    what: &[&str],
    data: &Path,
    rest: impl IntoIterator<Item = &'a str>,
    patience: Duration,
) -> Result<Vec<u8>> {
    let mut command = Command::new(program);
    command.args(what).arg(data).args(rest);
    PROGRAM.ask(&mut command, &[0], data, patience)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{plugins::tests::World, Action};
    use serde_json::json;
    use std::time::Instant;

    /// `examples/atrium-settings.rs`
    fn stand_in() -> Option<PathBuf> {
        crate::helper::stand_in("atrium-settings")
    }
    fn deploy(world: &mut World, target: Option<Target>) {
        let plan = world.store.preview_deployment(target, |_| true).unwrap();
        world.store.apply_deployment(&plan.id, |_| true).unwrap();
    }
    fn data(world: &World) -> PathBuf {
        world.dir.path().join("Skyrim Special Edition/Data")
    }
    /// A mod with two plugins, one with a menu, and a menu that saved its settings by itself.
    fn world() -> World {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", b"made up")]);
        world.store.choose_game().unwrap();
        let lamps: [(&str, &[u8]); 2] = [
            ("SKSE/Plugins/Lamp.ini", b"bOn=1\nfSize=2"),
            ("SKSE/Plugins/Deep/Not.ini", b"iNot=1"),
        ];
        world.add("Lamps", &lamps);
        let two: [(&str, &[u8]); 2] = [
            ("SKSE/Plugins/Rain.ini", b"iDrops=3"),
            ("SKSE/Plugins/Snow.ini", b"iFlakes=4"),
        ];
        world.add("Weather", &two);
        world.add("Oak", &[("MCM/Settings/Oak.ini", b"bLeaves=1")]);
        let target = world.target();
        deploy(&mut world, Some(target));
        fs::write(data(&world).join("MCM/Settings/Ash.ini"), "bLeaves=0").unwrap();
        world
    }
    fn ask(world: &mut World) -> Value {
        let target = world.target();
        json!(world.store.mod_settings(stand_in(), &target).unwrap())
    }
    fn set(world: &World, name: &str, id: &str, value: Option<&str>) -> Result<()> {
        let target = world.target();
        let store = &world.store;
        store.set_mod_setting(stand_in(), &target, [name, id], value)
    }

    #[test]
    fn plugins_have_the_name_and_the_first_settings_of_their_mod() {
        let mut world = world();
        set(&world, "Lamp.ini", "fSize", Some("9")).unwrap();
        let all = ask(&mut world);
        let mods = all["mods"].as_array().unwrap();
        let told = mods.iter().map(|one| {
            let settings = &one["pages"][0]["settings"][0];
            json!([one["title"], one["shared"], settings["default"]])
        });
        // The stand-in says that the default of a menu is 1.
        let expected = json!([
            ["Ash", true, "1"],
            ["Oak", false, "1"],
            ["Lamps", false, "1"],
            ["Weather: Rain", false, "3"],
            ["Weather: Snow", false, "4"]
        ]);
        assert_eq!(json!(told.collect::<Vec<_>>()), expected);
        let size = &mods[2]["pages"][0]["settings"][1];
        let expected = json!({
            "id": "fSize", "group": "", "title": "fSize", "help": "", "place": "plugin",
            "kind": "text", "value": "9", "default": "2"
        });
        assert_eq!(*size, expected);
        // A file that a plugin wrote by itself has neither.
        fs::write(data(&world).join("SKSE/Plugins/Moss.ini"), "iAge=1").unwrap();
        let all = ask(&mut world);
        let moss = all["mods"].as_array().unwrap().iter();
        let moss = moss.clone().find(|one| one["name"] == "Moss.ini").unwrap();
        assert_eq!(moss["shared"], true);
        assert_eq!(moss["pages"][0]["settings"][0]["default"], Value::Null);
    }

    #[test]
    fn a_change_stays_with_the_profile() {
        let mut world = world();
        let lamp = data(&world).join("SKSE/Plugins/Lamp.ini");
        set(&world, "Lamp.ini", "fSize", Some("a \"b\" %PATH% & c")).unwrap();
        let changed = "bOn=1\nfSize=a \"b\" %PATH% & c";
        assert_eq!(fs::read_to_string(&lamp).unwrap(), changed);
        let target = world.target();
        deploy(&mut world, None);
        assert!(!lamp.exists());
        deploy(&mut world, Some(target));
        assert_eq!(fs::read_to_string(&lamp).unwrap(), changed);
        // Nor does it get into the library.
        assert_eq!(
            ask(&mut world)["mods"][2]["pages"][0]["settings"][1]["default"],
            "2"
        );
        set(&world, "Oak", "bLeaves", Some("0")).unwrap();
        set(&world, "Oak", "bLeaves", None).unwrap();
        let oak = fs::read_to_string(data(&world).join("MCM/Settings/Oak.ini"));
        assert_eq!(oak.unwrap(), "bLeaves=1");
    }

    fn save(world: &mut World) -> Result<Value> {
        let target = world.target();
        let made = world.store.save_mod_settings(&target, &mut |_| true)?;
        world.saved();
        Ok(json!(made))
    }
    #[test]
    fn changed_settings_become_a_mod_of_the_profile() {
        let mut world = world();
        let ash = data(&world).join("MCM/Settings/Ash.ini");
        let lamp = data(&world).join("SKSE/Plugins/Lamp.ini");
        let read = |file: &Path| fs::read_to_string(file).unwrap();
        let other = Action::Create {
            name: "Other".into(),
            source: Some(world.target()),
        };
        let other = world.store.execute(other).unwrap().selected_id.unwrap();
        set(&world, "Lamp.ini", "fSize", Some("9")).unwrap();
        let made = save(&mut world).unwrap();
        let expected = json!({ "name": "Settings of Default", "files": 2, "private": [] });
        assert_eq!(made, expected);
        let files = |world: &World| {
            let rows = read_rows(&world.store.0, "default").unwrap();
            let last = rows.last().unwrap();
            assert!(last.enabled);
            let files = world.store.list_files(&last.variant_id).unwrap();
            let files: Vec<_> = files.into_iter().map(|file| file.path).collect();
            (rows.len(), files)
        };
        let both = ["MCM/Settings/Ash.ini", "SKSE/Plugins/Lamp.ini"].map(String::from);
        assert_eq!(files(&world), (4, both.to_vec()));
        // The mod that brought a file still gives it its name and its defaults.
        let lamps = |world: &mut World| {
            let all = ask(world);
            let one = &all["mods"][2];
            let size = &one["pages"][0]["settings"][1];
            json!([one["title"], size["value"], size["default"]])
        };
        assert_eq!(lamps(&mut world), json!(["Lamps", "9", "2"]));
        let target = world.target();
        deploy(&mut world, Some(target));
        assert_eq!(lamps(&mut world), json!(["Lamps", "9", "2"]));
        assert_eq!(ask(&mut world)["mods"][0]["shared"], false);

        // Later changes make a newer version of the same mod, also with another name.
        let sql = "UPDATE variants SET name='Mine' WHERE id LIKE 'made-%'";
        world.store.0.execute(sql, []).unwrap();
        set(&world, "Lamp.ini", "fSize", Some("7")).unwrap();
        fs::write(&ash, "bLeaves=5").unwrap();
        assert_eq!(save(&mut world).unwrap()["name"], "Mine");
        assert_eq!(files(&world), (4, both.to_vec()));
        let target = world.target();
        deploy(&mut world, Some(target));
        assert_eq!(
            (read(&lamp), read(&ash)),
            ("bOn=1\nfSize=7".into(), "bLeaves=5".into())
        );

        // Another profile starts with the last settings that no mod brought. From then on, each
        // has its own.
        let there = |world: &World| {
            let data = data(world);
            [data.join("SKSE/Plugins/Lamp.ini"), ash.clone()].map(|file| read(&file))
        };
        let other = Target {
            id: other,
            revision: 1,
        };
        deploy(&mut world, Some(other.clone()));
        assert_eq!(there(&world), ["bOn=1\nfSize=2", "bLeaves=5"]);
        fs::write(&ash, "bLeaves=3").unwrap();
        let refused = save(&mut world).unwrap_err();
        assert_eq!(refused.code, "NOT_DEPLOYED");
        let target = world.target();
        deploy(&mut world, Some(target.clone()));
        assert_eq!(there(&world), ["bOn=1\nfSize=7", "bLeaves=5"]);
        fs::write(&ash, "bLeaves=6").unwrap();
        deploy(&mut world, Some(other));
        assert_eq!(there(&world), ["bOn=1\nfSize=2", "bLeaves=3"]);
        deploy(&mut world, Some(target));
        assert_eq!(there(&world), ["bOn=1\nfSize=7", "bLeaves=6"]);
    }

    #[test]
    fn a_mod_of_settings_has_nothing_private() {
        let mut world = world();
        let folder = data(&world);
        fs::remove_file(folder.join("MCM/Settings/Ash.ini")).unwrap();
        let refused = save(&mut world).unwrap_err();
        assert_eq!(refused.code, "NO_CHANGED_SETTINGS");
        let write = |name: &str, text: &str| {
            fs::write(folder.join("SKSE/Plugins").join(name), text).unwrap();
        };
        write("Talk.ini", "[Voice]\nsApi_Key = \"abc\"");
        write("Shots.toml", r#"Folder = "C:\\Users\\somebody\\Pictures""#);
        write(
            "Rain.ini",
            "iDrops=3\n; password = in a comment\nsToken=\nsPath=Data\\Users",
        );
        write("Rain.log", "iDrops=3");
        fs::create_dir_all(folder.join("SKSE/Plugins/Deep")).unwrap();
        write("Deep/Data.ini", "iDrops=3");
        let made = save(&mut world).unwrap();
        let private = ["SKSE/Plugins/Shots.toml", "SKSE/Plugins/Talk.ini"];
        assert_eq!(
            (&made["files"], &made["private"]),
            (&json!(1), &json!(private))
        );
        for (text, private) in [
            ("access token = x", true),
            ("sDir=/home/somebody", true),
            (r"sDir=D:\Users\somebody", true),
            ("iTokens", false),
            ("# secret=1", false),
            ("password=\"\"", false),
        ] {
            assert_eq!(is_private(text), private, "{text}");
        }
    }

    #[test]
    fn only_the_deployed_profile_has_settings() {
        let mut world = world();
        let copy = Action::Create {
            name: "Other".into(),
            source: Some(world.target()),
        };
        let id = world.store.execute(copy).unwrap().selected_id.unwrap();
        let other = Target { id, revision: 1 };
        let refused = world.store.mod_settings(stand_in(), &other).unwrap_err();
        assert_eq!(refused.code, "NOT_DEPLOYED");
        let place = ["Lamp.ini", "fSize"];
        let refused = world
            .store
            .set_mod_setting(stand_in(), &other, place, Some("9"));
        assert_eq!(refused.unwrap_err().code, "NOT_DEPLOYED");
        deploy(&mut world, None);
        let target = world.target();
        let refused = world.store.mod_settings(stand_in(), &target).unwrap_err();
        assert_eq!(refused.code, "NOT_DEPLOYED");
    }

    #[test]
    fn a_program_that_does_not_do_its_work_says_so() {
        let mut world = world();
        let refused = set(&world, "Lamp.ini", "fSize", Some("refuse")).unwrap_err();
        let said = (refused.code, &*refused.message);
        assert_eq!(said, ("MOD_SETTINGS", "Not this value."));
        // Nobody needs to see the folders above Data.
        let folder = data(&world);
        fs::write(folder.join("SKSE/Plugins/Odd.ini"), [255]).unwrap();
        let odd = Path::new("SKSE").join("Plugins").join("Odd.ini");
        let odd = format!("{}: It is not UTF-8.", odd.display());
        assert_eq!(ask(&mut world)["problems"], json!([odd]));
        let refused = set(&world, "Odd.ini", "iOne", Some("1")).unwrap_err();
        assert_eq!(refused.message, odd);
        let target = world.target();
        let gone = world.store.mod_settings(None, &target).unwrap_err();
        assert_eq!(gone.code, "NO_SETTINGS_PROGRAM");
        let gone = Some(world.dir.path().join("gone"));
        let gone = world.store.mod_settings(gone, &target).unwrap_err();
        assert!(
            gone.message.starts_with("The settings program: "),
            "{gone:?}"
        );
        fs::write(folder.join("MCM/Settings/Ash.ini"), "odd=1").unwrap();
        let odd = list(&stand_in().unwrap(), &folder).unwrap_err();
        assert!(odd.message.starts_with("Its answer is odd: "), "{odd:?}");
        fs::write(folder.join("MCM/Settings/Ash.ini"), "hang=1").unwrap();
        let start = Instant::now();
        let short = Duration::from_millis(300);
        let hung = run(&stand_in().unwrap(), &["list"], &folder, [], short).unwrap_err();
        assert!(hung.message.contains("did not finish"), "{hung:?}");
        assert!(start.elapsed() < Duration::from_secs(20));
        // While something else changes the library, nothing changes here.
        let busy = library::lock(&world.store.1).unwrap();
        let refused = set(&world, "Lamp.ini", "fSize", Some("5")).unwrap_err();
        assert_eq!(refused.code, "LIBRARY_BUSY");
        drop(busy);
        set(&world, "Lamp.ini", "fSize", Some("5")).unwrap();
    }
}
