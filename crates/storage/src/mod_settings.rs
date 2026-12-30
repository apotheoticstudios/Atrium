//! The settings of mods, which the program `atrium-settings` reads and writes. It is not a part of
//! Atrium. Without it, the page for them is not there.
use crate::{library, preview::Provider, Failure, Inspect, Result, Store, Target};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::HashMap,
    env::consts::EXE_SUFFIX,
    fs,
    io::{Read, Seek},
    path::{Path, PathBuf, MAIN_SEPARATOR},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const MISSING: Failure = Failure::new(
    "NO_SETTINGS_PROGRAM",
    "The program for the settings of mods is not beside Atrium.",
);
/// A list of 27,000 settings takes it half a second.
const PATIENCE: Duration = Duration::from_secs(30);
/// How much of a refusal is shown.
const SAID: u64 = 2000;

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

/// Where the program is, if it is there.
pub(crate) fn program() -> Option<PathBuf> {
    let program = format!("atrium-settings{EXE_SUFFIX}");
    let program = std::env::current_exe().ok()?.with_file_name(program);
    program.is_file().then_some(program)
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

    /// Files of SKSE plugins do not say which mod they are from or what was in them at first. The
    /// library knows both.
    fn name_plugins(&mut self, program: &Path, target: &Target, mods: &mut [Mod]) -> Result<()> {
        let request = Inspect {
            target: target.clone(),
            draft: None,
        };
        let analysis = self.inspect(request, None)?.analysis.unwrap_or_default();
        let folder = tempfile::tempdir()?;
        let plugins = folder.path().join("SKSE/Plugins");
        fs::create_dir_all(&plugins)?;
        let mut from: HashMap<String, &Provider> = HashMap::new();
        for file in &analysis.files {
            let key = file.key.strip_prefix("data/").unwrap_or(&file.key);
            let name = key.strip_prefix("skse/plugins/");
            let name = name.filter(|name| name.ends_with(".ini") || name.ends_with(".toml"));
            let winner = |p: &&Provider| p.variant_id == file.winner_id;
            let (Some(name), Some(winner)) = (name, file.providers.iter().find(winner)) else {
                continue;
            };
            if !name.contains('/') {
                from.insert(name.to_owned(), winner);
                // One that the library has lost has no default either.
                let _ = fs::copy(
                    self.1.join("blobs").join(&winner.digest),
                    plugins.join(name),
                );
            }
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

fn list(program: &Path, data: &Path) -> Result<ModSettings> {
    let text = run(program, &["list"], data, [], PATIENCE)?;
    let odd = |error| failed(format!("Its answer is odd: {error}"));
    let mut all: ModSettings = serde_json::from_slice(&text).map_err(odd)?;
    for problem in &mut all.problems {
        *problem = inside(data, problem);
    }
    Ok(all)
}

/// Names the files in Data without the folders above it.
fn inside(data: &Path, text: &str) -> String {
    let data = data.to_string_lossy();
    let data = data.trim_end_matches(MAIN_SEPARATOR);
    text.replace(&format!("{data}{MAIN_SEPARATOR}"), "")
}

fn failed(why: String) -> Failure {
    Failure {
        code: "MOD_SETTINGS",
        message: why.into(),
    }
}

/// Stopped when nobody waits for it any more.
struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// What the program says. If it refuses, the failure has its reason.
fn run<'a>(
    program: &Path,
    what: &[&str],
    data: &Path,
    rest: impl IntoIterator<Item = &'a str>,
    patience: Duration,
) -> Result<Vec<u8>> {
    // A pipe could fill up while nobody reads it.
    let (mut out, mut said) = (tempfile::tempfile()?, tempfile::tempfile()?);
    let mut command = Command::new(program);
    command
        .args(what)
        .arg(data)
        .args(rest)
        .stdin(Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(said.try_clone()?);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
    }
    let start = Instant::now();
    let child = command.spawn();
    let child = child.map_err(|error| failed(format!("The settings program: {error}")));
    let mut child = Running(child?);
    let status = loop {
        if let Some(status) = child.0.try_wait()? {
            break status;
        }
        if start.elapsed() > patience {
            return Err(failed(
                "The settings program did not finish, so Atrium stopped it.".into(),
            ));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let mut text = Vec::new();
    if status.success() {
        out.rewind()?;
        out.read_to_end(&mut text)?;
        return Ok(text);
    }
    said.rewind()?;
    said.take(SAID).read_to_end(&mut text)?;
    let text = inside(data, String::from_utf8_lossy(&text).trim());
    Err(failed(match text.is_empty() {
        true => format!("The settings program stopped: {status}"),
        false => text,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{plugins::tests::World, Action};
    use serde_json::json;

    /// `examples/atrium-settings.rs`, which a whole `cargo test` builds too. How deep the tests are
    /// below the folder with the examples depends on the version of Cargo.
    fn stand_in() -> Option<PathBuf> {
        let name = format!("examples/atrium-settings{EXE_SUFFIX}");
        let tests = std::env::current_exe().unwrap();
        let mut places = tests.ancestors().map(|folder| folder.join(&name));
        let program = places.find(|program| program.is_file());
        assert!(program.is_some(), "Run `cargo build --examples` first");
        program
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
