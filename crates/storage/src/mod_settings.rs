//! The settings of mods, which the program `atrium-settings` reads and writes. It is not a part of
//! Atrium. Without it, the page for them is not there.
use crate::{
    check,
    clothing::Files,
    events::now,
    handover::read,
    health::Problem,
    helper::{inside, Helper},
    ini,
    launcher::is_regular,
    library,
    outfits::Answers,
    path_key::fold,
    plugins::decode,
    preview::{self, Analysis, Provider},
    profile_data::{self, Group},
    read_rows,
    runs::{store_name, Gathered, Places},
    unpack::{self, threads::lock},
    update::{Own, OWN},
    Failure, Inspect, Result, Row, Store, Target,
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::OsStr,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
    time::Duration,
};
use tempfile::TempDir;

/// Changes one setting of a mod, as a list of them shows it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModChange {
    pub name: String,
    pub id: String,
    /// None for the default of the mod.
    pub value: Option<String>,
    /// Whether the file does not have it yet, such as after an update of the mod.
    #[serde(default)]
    pub missing: bool,
}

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
/// The mod with the part of the program that runs in the game has files that this wrote.
pub(crate) const SUBJECT: &str = "Mod settings";
/// What the record calls the files of a mod with settings, however somebody names the mod.
const SAVED: &str = "Settings that were changed in Atrium";

/// Before the name of the file, as the page Problems knows it too.
const DAMAGED: &str = "DAMAGED_SETTINGS:";

/// The files with settings as their mods brought them, in a folder like Data.
struct Originals {
    library: PathBuf,
    folder: TempDir,
    /// The digest of each file, by its path in small letters.
    digests: HashMap<String, String>,
    /// The ID of the version that each file of an SKSE plugin is from, and the plugin itself.
    from: HashMap<String, String>,
}
/// From the last time. With hundreds of mods, copying them all takes longer than everything else.
static ORIGINALS: Mutex<Option<Originals>> = Mutex::new(None);

impl Originals {
    fn path(&self) -> &Path {
        self.folder.path()
    }
    /// For the next time. Two at once each have their own, and the last one stays.
    fn keep(self) {
        *lock(&ORIGINALS) = Some(self);
    }
}

/// What the user wants in every save.
const IN_SAVES: &str = "skse/plugins/atriumsettings.txt";
/// What `list` read in the scripts of the mods, which it keeps beside the first settings.
const MENUS: &str = "atrium-menus.json";
/// The menus that it saw in the game, and itself.
const SEEN: &str = "skse/plugins/atriumsettings.menus.txt";
/// The settings of plugins that are JSON, whatever plugin they belong to. Most other files like these
/// are rules and data.
const JSON: [&str; 6] = [
    "Interface/Modex/user/settings.json",
    "SKSE/Plugins/CommunityShaders/SettingsUser.json",
    // FSMP reads the one of the user after its own.
    "SKSE/Plugins/hdtSkinnedMeshConfigs/configs.json",
    "SKSE/Plugins/hdtSkinnedMeshConfigs/userConfigs.json",
    "SKSE/Plugins/QuickLootIE/DefaultConfig.json",
    "SKSE/Plugins/SmoothCam.json",
];
const HOTKEYS: &str = "mcm/settings/keybinds.json";
/// Menus that a plugin draws itself have their looks here, as `looks` in
/// `tools/settings/src/plugins.rs` finds them.
const LOOKS: &str = "interface/";
/// So many versions before the one in the profile can tell what nobody chose.
const EARLIER: i64 = 5;
/// Mods have pages for dMenu here. Each names the INI file with its settings.
const PAGES: &str = "SKSE/Plugins/dMenu/customSettings";
/// These INI files, by the key of the path in Data, and what belongs to a plugin by its name.
#[derive(Default)]
struct Known {
    paged: BTreeMap<String, String>,
    /// The names of all SKSE plugins, without their ending.
    plugins: HashSet<String>,
}
/// What the files with settings have in their names, in the folder of a plugin.
const WORDS: [&str; 6] = [
    "setting",
    "config",
    "option",
    "control",
    "style",
    "preference",
];

/// A mod with changed settings.
#[derive(Debug, Serialize)]
pub struct SettingsMod {
    name: String,
    files: usize,
    /// The tools whose list is in it too.
    lists: Vec<&'static str>,
    /// Files that are not in it, because others must not get what is in them.
    private: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ModSettings {
    mods: Vec<Mod>,
    /// The keys that Skyrim, ENB and ReShade use. Only the page needs to know them.
    #[serde(default)]
    game: Vec<Value>,
    /// Files that cannot be read, and why.
    problems: Vec<String>,
    /// How it stands with settings that are set in every save. Only the page needs to know it.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    saves: Value,
}
/// A change to what is set in every save.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum InSaves {
    /// Puts the part that does it into the profile, as a mod.
    Add,
    /// The next save that is loaded gives all its settings to the others.
    Take { on: bool },
    /// One setting, all of a mod if there is no ID, or everything if there is no name.
    Keep { name: String, id: String, on: bool },
    /// Drops all of a mod that is gone.
    Forget { name: String },
}
/// A setting that another profile has, by the name of its mod.
#[derive(Debug, Serialize)]
pub struct Theirs {
    name: String,
    id: String,
    value: Value,
}
#[derive(Debug, Deserialize, Serialize)]
struct Mod {
    name: String,
    title: String,
    pages: Vec<Page>,
    /// The path in Data to its settings, if the name does not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    /// No mod brought the file with the settings, so a deployment leaves it where it is.
    #[serde(default)]
    shared: bool,
    /// Why its file cannot be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    damaged: Option<String>,
    /// Only the page needs to know these.
    #[serde(flatten)]
    rest: Map<String, Value>,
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
    fn has(&self, place: &str) -> bool {
        let mut all = self.pages.iter().flat_map(|page| &page.settings);
        all.any(|setting| setting.place == place)
    }
    /// Whether these are from the file of an SKSE plugin, which has no menu that names them.
    fn is_plugin(&self) -> bool {
        // Only their files can be damaged and still be in the list, without a setting.
        self.has("plugin") || self.damaged.is_some()
    }
    /// The library writes "Other" where nobody chose one.
    fn set_category(&mut self, category: &str) {
        if category != "Other" {
            self.rest.insert("category".into(), category.into());
        }
    }
    fn file(&self) -> String {
        let name = self.name.to_lowercase();
        if let Some(file) = &self.file {
            return fold(file);
        }
        match () {
            () if name.starts_with(LOOKS) => name,
            () if self.is_plugin() => format!("skse/plugins/{name}"),
            () if self.has("save") => IN_SAVES.into(),
            () => format!("mcm/settings/{name}.ini"),
        }
    }
}

impl Store {
    /// The settings of all mods, as they are in the folder with the files of this profile.
    pub(crate) fn mod_settings(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        places: &Places,
    ) -> Result<ModSettings> {
        let program = program.ok_or(MISSING)?;
        let data = self.deployed_data(&target.id, false)?;
        let analysis = self.checked(target)?;
        let first = self.originals(&analysis, &data)?;
        let language = self.language(target, places)?;
        let mut all = list(&program, &data, first.path(), language.as_deref())?;
        for (folder, files) in self.earlier(&analysis, &data)? {
            // The menus are the same, and without them each version takes a second more.
            let _ = fs::copy(first.path().join(MENUS), folder.path().join(MENUS));
            let old = list(&program, &data, folder.path(), None)?;
            note_stale(&mut all.mods, old.mods, &files);
        }
        let mut managed = self.0.prepare(
            "SELECT EXISTS(SELECT 1 FROM managed_files WHERE path_key IN (?1,'data/'||?1))",
        )?;
        for one in &mut all.mods {
            one.shared = !managed.query_row([one.file()], |r| r.get(0))?;
        }
        drop(managed);
        self.name_plugins(&first.from, &mut all.mods)?;
        self.note_mods(&analysis, &mut all.mods)?;
        first.keep();
        Ok(all)
    }

    /// Files with settings that nothing can read. Without the program or before a deployment, nobody
    /// knows of any.
    pub(crate) fn damaged_settings(
        &self,
        program: Option<PathBuf>,
        target: &Target,
        analysis: &Analysis,
    ) -> Vec<Problem> {
        let found = |program: PathBuf| -> Result<Vec<Problem>> {
            let data = self.deployed_data(&target.id, false)?;
            let first = self.originals(analysis, &data)?;
            let mut mods = list(&program, &data, first.path(), None)?.mods;
            self.name_plugins(&first.from, &mut mods)?;
            mods.retain(|one| one.damaged.is_some());
            let problem = |one: Mod| {
                let said = one.damaged.unwrap_or_default();
                let file = said.split(": ").next().unwrap_or_default();
                let text = "Their file cannot be read, so the mod may forget what you set, or not work. Mod settings can put back the file of the mod.";
                Problem {
                    key: format!("{DAMAGED}{}", one.name),
                    level: "warning",
                    title: format!("The settings of {} are damaged", one.title),
                    text: text.into(),
                    files: vec![file.replace('\\', "/")],
                    mods: first
                        .from
                        .get(&one.name.to_lowercase())
                        .cloned()
                        .into_iter()
                        .collect(),
                    ..Problem::default()
                }
            };
            let all = mods.into_iter().map(problem).collect();
            first.keep();
            Ok(all)
        };
        // The window for them says what went wrong.
        let all = program.map(found);
        all.and_then(Result::ok).unwrap_or_default()
    }

    /// The settings that a profile has of its own, also if it is not deployed. Files that no mod
    /// brought are the same for all profiles, so they are not in it.
    pub(crate) fn other_settings(
        &mut self,
        program: Option<PathBuf>,
        profile: &str,
    ) -> Result<Vec<Theirs>> {
        let program = program.ok_or(MISSING)?;
        let sql = "SELECT revision FROM profiles WHERE id=?1";
        let target = Target {
            id: profile.into(),
            revision: self.0.query_row(sql, [profile], |r| r.get(0))?,
        };
        let analysis = self.checked(&target)?;
        let data = tempfile::tempdir()?;
        let (mut others, mut there) = (Vec::new(), HashSet::new());
        for file in &analysis.files {
            let mut providers = file.providers.iter();
            let Some(winner) = providers.find(|p| p.variant_id == file.winner_id) else {
                continue;
            };
            let (key, path) = match file.key.strip_prefix("data/") {
                Some(key) => (key, winner.path.split_once('/').unwrap_or_default().1),
                None => (&*file.key, &*winner.path),
            };
            let is_page = key.starts_with("skse/plugins/dmenu/") && key.ends_with(".json");
            let is_menu = is_page || key.starts_with("mcm/config/") || key == SEEN;
            // The program only looks whether these are there.
            let is_plugin = [".esp", ".esm", ".esl"]
                .iter()
                .any(|end| key.ends_with(end));
            let is_sign = is_plugin && !key.contains('/') || dll(key).is_some();
            if !is_menu && !is_sign {
                others.push((key, path, winner));
                continue;
            }
            let to = data.path().join(path);
            fs::create_dir_all(to.parent().unwrap_or(data.path()))?;
            if is_sign {
                fs::write(to, "")?;
            } else {
                // One that the library has lost says nothing.
                let _ = fs::copy(self.1.join("blobs").join(&winner.digest), to);
            }
        }
        let known = known(data.path());
        for (key, path, winner) in others {
            if !is_settings(key, &known) {
                continue;
            }
            let to = data.path().join(path);
            fs::create_dir_all(to.parent().unwrap_or(data.path()))?;
            let kept = self.kept_file(profile, key, &winner.variant_id)?;
            let from = kept.unwrap_or_else(|| self.1.join("blobs").join(&winner.digest));
            if fs::copy(from, to).is_ok() {
                there.insert(key);
            }
        }
        let all = list(&program, data.path(), data.path(), None)?;
        let mut theirs = Vec::new();
        for one in all.mods {
            let is_own = there.contains(&*one.file());
            for setting in one.pages.into_iter().flat_map(|page| page.settings) {
                let is_own = match &*setting.place {
                    "game" => false,
                    "hotkeys" => there.contains(HOTKEYS),
                    // The others are only what the last save had.
                    "save" => is_own && setting.rest.get("kept") == Some(&true.into()),
                    _ => is_own,
                };
                if is_own && !setting.value.is_null() {
                    theirs.push(Theirs {
                        name: one.name.clone(),
                        id: setting.id,
                        value: setting.value,
                    });
                }
            }
        }
        Ok(theirs)
    }

    /// Changes settings, or takes back what the mod had there if there is no value. Says for each
    /// why it was refused. The settings of a list are in a mod too.
    pub(crate) fn set_mod_settings(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        changes: &[ModChange],
    ) -> Result<Vec<Option<String>>> {
        let program = program.ok_or(MISSING)?;
        let mut first = None;
        if changes.iter().any(|one| one.missing || one.value.is_none()) {
            let data = self.deployed_data(&target.id, false)?;
            let analysis = self.checked(target)?;
            first = Some(self.originals(&analysis, &data)?);
        }
        let _guard = library::lock(&self.1)?;
        let data = self.deployed_data(&target.id, true)?;
        let all = changes
            .iter()
            .map(|one| json!([one.name, one.id, one.value, one.missing]));
        let folder = tempfile::tempdir()?;
        let list = folder.path().join("changes.json");
        fs::write(&list, json!(all.collect::<Vec<_>>()).to_string())?;
        let folder = first.iter().map(|first| first.path().as_os_str());
        let rest = [list.as_os_str()].into_iter().chain(folder);
        let answer = run(&program, &["change"], &data, rest, PATIENCE)?;
        if let Some(first) = first {
            first.keep();
        }
        let refused: Vec<Option<String>> = PROGRAM.parse(&answer)?;
        if refused.len() != changes.len() {
            return Err(PROGRAM.failed("Its answer has another length.".into()));
        }
        let refused = refused.into_iter();
        Ok(refused
            .map(|why| why.map(|why| inside(&data, &why)))
            .collect())
    }

    /// Changes what is set in every save.
    pub(crate) fn set_in_saves(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        change: &InSaves,
        progress: &mut unpack::Report<'_>,
    ) -> Result<()> {
        let program = program.ok_or(MISSING)?;
        let word = |on: &bool| if *on { "true" } else { "false" };
        let (what, rest) = match change {
            InSaves::Add => {
                let folder = tempfile::tempdir()?;
                run(&program, &["make"], folder.path(), [], PATIENCE)?;
                let plugins = "SKSE/Plugins";
                let mut files = Files::new();
                for file in fs::read_dir(folder.path().join(plugins))? {
                    let file = file?;
                    let path = format!("{plugins}/{}", file.file_name().to_string_lossy());
                    files.insert(fold(&path), (path.clone(), file.path(), path, false));
                }
                let _guard = library::wait(&self.1, progress)?;
                check(&self.0, target)?;
                return self.keep_files(target, SUBJECT, files, progress).map(drop);
            }
            InSaves::Take { on } => ("take", vec![word(on)]),
            InSaves::Keep { name, id, on } => ("keep", vec![&**name, id, word(on)]),
            InSaves::Forget { name } => ("forget", vec![&**name]),
        };
        let _guard = library::lock(&self.1)?;
        let data = self.deployed_data(&target.id, true)?;
        let rest = rest.into_iter().map(OsStr::new);
        run(&program, &[what], &data, rest, PATIENCE).map(drop)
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
        let known = known(&data);
        let brought = brought(&analysis, &saved, &known);
        let (mut files, mut private) = (BTreeMap::new(), Vec::new());
        let deep = JSON.into_iter().map(str::to_owned);
        let mut there: BTreeMap<_, _> = deep.map(|path| (fold(&path), path)).collect();
        there.extend(known.paged.clone());
        let of_plugins = known
            .plugins
            .iter()
            .map(|name| format!("SKSE/Plugins/{name}"));
        let looks = fs::read_dir(data.join("Interface")).into_iter().flatten();
        let looks = looks.flatten().filter(|folder| folder.path().is_dir());
        let looks = looks.map(|own| format!("Interface/{}", own.file_name().to_string_lossy()));
        let folders = ["MCM/Settings".into(), "SKSE/Plugins".into()];
        for folder in folders.into_iter().chain(of_plugins).chain(looks) {
            let inside = match fs::read_dir(data.join(&folder)) {
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                inside => inside?,
            };
            for file in inside {
                let path = format!("{folder}/{}", file?.file_name().to_string_lossy());
                there.insert(fold(&path), path);
            }
        }
        for (key, path) in there {
            let file = data.join(&path);
            if !is_settings(&key, &known) || !is_regular(&file) {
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
        let settings: Vec<_> = files.values().map(|(path, ..)| path.clone()).collect();
        // What the user decided goes along, but never what the tools made of the mods of others.
        let (folder, mut lists) = (tempfile::tempdir()?, Vec::new());
        for own in &OWN {
            let path = format!("Atrium lists/{}.json", own.kind);
            let key = fold(&path);
            let Some(list) = self.list_of(&target.id, own)? else {
                continue;
            };
            let Some(mine) = decided(own, &list.text) else {
                continue;
            };
            // One that is as another mod brought it stays with that mod, and with its updates.
            let theirs = brought.get(&*key).map(|winner| &winner.digest);
            let theirs = theirs.and_then(|of| fs::read(self.1.join("blobs").join(of)).ok());
            if theirs.and_then(|text| decided(own, &text)).as_ref() == Some(&mine) {
                continue;
            }
            let file = folder.path().join(own.kind);
            fs::write(&file, Value::from(mine).to_string())?;
            files.insert(key, (path.clone(), file, path, false));
            lists.push(own.kind);
        }
        let rows = read_rows(&self.0, &target.id)?;
        if files.is_empty() {
            let is_old = |row: &Row| row.enabled && saved.contains_key(&row.variant_id);
            let why = match rows.iter().any(is_old) {
                _ if !private.is_empty() => {
                    "What you changed has a key, a password or a folder with your name in it, so \
                     it stays on this PC."
                }
                true => {
                    "All settings are as the mods brought them. The mod to share still has older \
                     ones, so disable it in Mods."
                }
                false => "All settings are as the mods brought them.",
            };
            return Err(Failure::new("NO_CHANGED_SETTINGS", why));
        }
        private.sort();
        let before = rows.iter().find_map(|row| saved.get(&row.variant_id));
        let sql = "SELECT 'Settings of ' || name FROM profiles WHERE id=?1";
        let name = match before {
            Some(name) => name.clone(),
            None => self.0.query_row(sql, [&target.id], |r| r.get(0))?,
        };
        let made = SettingsMod {
            name: name.clone(),
            files: settings.len(),
            lists,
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
            stays: false,
        };
        let done = self.make_version(from, files, Some(target), progress);
        if let Ok(done) = &done {
            event.detail("variantId", done.variant_id.as_str());
            self.note_saved(&done.variant_id, settings.iter().map(|path| &**path))?;
        }
        event.end(done)?;
        Ok(made)
    }

    /// The language of Skyrim, from the files of the profile, or else from those that Skyrim has.
    fn language(&self, target: &Target, places: &Places) -> Result<Option<String>> {
        let mine = profile_data::folder(&self.1, &target.id, Group::Ini)?;
        let game = self.selected_game()?.filter(|game| game.valid);
        let theirs = places
            .documents
            .as_ref()
            .zip(game)
            .map(|(documents, game)| {
                let store = store_name(Path::new(&game.folder));
                documents.join("My Games").join(store)
            });
        // What the last one says counts.
        let own = ["SkyrimCustom.ini", "Skyrim.ini"].iter().find_map(|name| {
            let of = |folder: &Path| read(&folder.join(name)).ok().flatten();
            let text = of(&mine).or_else(|| of(theirs.as_deref()?))?;
            let mut all = ini::read(&decode(&text)).into_iter();
            all.find(|one| {
                one.section.eq_ignore_ascii_case("General")
                    && one.key.eq_ignore_ascii_case("sLanguage")
            })?
            .value
            .filter(|own| !own.is_empty())
        });
        Ok(own)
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

    /// The files with settings as their mods brought them. `Originals::keep` keeps them.
    fn originals(&self, analysis: &Analysis, data: &Path) -> Result<Originals> {
        let kept = lock(&ORIGINALS).take();
        self.renew(kept, analysis, data)
    }

    /// Copies only what is not in `kept`, and takes out what no mod has any more.
    fn renew(
        &self,
        kept: Option<Originals>,
        analysis: &Analysis,
        data: &Path,
    ) -> Result<Originals> {
        let saved = self.saved_settings()?;
        let mut all = match kept.filter(|kept| kept.library == self.1) {
            Some(kept) => kept,
            None => Originals {
                library: self.1.clone(),
                // If Atrium ends before it goes, the next start deletes it there.
                folder: self.staging().and_then(|_| library::stage(&self.1))?,
                digests: HashMap::new(),
                from: HashMap::new(),
            },
        };
        all.from.clear();
        for file in &analysis.files {
            let key = file.key.strip_prefix("data/").unwrap_or(&file.key);
            if let Some(name) = dll(key) {
                let from = (format!("{name}.dll"), file.winner_id.clone());
                all.from.extend([from]);
            }
        }
        let mut old = std::mem::take(&mut all.digests);
        for (key, winner) in brought(analysis, &saved, &known(data)) {
            let name = key.strip_prefix("skse/plugins/");
            if let Some(name) = name.or(key.starts_with(LOOKS).then_some(key)) {
                all.from.insert(name.to_owned(), winner.variant_id.clone());
            }
            let file = all.folder.path().join(key);
            let is_same = old.remove(key).as_ref() == Some(&winner.digest);
            if !is_same || !is_regular(&file) {
                clear(&file)?;
                self.lay(all.folder.path(), key, &winner.digest)?;
            }
            all.digests.insert(key.to_owned(), winner.digest.clone());
        }
        for key in old.keys() {
            clear(&all.folder.path().join(key))?;
        }
        Ok(all)
    }

    /// The same for files that are not as their mod brought them now, from the versions before. Each
    /// file goes one version further back in the next folder.
    fn earlier(&self, analysis: &Analysis, data: &Path) -> Result<Vec<(TempDir, HashSet<String>)>> {
        let saved = self.saved_settings()?;
        // One with the same digest twice counts once, where it is the newest.
        let mut find = self.0.prepare(
            "SELECT f.digest FROM variants now
             JOIN variants v ON v.mod_id=now.mod_id AND v.rowid<now.rowid
             JOIN variant_files f ON f.variant_id=v.id AND f.path_key IN (?2,'data/'||?2)
             WHERE now.id=?1
             GROUP BY f.digest ORDER BY max(v.rowid) DESC LIMIT ?3",
        )?;
        let mut all = Vec::new();
        for (key, winner) in brought(analysis, &saved, &known(data)) {
            let file = data.join(key);
            if !is_regular(&file) || preview::digest(&file).as_ref() == Some(&winner.digest) {
                continue;
            }
            let of = params![winner.variant_id, key, EARLIER];
            let digests = find.query_map(of, |r| r.get::<_, String>(0))?;
            for (at, digest) in digests.enumerate() {
                if at == all.len() {
                    all.push((tempfile::tempdir()?, HashSet::new()));
                }
                let (folder, files) = &mut all[at];
                self.lay(folder.path(), key, &digest?)?;
                files.insert(key.to_owned());
            }
        }
        Ok(all)
    }

    /// Puts a file of the library into a folder like Data, with a name in small letters.
    fn lay(&self, folder: &Path, key: &str, digest: &str) -> Result<()> {
        let to = folder.join(key);
        fs::create_dir_all(to.parent().unwrap_or(folder))?;
        // One that the library has lost has no default either.
        let _ = fs::copy(self.1.join("blobs").join(digest), to);
        Ok(())
    }

    /// Files of SKSE plugins do not say which mod they are from. It is the one with the plugin, also
    /// if the plugin wrote its file itself, or another mod has better settings for it. Pages of dMenu and the JSON files that are known have a name of
    /// their own.
    fn name_plugins(&self, from: &HashMap<String, String>, mods: &mut [Mod]) -> Result<()> {
        let mut names = HashMap::new();
        for variant in from.values() {
            names.insert(variant, self.about(variant)?);
        }
        let has_name = |name: &str| {
            let mut known = JSON
                .iter()
                .map(|path| path.strip_prefix("SKSE/Plugins/").unwrap_or(path));
            name.starts_with("dMenu/") || known.any(|own| own == name)
        };
        let of = |one: &Mod| {
            // A page of dMenu is for the plugin with the file, not for dMenu.
            let file = one.file();
            let name = file.strip_prefix("skse/plugins/").unwrap_or(&file);
            let plugin = name.split(['/', '.']).next().unwrap_or_default();
            let variant = from
                .get(&format!("{plugin}.dll"))
                .or_else(|| from.get(name));
            variant.filter(|_| one.is_plugin())
        };
        let mut all: Vec<_> = mods.iter().map(of).collect();
        for (one, variant) in mods.iter_mut().zip(&mut all) {
            if let Some(variant) = variant {
                one.set_category(&names[variant].1);
            }
            variant.take_if(|_| has_name(&one.name));
        }
        for (one, variant) in mods.iter_mut().zip(&all) {
            if let Some(variant) = variant {
                let named = &names[variant].0;
                // The folder has the name of the mod too, or nearly.
                let file = one.title.rsplit(": ").next().unwrap_or_default();
                let is_only = all
                    .iter()
                    .flatten()
                    .filter(|other| *other == variant)
                    .count()
                    == 1;
                one.title = match is_only || letters(file) == letters(named) {
                    true => named.clone(),
                    false => format!("{named}: {file}"),
                };
            }
        }
        Ok(())
    }

    /// A menu has the name that the game shows. Notes the one of its mod too, if it is another one,
    /// so that a search finds both, and its category. It is the first mod with the menu, and not a
    /// translation of it.
    fn note_mods(&self, analysis: &Analysis, mods: &mut [Mod]) -> Result<()> {
        let menus = mods.iter().enumerate().filter(|(_, one)| !one.is_plugin());
        let wanted: HashMap<_, _> = menus
            .flat_map(|(at, one)| {
                let name = fold(&one.name);
                let helper = format!("mcm/config/{name}/config.json");
                [(helper, at), (format!("scripts/{name}.pex"), at)]
            })
            .collect();
        for file in &analysis.files {
            let key = file.key.strip_prefix("data/").unwrap_or(&file.key);
            let (Some(at), Some(first)) = (wanted.get(key), file.providers.first()) else {
                continue;
            };
            let (name, category) = self.about(&first.variant_id)?;
            let one = &mut mods[*at];
            one.set_category(&category);
            if letters(&name) != letters(&one.title) {
                one.rest.insert("from".into(), name.into());
            }
        }
        Ok(())
    }

    /// The name of a version, and the category that it has in Library.
    fn about(&self, variant: &str) -> Result<(String, String)> {
        let sql = "SELECT name,category FROM variants WHERE id=?1";
        Ok(self
            .0
            .query_row(sql, [variant], |r| Ok((r.get(0)?, r.get(1)?)))?)
    }
}

/// A name without what people write in different ways.
fn letters(name: &str) -> String {
    fold(name).replace([' ', '_', '-'], "")
}

/// The name of the SKSE plugin with this path.
fn dll(key: &str) -> Option<&str> {
    let name = key.strip_prefix("skse/plugins/")?.strip_suffix(".dll")?;
    (!name.contains('/')).then_some(name)
}

/// Where the settings of the pages for dMenu are that this folder has, as the program finds them, and
/// its plugins.
fn known(data: &Path) -> Known {
    let plugins = fs::read_dir(data.join("SKSE/Plugins"))
        .into_iter()
        .flatten()
        .flatten();
    let plugins = plugins.filter_map(|file| {
        let key = fold(&format!(
            "SKSE/Plugins/{}",
            file.file_name().to_string_lossy()
        ));
        dll(&key).map(str::to_owned)
    });
    Known {
        plugins: plugins.collect(),
        paged: paged(data),
    }
}

fn paged(data: &Path) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    for page in fs::read_dir(data.join(PAGES))
        .into_iter()
        .flatten()
        .flatten()
    {
        let page = page.path();
        let text = fs::read_to_string(&page).unwrap_or_default();
        let text = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'));
        let Ok(text) = text else { continue };
        let path = match text["ini"].as_str() {
            Some(ini) => {
                let parts = ini.split(['/', '\\']).filter(|part| !part.is_empty());
                parts.skip(1).collect::<Vec<_>>().join("/")
            }
            None => {
                let name = page.file_stem().unwrap_or_default().to_string_lossy();
                format!("{PAGES}/ini/{name}.ini")
            }
        };
        // A page can lead anywhere, but settings are only taken from here.
        let is_odd = |part: &str| part.starts_with('.') || part.contains(':');
        let key = fold(&path);
        if key.starts_with("skse/plugins/") && key.ends_with(".ini") && !path.split('/').any(is_odd)
        {
            all.insert(key, path);
        }
    }
    all
}

/// Whether the page shows the settings in this file, or it is the list of a tool.
fn is_settings(key: &str, known: &Known) -> bool {
    if known.paged.contains_key(key) || JSON.iter().any(|path| fold(path) == key) {
        return true;
    }
    let of_plugin = key.strip_prefix("skse/plugins/");
    if of_plugin.is_some_and(|name| is_of_plugin(name, &known.plugins)) {
        return true;
    }
    let (folder, name) = key.rsplit_once('/').unwrap_or_default();
    if let Some(folder) = folder.strip_prefix(LOOKS) {
        let is_own = |plugin: &String| {
            let before = plugin.strip_suffix(folder);
            before.is_some_and(|before| before.is_empty() || before.ends_with('_'))
        };
        return name.ends_with(".ini") && known.plugins.iter().any(is_own);
    }
    match folder {
        "mcm/settings" => name.ends_with(".ini") || name.ends_with(".json"),
        "skse/plugins" => name.ends_with(".ini") || name.ends_with(".toml") || key == IN_SAVES,
        "atrium lists" => name.ends_with(".json"),
        _ => false,
    }
}

/// `Lamp.json`, `Lamp/Lamp.json`, `Lamp/Settings.ini` and `Lamp/Profiles/Oil.ini` beside `Lamp.dll`.
/// `of_plugin` in `tools/settings/src/plugins.rs` is the same rule, but shows only the profile in use.
fn is_of_plugin(name: &str, plugins: &HashSet<String>) -> bool {
    let Some((path, end)) = name.rsplit_once('.') else {
        return false;
    };
    let is_own = match path.split_once('/') {
        Some((folder, file)) => {
            let is_named = file == folder || WORDS.iter().any(|word| file.contains(word));
            let is_own = match file.split_once('/') {
                Some((folder, file)) => folder == "profiles" && end == "ini" && !file.contains('/'),
                None => is_named,
            };
            plugins.contains(folder) && is_own
        }
        None => plugins.contains(path),
    };
    is_own && ["ini", "toml", "json"].contains(&end)
}

/// The settings as the mods brought them, by the path in Data. A mod that Atrium made of changed
/// settings brought none.
fn brought<'a>(
    analysis: &'a Analysis,
    saved: &HashMap<String, String>,
    known: &Known,
) -> HashMap<&'a str, &'a Provider> {
    let mut all = HashMap::new();
    for file in &analysis.files {
        let key = file.key.strip_prefix("data/").unwrap_or(&file.key);
        let others = file.providers.iter();
        let mut others = others.filter(|p| !saved.contains_key(&p.variant_id));
        let winner = others.clone().find(|p| p.variant_id == file.winner_id);
        if let Some(winner) = winner.or_else(|| others.next_back()) {
            if is_settings(key, known) {
                all.insert(key, winner);
            }
        }
    }
    all
}

/// What the user decided, of the list of a tool. None if it is damaged, because no tool reads it.
fn decided(own: &Own, text: &[u8]) -> Option<Map<String, Value>> {
    let mut list: Map<String, Value> = serde_json::from_slice(text).ok()?;
    if own.kind == "outfits" {
        // The rest is about the mods on this PC.
        list = serde_json::from_value(json!(Answers::saved(text))).ok()?;
    }
    Some(list)
}

/// Whether a file has a key or a password, or a folder with the name of the user.
fn is_private(text: &str) -> bool {
    let has = |text: &str, words: &[&str]| words.iter().any(|word| text.contains(word));
    text.lines().any(|line| {
        let line = line.trim_start().to_lowercase();
        // In JSON, a name has quotation marks.
        let sign = if line.starts_with('"') { ':' } else { '=' };
        let Some((key, value)) = line.split_once(sign) else {
            return false;
        };
        let key = key.replace(['_', '-', ' '], "");
        let secret = ["apikey", "password", "passwort", "secret", "token"];
        let there = !value.trim().trim_matches(['"', ',']).is_empty();
        let home = [r"\users\", "/users/", "/home/"];
        !line.starts_with([';', '#']) && (has(&key, &secret) && there || has(value, &home))
    })
}

/// `first` has the files as the mods brought them.
/// Marks the settings that still have the value of an earlier version of one of these files, and
/// not the one that its mod brings now. An update does not change a file that the user has changed.
fn note_stale(mods: &mut [Mod], old: Vec<Mod>, files: &HashSet<String>) {
    let mut were = HashMap::new();
    for one in old {
        for setting in one.pages.into_iter().flat_map(|page| page.settings) {
            were.insert((one.name.clone(), setting.id), setting.default);
        }
    }
    for one in mods {
        let file = one.file();
        for setting in one.pages.iter_mut().flat_map(|page| &mut page.settings) {
            let file = match &*setting.place {
                "hotkeys" => HOTKEYS,
                "save" => IN_SAVES,
                _ => &file,
            };
            // Somebody decided that the game leaves this one as each save has it.
            let is_left = setting.rest.get("kept") == Some(&false.into());
            let was = were.get(&(one.name.clone(), setting.id.clone()));
            let is_old = !setting.value.is_null() && was == Some(&setting.value);
            let has_new = !setting.default.is_null() && setting.default != setting.value;
            if files.contains(file) && !is_left && is_old && has_new {
                setting.rest.insert("stale".into(), true.into());
            }
        }
    }
}

/// Deletes a file, if it is there.
fn clear(file: &Path) -> Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

fn list(program: &Path, data: &Path, first: &Path, language: Option<&str>) -> Result<ModSettings> {
    let rest = [first.as_os_str()].into_iter();
    let rest = rest.chain(language.map(OsStr::new));
    let text = run(program, &["list"], data, rest, PATIENCE)?;
    let mut all: ModSettings = PROGRAM.parse(&text)?;
    let damaged = all.mods.iter_mut().filter_map(|one| one.damaged.as_mut());
    for problem in all.problems.iter_mut().chain(damaged) {
        *problem = inside(data, problem);
    }
    Ok(all)
}

/// What the program says. If it refuses, the failure has its reason.
fn run<'a>(
    program: &Path,
    what: &[&str],
    data: &Path,
    rest: impl IntoIterator<Item = &'a OsStr>,
    patience: Duration,
) -> Result<Vec<u8>> {
    let mut command = Command::new(program);
    command.args(what).arg(data).args(rest);
    PROGRAM.ask(&mut command, &[0], data, patience)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{plugins::tests::World, runs::made_from, Action};
    use serde_json::json;
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        time::Instant,
    };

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
        json!(world
            .store
            .mod_settings(stand_in(), &target, &Places::default())
            .unwrap())
    }
    /// One change. If it is refused, the reason is the failure.
    fn change(
        store: &mut Store,
        target: &Target,
        [name, id]: [&str; 2],
        value: Option<&str>,
        missing: bool,
    ) -> Result<()> {
        let one = ModChange {
            name: name.into(),
            id: id.into(),
            value: value.map(str::to_owned),
            missing,
        };
        let refused = store.set_mod_settings(stand_in(), target, &[one])?;
        refused[0]
            .clone()
            .map_or(Ok(()), |why| Err(PROGRAM.failed(why)))
    }
    fn set(world: &mut World, name: &str, id: &str, value: Option<&str>) -> Result<()> {
        let target = world.target();
        let store = &mut world.store;
        change(store, &target, [name, id], value, false)
    }

    #[test]
    fn a_damaged_file_still_has_the_name_of_its_mod() {
        let mut world = world();
        let folder = world
            .store
            .deployed_data(&world.target().id, false)
            .unwrap();
        let file = folder.join("SKSE").join("Plugins").join("Lamp.ini");
        let damaged = format!("{}: It is empty.", file.display());
        let whole =
            json!([{ "name": "Lamp.ini", "title": "Lamp", "pages": [], "damaged": damaged }]);
        let config = data(&world).join("MCM/Config");
        fs::create_dir_all(&config).unwrap();
        fs::write(config.join("mods.json"), whole.to_string()).unwrap();
        fs::remove_file(file).unwrap();
        let all = ask(&mut world);
        let is_it = |one: &&Value| one["name"] == "Lamp.ini";
        let lamp = all["mods"].as_array().unwrap().iter().find(is_it).unwrap();
        assert_eq!(
            (&lamp["title"], &lamp["shared"]),
            (&json!("Lamps"), &json!(false))
        );
        // Without the folders above Data.
        assert!(lamp["damaged"].as_str().unwrap().starts_with("SKSE"));

        let target = world.target();
        let store = &mut world.store;
        let analysis = store.checked(&target).unwrap();
        let all = store.damaged_settings(stand_in(), &target, &analysis);
        let [one] = &all[..] else { panic!("{all:?}") };
        assert_eq!(one.key, "DAMAGED_SETTINGS:Lamp.ini");
        assert_eq!(one.title, "The settings of Lamps are damaged");
        assert_eq!(one.files, ["SKSE/Plugins/Lamp.ini"]);
        assert_eq!(one.mods.len(), 1);
        assert!(store.damaged_settings(None, &target, &analysis).is_empty());
    }

    #[test]
    fn one_that_is_refused_does_not_stop_the_others() {
        let mut world = world();
        let one = |name: &str, id: &str, value: Option<&str>| ModChange {
            name: name.into(),
            id: id.into(),
            value: value.map(str::to_owned),
            missing: false,
        };
        let target = world.target();
        let changes = [
            one("Lamp.ini", "fSize", Some("9")),
            one("Gone.ini", "fSize", Some("9")),
            one("Lamp.ini", "bOn", Some("refuse")),
            one("Rain.ini", "iDrops", Some("8")),
            one("Rain.ini", "iDrops", None),
            one("Lamp.ini", "bOn", Some("0")),
        ];
        let store = &mut world.store;
        let refused = store.set_mod_settings(stand_in(), &target, &changes);
        let refused = refused.unwrap();
        // Without the folders above Data.
        let gone = refused[1].as_ref().unwrap();
        assert!(gone.starts_with("SKSE"), "{gone}");
        assert_eq!(refused[2].as_deref(), Some("Not this value."));
        let is_done: Vec<_> = refused.iter().map(Option::is_none).collect();
        assert_eq!(is_done, [true, false, false, true, true, true]);
        let text =
            |name: &str| fs::read_to_string(data(&world).join("SKSE/Plugins").join(name)).unwrap();
        assert_eq!(text("Lamp.ini"), "bOn=0\nfSize=9");
        assert_eq!(text("Rain.ini"), "iDrops=3");
    }

    #[test]
    fn plugins_have_the_name_and_the_first_settings_of_their_mod() {
        let mut world = world();
        set(&mut world, "Lamp.ini", "fSize", Some("9")).unwrap();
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
        set(&mut world, "Lamp.ini", "fSize", Some("a \"b\" %PATH% & c")).unwrap();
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
        set(&mut world, "Oak", "bLeaves", Some("0")).unwrap();
        set(&mut world, "Oak", "bLeaves", None).unwrap();
        let oak = fs::read_to_string(data(&world).join("MCM/Settings/Oak.ini"));
        assert_eq!(oak.unwrap(), "bLeaves=1");
    }

    #[test]
    fn a_kept_file_gets_the_new_settings_of_an_update() {
        let mut world = world();
        let lamp = data(&world).join("SKSE/Plugins/Lamp.ini");
        let read = || fs::read_to_string(&lamp).unwrap();
        set(&mut world, "Lamp.ini", "fSize", Some("9")).unwrap();
        world.rows.remove(0);
        let new = b"bOn=1\nfSize=3\niColor=5\niGlow=6";
        world.add("Lamps", &[("SKSE/Plugins/Lamp.ini", new)]);
        let target = world.target();
        deploy(&mut world, Some(target.clone()));
        let lamps = |world: &mut World| {
            let all = ask(world);
            let mut mods = all["mods"].as_array().unwrap().iter();
            let one = mods.find(|one| one["name"] == "Lamp.ini").unwrap();
            let settings = one["pages"][0]["settings"].as_array().unwrap().iter();
            let short = |s: &Value| json!([s["id"], s["value"], s["default"], s["missing"]]);
            settings.map(short).collect::<Value>()
        };
        let expected = json!([
            ["bOn", "1", "1", null],
            ["fSize", "9", "3", null],
            ["iColor", "5", "5", true],
            ["iGlow", "6", "6", true]
        ]);
        assert_eq!(lamps(&mut world), expected);
        assert_eq!(read(), "bOn=1\nfSize=9");
        let place = ["Lamp.ini", "iColor"];
        let mut add = |value| {
            let store = &mut world.store;
            change(store, &target, place, Some(value), true)
        };
        add("refuse").unwrap_err();
        assert_eq!(read(), "bOn=1\nfSize=9");
        add("7").unwrap();
        assert_eq!(read(), "bOn=1\nfSize=9\niColor=7\niGlow=6");
        // It is the file of this profile from now on.
        deploy(&mut world, None);
        deploy(&mut world, Some(target));
        assert_eq!(lamps(&mut world)[2], json!(["iColor", "7", "5", null]));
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
        set(&mut world, "Lamp.ini", "fSize", Some("9")).unwrap();
        let made = save(&mut world).unwrap();
        let expected =
            json!({ "name": "Settings of Default", "files": 2, "lists": [], "private": [] });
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
        set(&mut world, "Lamp.ini", "fSize", Some("7")).unwrap();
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
    fn another_profile_shows_what_it_has_of_its_own() {
        let mut world = world();
        let other = Action::Create {
            name: "Other".into(),
            source: Some(world.target()),
        };
        let id = world.store.execute(other).unwrap().selected_id.unwrap();
        let of = |world: &mut World| {
            let theirs = world.store.other_settings(stand_in(), &id).unwrap();
            let short = theirs
                .iter()
                .map(|s| format!("{} {}={}", s.name, s.id, s.value));
            short.collect::<Vec<_>>().join(", ").replace('"', "")
        };
        // Without the menu that saved its settings by itself, since they are the same for all.
        let rest = "Rain.ini iDrops=3, Snow.ini iFlakes=4";
        let start = format!("Oak bLeaves=1, Lamp.ini bOn=1, Lamp.ini fSize=2, {rest}");
        assert_eq!(of(&mut world), start);
        set(&mut world, "Lamp.ini", "fSize", Some("9")).unwrap();
        assert_eq!(of(&mut world), start);

        let other = Target {
            id: id.clone(),
            revision: 1,
        };
        deploy(&mut world, Some(other.clone()));
        let place = ["Lamp.ini", "fSize"];
        change(&mut world.store, &other, place, Some("7"), false).unwrap();
        let target = world.target();
        deploy(&mut world, Some(target));
        assert_eq!(of(&mut world), start.replace("fSize=2", "fSize=7"));
        // One without a copy has the one of the mod again.
        for file in fs::read_dir(world.store.1.join("backups")).unwrap() {
            fs::write(file.unwrap().path(), "damaged").unwrap();
        }
        assert_eq!(of(&mut world), start);
        world.store.other_settings(stand_in(), "gone").unwrap_err();
        assert!(world.store.other_settings(None, &id).is_err());
    }

    #[test]
    fn what_nobody_chose_is_known_after_an_update() {
        let mut world = world();
        set(&mut world, "Lamp.ini", "bOn", Some("0")).unwrap();
        set(&mut world, "Oak", "bLeaves", Some("5")).unwrap();
        let mut update = |row: usize, name: &str, file: &str, text: &str| {
            world.rows.remove(row);
            world.add(name, &[(file, text.as_bytes())]);
            let target = world.target();
            deploy(&mut world, Some(target));
            let all = ask(&mut world);
            let mods = all["mods"].as_array().unwrap().iter();
            let settings = mods.flat_map(|one| {
                let settings = one["pages"][0]["settings"].as_array().unwrap().iter();
                settings.map(|s| (one["name"].clone(), s["id"].clone(), s["stale"].clone()))
            });
            let stale = settings.filter(|(.., stale)| *stale == true);
            let short = stale.map(|(name, id, _)| json!([name, id]));
            short.collect::<Value>()
        };
        let lamp = "SKSE/Plugins/Lamp.ini";
        // Nobody chose the size, and the switch is as the user wants it.
        let size = json!([["Lamp.ini", "fSize"]]);
        assert_eq!(update(0, "Lamps", lamp, "bOn=2\nfSize=3"), size);
        // The version right before has the new size already, but the file of the user has not.
        assert_eq!(update(2, "Lamps", lamp, "bOn=2\nfSize=3\niNew=1"), size);
        // This one brings back what the file has.
        assert_eq!(update(2, "Lamps", lamp, "bOn=2\nfSize=2"), json!([]));
        // A file that nobody changed is the new one already.
        let rain = "SKSE/Plugins/Rain.ini";
        assert_eq!(update(0, "Weather", rain, "iDrops=4"), json!([]));
        // The same goes for the file of a menu.
        let oak = "MCM/Settings/Oak.ini";
        let leaves = json!([]);
        assert_eq!(update(0, "Oak", oak, "bLeaves=7\niAge=3"), leaves);
        fs::write(data(&world).join(oak), "bLeaves=7\niAge=3\nbOwn=1").unwrap();
        let mut update = |text: &str| {
            world.rows.pop();
            world.add("Oak", &[(oak, text.as_bytes())]);
            let target = world.target();
            deploy(&mut world, Some(target));
            ask(&mut world)["mods"][1]["pages"][0]["settings"].clone()
        };
        let all = update("bLeaves=7\niAge=4");
        assert_eq!(
            (&all[0]["stale"], &all[0]["default"]),
            (&Value::Null, &json!("7"))
        );
        assert_eq!(
            (&all[1]["stale"], &all[1]["default"]),
            (&json!(true), &json!("4"))
        );
        // Back to the default means back to what the mod brought.
        set(&mut world, "Oak", "iAge", None).unwrap();
        let text = fs::read_to_string(data(&world).join(oak)).unwrap();
        assert_eq!(text, "bLeaves=7\niAge=4\nbOwn=1");
    }

    #[test]
    fn only_earlier_versions_of_a_changed_file_count() {
        let mut world = world();
        let lamp = "SKSE/Plugins/Lamp.ini";
        world.add("Others", &[(lamp, b"iOther=1")]);
        world.rows.pop();
        let version = |world: &mut World, at: i64| {
            let text = format!("iAt={at}");
            let files = [(lamp, text.as_bytes()), ("SKSE/Plugins/Next.ini", b"iNo=1")];
            world.add("Lamps", &files);
            world.rows.pop().unwrap()
        };
        let first = world.rows.remove(0);
        let versions: Vec<_> = (1..=7).map(|at| version(&mut world, at)).collect();
        world.rows.insert(0, first);
        let earlier = |world: &mut World, row| {
            world.rows[0] = row;
            world.save();
            let target = world.target();
            deploy(world, Some(target.clone()));
            let analysis = world.store.checked(&target).unwrap();
            let all = world.store.earlier(&analysis, &data(world)).unwrap();
            let texts = all.iter().map(|(folder, files)| {
                assert_eq!(files.iter().collect::<Vec<_>>(), [&lamp.to_lowercase()]);
                assert!(!folder.path().join("SKSE/Plugins/Next.ini").exists());
                fs::read_to_string(folder.path().join(lamp)).unwrap()
            });
            texts.collect::<Vec<_>>()
        };
        // Nobody changed the file, so an update brings the new one.
        assert_eq!(earlier(&mut world, versions[1].clone()), [""; 0]);
        fs::write(data(&world).join(lamp), "iAt=9").unwrap();
        let of_six = ["iAt=5", "iAt=4", "iAt=3", "iAt=2", "iAt=1"];
        assert_eq!(earlier(&mut world, versions[5].clone()), of_six);
        // The one after it is in the library too.
        assert_eq!(earlier(&mut world, versions[0].clone()), ["bOn=1\nfSize=2"]);
    }

    #[test]
    fn what_the_mods_brought_is_only_copied_if_it_is_new() {
        let mut world = world();
        let [lamp, rain] = ["skse/plugins/lamp.ini", "skse/plugins/rain.ini"];
        let renew = |world: &mut World, kept| {
            let target = world.target();
            deploy(world, Some(target.clone()));
            let analysis = world.store.checked(&target).unwrap();
            world.store.renew(kept, &analysis, &data(world)).unwrap()
        };
        let text = |all: &Originals, key| fs::read_to_string(all.path().join(key)).ok();
        let first = renew(&mut world, None);
        let brought = text(&first, rain);
        assert_eq!(text(&first, lamp).unwrap(), "bOn=1\nfSize=2");
        // One that is still there is not copied again, and one that is gone is.
        clear(&first.path().join(lamp)).unwrap();
        fs::write(first.path().join(lamp), "kept").unwrap();
        clear(&first.path().join(rain)).unwrap();
        let same = renew(&mut world, Some(first));
        assert_eq!(text(&same, lamp).unwrap(), "kept");
        assert_eq!((brought.is_some(), text(&same, rain)), (true, brought));
        // Another version, and a mod that is gone.
        world.rows.clear();
        world.add("Lamps", &[(lamp, b"bOn=3")]);
        let other = renew(&mut world, Some(same));
        assert_eq!(text(&other, lamp).unwrap(), "bOn=3");
        assert_eq!(text(&other, rain), None);
        assert_eq!(other.from.keys().collect::<Vec<_>>(), ["lamp.ini"]);
        // Another library has its own.
        let folder = other.path().to_owned();
        let mut next = super::tests::world();
        assert_ne!(renew(&mut next, Some(other)).path(), folder);
        assert!(!folder.exists());
    }

    #[test]
    fn only_a_setting_with_the_value_of_before_is_stale() {
        let setting = |id: &str, place: &str, value: Value, default: Value| json!({ "id": id, "place": place, "value": value, "default": default });
        let mods = |settings: Value| -> Vec<Mod> {
            serde_json::from_value(json!([
                { "name": "Fir", "title": "Fir", "pages": [{ "title": "", "settings": settings }] }
            ]))
            .unwrap()
        };
        let stale = |place: &str, file: &str, [value, default, was]: [Value; 3], more: Value| {
            let mut one = setting("a", place, value, default);
            let more = more.as_object().unwrap().clone();
            one.as_object_mut().unwrap().extend(more);
            let mut now = mods(json!([one]));
            let old = mods(json!([setting("a", place, Value::Null, was)]));
            note_stale(&mut now, old, &HashSet::from([file.to_owned()]));
            now[0].pages[0].settings[0].rest.contains_key("stale")
        };
        let all = || [json!(1), json!(2), json!(1)];
        let menu = "mcm/settings/fir.ini";
        assert!(stale("file", menu, all(), json!({})));
        assert!(stale("hotkeys", HOTKEYS, all(), json!({})));
        assert!(stale("save", IN_SAVES, all(), json!({ "kept": true })));
        assert!(!stale("save", IN_SAVES, all(), json!({ "kept": false })));
        assert!(!stale("file", HOTKEYS, all(), json!({})));
        assert!(!stale("hotkeys", menu, all(), json!({})));
        for values in [
            [json!(3), json!(2), json!(1)],
            [json!(1), json!(1), json!(1)],
            [json!(1), Value::Null, json!(1)],
            [Value::Null, json!(2), Value::Null],
        ] {
            assert!(!stale("file", menu, values, json!({})));
        }
    }

    #[test]
    fn of_another_profile_only_its_own_files_count() {
        let mut world = world();
        let setting = |id: &str, place: &str, value: Value, kept: Option<bool>| json!({ "id": id, "place": place, "value": value, "default": null, "kept": kept });
        let whole = |name: &str, settings: Value| json!({ "name": name, "title": name, "pages": [{ "title": "", "settings": settings }] });
        let mods = json!([
            // The first has a menu, and only what its mod says.
            whole("Elm", json!([setting("bNew", "file", json!(true), None)])),
            whole(
                "Oak",
                json!([
                    setting("iJump", "hotkeys", json!(30), None),
                    setting("bUnknown", "file", Value::Null, None),
                    setting("bGame", "game", json!(true), None),
                ])
            ),
            whole(
                "Fir",
                json!([
                    setting("bWanted", "save", json!(true), Some(true)),
                    setting("bSeen", "save", json!(true), None),
                    setting("bLeft", "save", json!(true), Some(false)),
                ])
            ),
        ]);
        let mods = mods.to_string();
        world.add("Menus", &[("MCM/Config/mods.json", mods.as_bytes())]);
        let of = |world: &mut World| {
            let id = world.target().id;
            let theirs = world.store.other_settings(stand_in(), &id).unwrap();
            let there = ["Elm", "Oak", "Fir"];
            let mut ids: Vec<_> = theirs
                .iter()
                .filter(|s| there.contains(&&*s.name))
                .collect();
            ids.retain(|s| s.id != "bLeaves");
            ids.iter().map(|s| s.id.clone()).collect::<Vec<_>>()
        };
        assert_eq!(of(&mut world), [""; 0]);
        world.add("Keys", &[("MCM/Settings/keybinds.json", b"{}")]);
        assert_eq!(of(&mut world), ["iJump"]);
        world.add("Saves", &[("SKSE/Plugins/AtriumSettings.txt", b"")]);
        assert_eq!(of(&mut world), ["iJump", "bWanted"]);
    }

    #[test]
    fn json_files_and_those_of_dmenu_are_settings_too() {
        let mut world = world();
        let shaders = "SKSE/Plugins/CommunityShaders/SettingsUser.json";
        let physics = "SKSE/Plugins/hdtSkinnedMeshConfigs/configs.json";
        let page = |ini: &str| json!({ "ini": ini, "data": [] }).to_string();
        let lamp = page(r"Data\SKSE\Plugins\Lamps\Oil.ini");
        let outside = page(r"Data\SKSE\Plugins\..\..\Skyrim.ini");
        let ours = [
            (shaders, &b"{}"[..]),
            (physics, b"{}"),
            ("SKSE/Plugins/Other/Rules.json", b"{}"),
            (
                "SKSE/Plugins/dMenu/customSettings/Oil.json",
                lamp.as_bytes(),
            ),
            (
                "SKSE/Plugins/dMenu/customSettings/Out.json",
                outside.as_bytes(),
            ),
            ("SKSE/Plugins/dMenu/customSettings/Odd.json", b"odd"),
            (
                "SKSE/Plugins/dMenu/customSettings/Own.json",
                b"\xef\xbb\xbf{}",
            ),
            ("SKSE/Plugins/Lamps/Oil.ini", b"bBurn=1"),
            ("Skyrim.ini", b"bOwn=1"),
        ];
        world.add("More", &ours);
        let target = world.target();
        deploy(&mut world, Some(target.clone()));
        let folder = data(&world);
        let mut paged = paged(&folder);
        let own = "skse/plugins/dmenu/customsettings/ini/own.ini";
        assert!(paged.remove(own).is_some());
        assert_eq!(
            paged.into_iter().collect::<Vec<_>>(),
            [(
                "skse/plugins/lamps/oil.ini".into(),
                "SKSE/Plugins/Lamps/Oil.ini".into(),
            )]
        );

        // The program gets them as the mods brought them.
        let analysis = world.store.checked(&target).unwrap();
        let first = world.store.originals(&analysis, &folder).unwrap();
        let from = &first.from;
        for key in [
            "communityshaders/settingsuser.json",
            "hdtskinnedmeshconfigs/configs.json",
            "lamps/oil.ini",
        ] {
            assert!(
                first.path().join("SKSE/Plugins").join(key).is_file(),
                "{key}"
            );
            assert!(from.contains_key(key), "{key}");
        }
        assert!(!from
            .keys()
            .any(|key| key.contains("rules") || key.contains("skyrim")));

        // They have a name of their own, and belong to a mod.
        let mods = json!([
            { "name": "dMenu/Oil.json", "title": "Oil", "file": "SKSE/Plugins/Lamps/Oil.ini", "pages": [] },
            { "name": "dMenu/Own.json", "title": "Own", "file": "SKSE/Plugins/dMenu/customSettings/ini/Own.ini", "pages": [] },
            { "name": "CommunityShaders/SettingsUser.json", "title": "Community Shaders", "pages": [{ "title": "",
              "settings": [{ "id": "a", "place": "plugin", "value": 1, "default": null }] }] },
        ]);
        fs::create_dir_all(folder.join("MCM/Config")).unwrap();
        fs::write(folder.join("MCM/Config/mods.json"), mods.to_string()).unwrap();
        let all = ask(&mut world);
        let all = all["mods"].as_array().unwrap();
        let all: Vec<_> = all[all.len() - 3..]
            .iter()
            .map(|one| json!([one["title"], one["shared"]]))
            .collect();
        let expected = [
            json!(["Oil", false]),
            json!(["Own", true]),
            json!(["Community Shaders", false]),
        ];
        assert_eq!(all, expected);

        // What changed goes into the mod of all settings, and nothing else of these folders.
        let changed = |name: &str| fs::write(folder.join(name), "bBurn=0").unwrap();
        for (name, _) in ours {
            if name != "SKSE/Plugins/dMenu/customSettings/Oil.json" {
                changed(name);
            }
        }
        save(&mut world).unwrap();
        let ours = [
            "MCM/Settings/Ash.ini",
            shaders,
            physics,
            "SKSE/Plugins/Lamps/Oil.ini",
        ];
        let rows = read_rows(&world.store.0, "default").unwrap();
        let files = world.store.list_files(&rows.last().unwrap().variant_id);
        let files: Vec<_> = files.unwrap().into_iter().map(|file| file.path).collect();
        assert_eq!(files, ours);
        for (text, private) in [
            (r#"  "token": "abc","#, true),
            (r#"  "token": "","#, false),
            (r#""Folder": "C:\\Users\\somebody""#, true),
            (r#""Title": "token""#, false),
        ] {
            assert_eq!(is_private(text), private, "{text}");
        }
    }

    #[test]
    fn files_that_belong_to_a_plugin_by_their_names_are_settings_too() {
        let plugins = ["lamp", "oil.can"].map(str::to_owned).into();
        for (name, expected) in [
            ("lamp.json", true),
            ("lamp/lamp.toml", true),
            ("lamp/usersettings.ini", true),
            ("oil.can/config.json", true),
            ("lamp/rules.json", false),
            ("lamp/deep/settings.json", false),
            ("lamp/profiles/oil.ini", true),
            ("lamp/profiles/oil.json", false),
            ("lamp/profiles/deep/oil.ini", false),
            ("other/profiles/oil.ini", false),
            ("other/settings.json", false),
            ("other.json", false),
            ("lamp/settings.txt", false),
            ("lamp.dll", false),
            ("lamp", false),
        ] {
            assert_eq!(is_of_plugin(name, &plugins), expected, "{name}");
        }
        let mut world = world();
        let config = "SKSE/Plugins/Lamp/Config.json";
        let styles = "Interface/Lamp/styles.ini";
        let ours = [
            ("SKSE/Plugins/Lamp.dll", &b"dll"[..]),
            (config, b"{\"oil\": 1}"),
            ("SKSE/Plugins/Lamp/Rules.json", b"{}"),
            ("SKSE/Plugins/Other/Config.json", b"{}"),
            // How a menu looks that the plugin draws itself.
            (styles, b"rText = #FFFFFFFF"),
            ("Interface/Other/styles.ini", b"a = 1"),
        ];
        world.add("Bright Lamp", &ours);
        let target = world.target();
        deploy(&mut world, Some(target.clone()));
        let folder = data(&world);
        let analysis = world.store.checked(&target).unwrap();
        let first = world.store.originals(&analysis, &folder).unwrap();
        let from = &first.from;
        let json: Vec<_> = from.keys().filter(|key| key.ends_with(".json")).collect();
        assert_eq!(json, ["lamp/config.json"]);
        let looks: Vec<_> = from.keys().filter(|key| key.starts_with(LOOKS)).collect();
        assert_eq!(looks, ["interface/lamp/styles.ini"]);
        assert!(first.path().join("skse/plugins/lamp/config.json").is_file());

        // They get the name of their mod, and a change goes into the mod with all changes.
        let settings = json!([{ "id": "oil", "place": "plugin", "value": 1, "default": null }]);
        let pages = json!([{ "title": "", "settings": settings }]);
        let mods = json!([
            { "name": "Lamp/Config.json", "title": "Lamp: Config", "pages": pages },
            // The plugin wrote this one itself, and nobody knows whose the last one is.
            { "name": "Lamp/Styles.ini", "title": "Lamp: Styles", "pages": pages },
            { "name": "Moss.ini", "title": "Moss", "pages": pages },
        ]);
        let named = |mods: Value| {
            let mut all: Vec<Mod> = serde_json::from_value(mods).unwrap();
            world.store.name_plugins(from, &mut all).unwrap();
            all.into_iter().map(|one| one.title).collect::<Vec<_>>()
        };
        let expected = ["Bright Lamp: Config", "Bright Lamp: Styles", "Moss"];
        assert_eq!(named(mods.clone()), expected);
        assert_eq!(named(json!([mods[1]])), ["Bright Lamp"]);
        let file = folder.join(config);
        fs::remove_file(&file).unwrap();
        fs::write(&file, "{\"oil\": 2}").unwrap();
        let look = folder.join(styles);
        fs::remove_file(&look).unwrap();
        fs::write(&look, "rText = #000000FF").unwrap();
        let made = world
            .store
            .save_mod_settings(&target, &mut |_| true)
            .unwrap();
        // The other one is `Ash.ini`, which no mod brought.
        assert_eq!((made.files, made.private.len()), (3, 0));
        let rows = read_rows(&world.store.0, "default").unwrap();
        let files = world.store.list_files(&rows.last().unwrap().variant_id);
        let has = |file: &str| {
            files
                .as_ref()
                .unwrap()
                .iter()
                .any(|own| fold(&own.path) == file)
        };
        assert!(has("skse/plugins/lamp/config.json"));
    }

    #[test]
    fn settings_have_the_name_of_their_own_mod_and_not_of_one_that_changes_them() {
        let mut world = world();
        let menu = "MCM/Config/Wick/config.json";
        let file = "SKSE/Plugins/Glow.ini";
        let ours = [
            ("SKSE/Plugins/Glow.dll", &b"dll"[..]),
            (file, b"[A]\na=1\n"),
        ];
        world.add("Glowing Lamps", &ours);
        world.add(
            "Long Burning Candles",
            &[(menu, b"{}"), ("Scripts/Moth_MCM.pex", b"")],
        );
        world.add("All in German", &[(file, b"[A]\na=2\n"), (menu, b"{ }")]);
        let target = world.target();
        deploy(&mut world, Some(target.clone()));
        let folder = data(&world);
        let analysis = world.store.checked(&target).unwrap();
        let first = world.store.originals(&analysis, &folder).unwrap();
        let one = |name: &str, title: &str, place: &str| {
            let settings = json!([{ "id": "a", "place": place, "value": 1, "default": null }]);
            json!({ "name": name, "title": title, "pages": [{ "title": "", "settings": settings }] })
        };
        let mut page = one("dMenu/Glow.json", "Glow page", "plugin");
        page["file"] = file.into();
        let mut all: Vec<Mod> = serde_json::from_value(json!([
            one("Glow.ini", "Glow", "plugin"),
            one("Wick", "LBC", "file"),
            one("moth_mcm", "long-burning candles", "save"),
            one("Moss", "Moss", "file"),
            page,
        ]))
        .unwrap();
        let sql = "UPDATE variants SET category=?1 WHERE name=?2";
        for of in [
            ("Lights", "Glowing Lamps"),
            ("Immersion", "Long Burning Candles"),
            ("Translations", "All in German"),
        ] {
            world.store.0.execute(sql, of).unwrap();
        }
        world.store.name_plugins(&first.from, &mut all).unwrap();
        world.store.note_mods(&analysis, &mut all).unwrap();
        let all: Vec<_> = all
            .iter()
            .map(|one| {
                let of = |key: &str| one.rest.get(key).and_then(Value::as_str);
                (&*one.title, of("from"), of("category"))
            })
            .collect();
        let expected = [
            ("Glowing Lamps", None, Some("Lights")),
            ("LBC", Some("Long Burning Candles"), Some("Immersion")),
            // The same, only written in another way.
            ("long-burning candles", None, Some("Immersion")),
            ("Moss", None, None),
            ("Glow page", None, Some("Lights")),
        ];
        assert_eq!(all, expected);
    }

    #[test]
    fn the_language_is_the_one_that_the_game_starts_with() {
        let world = world();
        let target = world.target();
        let documents = world.dir.path().join("Documents");
        let places = Places {
            documents: Some(documents.clone()),
            ..Places::default()
        };
        let language = || world.store.language(&target, &places).unwrap();
        let theirs = documents.join("My Games/Skyrim Special Edition");
        let mine = profile_data::folder(&world.store.1, &target.id, Group::Ini).unwrap();
        fs::create_dir_all(&theirs).unwrap();
        assert_eq!(language(), None);
        for (folder, name, text, expected) in [
            (
                &theirs,
                "Skyrim.ini",
                "[General]\nsLanguage=GERMAN\n",
                "GERMAN",
            ),
            (
                &mine,
                "Skyrim.ini",
                "[general]\r\nslanguage = FRENCH\r\n",
                "FRENCH",
            ),
            // It does not say it, or not in the right place.
            (
                &mine,
                "SkyrimCustom.ini",
                "[Other]\nsLanguage=POLISH\n",
                "FRENCH",
            ),
            (
                &mine,
                "SkyrimCustom.ini",
                "[General]\nsLanguage=\n",
                "FRENCH",
            ),
            (
                &mine,
                "SkyrimCustom.ini",
                "[General]\nsLanguage=RUSSIAN\n",
                "RUSSIAN",
            ),
        ] {
            fs::write(folder.join(name), text).unwrap();
            assert_eq!(language().as_deref(), Some(expected), "{text}");
        }
    }

    #[test]
    fn what_is_set_in_every_save_belongs_to_the_profile() {
        let mut world = world();
        let change = |world: &mut World, change: Value| {
            let target = world.target();
            let change: InSaves = serde_json::from_value(change).unwrap();
            let store = &mut world.store;
            store.set_in_saves(stand_in(), &target, &change, &mut |_| true)
        };
        let saves = |world: &mut World| {
            let saves = &ask(world)["saves"];
            json!([saves["engine"], saves["text"]])
        };
        assert_eq!(saves(&mut world), json!(["ready", ""]));
        change(&mut world, json!({ "kind": "add" })).unwrap();
        world.saved();
        change(&mut world, json!({ "kind": "add" })).unwrap();
        let mods = read_rows(&world.store.0, "default").unwrap();
        assert_eq!(mods.len(), 4);
        let deploy_own = |world: &mut World| {
            let target = world.target();
            deploy(world, Some(target));
        };
        deploy_own(&mut world);
        assert_eq!(saves(&mut world), json!(["on", ""]));
        let keep = json!({ "kind": "keep", "name": "Oak", "id": "a\tb", "on": false });
        change(&mut world, keep).unwrap();
        change(&mut world, json!({ "kind": "take", "on": true })).unwrap();
        change(&mut world, json!({ "kind": "forget", "name": "Elm" })).unwrap();
        let all = json!(["on", "keep Oak a\tb false\ntake true\nforget Elm\n"]);
        assert_eq!(saves(&mut world), all);
        // It is in no folder that all profiles share, and goes along in a mod of settings.
        deploy(&mut world, None);
        assert!(!data(&world).join(IN_SAVES).exists());
        deploy_own(&mut world);
        assert_eq!(saves(&mut world), all);
        assert_eq!(save(&mut world).unwrap()["files"], 2);
        deploy_own(&mut world);
        assert_eq!(saves(&mut world), all);
        // The part for the game stays with the mod that brought it.
        let rows = read_rows(&world.store.0, "default").unwrap();
        let files = world.store.list_files(&rows.last().unwrap().variant_id);
        let files: Vec<_> = files.unwrap().into_iter().map(|file| file.path).collect();
        let settings = ["MCM/Settings/Ash.ini", "SKSE/Plugins/AtriumSettings.txt"];
        assert_eq!(files, settings);
    }

    #[test]
    fn what_a_list_wants_in_every_save_counts_more_than_nothing() {
        let mut world = world();
        world.add("List", &[(IN_SAVES, b"take true\n")]);
        let target = world.target();
        let store = &mut world.store;
        store
            .set_in_saves(stand_in(), &target, &InSaves::Add, &mut |_| true)
            .unwrap();
        world.saved();
        let target = world.target();
        deploy(&mut world, Some(target));
        let saves = &ask(&mut world)["saves"];
        assert_eq!([&saves["engine"], &saves["text"]], ["on", "take true\n"]);
    }

    /// As a tool would, with its list in the mod.
    fn decide(world: &mut World, at: usize, list: &str) {
        let own = &OWN[at];
        let file = world.dir.path().join("list.json");
        fs::write(&file, list).unwrap();
        let from = Gathered {
            name: own.kind.into(),
            filename: made_from(own.subject),
            time: now(),
            asked: false,
            game: false,
            stays: false,
        };
        let path = own.list.to_owned();
        let mut files = BTreeMap::from([(fold(&path), (path.clone(), file.clone(), path, false))]);
        let mesh = "meshes/made.nif".to_owned();
        files.insert(mesh.clone(), (mesh.clone(), file, mesh, false));
        let target = world.target();
        let made = world
            .store
            .make_version(from, files, Some(&target), &mut |_| true);
        made.unwrap();
        world.saved();
    }
    #[test]
    fn what_the_user_chose_in_the_other_tools_goes_along() {
        let mut world = world();
        fs::remove_file(data(&world).join("MCM/Settings/Ash.ini")).unwrap();
        let again = |world: &mut World| {
            let target = world.target();
            deploy(world, Some(target));
            save(world)
        };
        let theirs = r#"{ "rules": [ { "skin": "Theirs" } ] }"#;
        world.add("Setup", &[("Atrium lists/looks.json", theirs.as_bytes())]);
        // What another mod brought stays with that mod.
        assert_eq!(again(&mut world).unwrap_err().code, "NO_CHANGED_SETTINGS");

        let outfits = r#"{"bodies":["3BA"],"leave":["meshes\\b"],"noFiles":["meshes\\a"],"presets":["3BA=Mine"],"sets":["Robe"],"without":[]}"#;
        decide(&mut world, 0, outfits);
        let made = again(&mut world).unwrap();
        let expected = json!({
            "name": "Settings of Default", "files": 0, "lists": ["outfits"], "private": [],
        });
        assert_eq!(made, expected);
        let files = |world: &World| {
            let rows = read_rows(&world.store.0, "default").unwrap();
            let files = &world.store.list_files(&rows.last().unwrap().variant_id);
            let files = files.as_ref().unwrap().iter();
            files.map(|file| file.path.clone()).collect::<Vec<_>>()
        };
        assert_eq!(files(&world), ["Atrium lists/outfits.json"]);
        let target = world.target();
        deploy(&mut world, Some(target));
        let read = |world: &World, name: &str| {
            let file = data(world).join("Atrium lists").join(name);
            serde_json::from_slice::<Value>(&fs::read(file).unwrap()).unwrap()
        };
        let answers = json!({
            "bodies": ["3BA"], "leave": ["meshes\\b"], "presets": ["3BA=Mine"], "sets": ["Robe"],
        });
        assert_eq!(read(&world, "outfits.json"), answers);

        // Without the mods of the tools, a newer version still has what the last one had.
        let mine = r#"{"rules":[],"people":{"never":["1@A.esp"],"followers":false}}"#;
        decide(&mut world, 1, mine);
        decide(&mut world, 2, mine);
        set(&mut world, "Lamp.ini", "fSize", Some("9")).unwrap();
        let made = again(&mut world).unwrap();
        let all = json!(["outfits", "clothing", "looks"]);
        assert_eq!((&made["files"], &made["lists"]), (&json!(1), &all));
        world.rows = read_rows(&world.store.0, "default").unwrap();
        for own in &OWN {
            let made = world.store.last_made(&world.rows, own.subject).unwrap();
            let id = made.unwrap().1.variant_id;
            let row = world.rows.iter_mut().find(|row| row.variant_id == id);
            row.unwrap().enabled = false;
        }
        world.save();
        set(&mut world, "Lamp.ini", "fSize", Some("7")).unwrap();
        assert_eq!(again(&mut world).unwrap()["lists"], all);
        let target = world.target();
        deploy(&mut world, Some(target));
        let mine: Value = serde_json::from_str(mine).unwrap();
        assert_eq!(read(&world, "looks.json"), mine);
        assert_eq!(read(&world, "clothing.json"), mine);
        assert!(!data(&world).join("meshes/made.nif").exists());
    }

    #[test]
    fn a_damaged_list_does_not_go_along() {
        let mut world = world();
        decide(&mut world, 2, "{ odd");
        let target = world.target();
        deploy(&mut world, Some(target));
        assert_eq!(save(&mut world).unwrap()["lists"], json!([]));
    }

    #[test]
    fn a_change_after_saving_is_not_lost() {
        // Later, somebody changes it once more, or back to what the mod brought.
        for later in ["7", "2"] {
            let mut world = world();
            let other = Action::Create {
                name: "Other".into(),
                source: Some(world.target()),
            };
            let other = world.store.execute(other).unwrap().selected_id.unwrap();
            let other = Target {
                id: other,
                revision: 1,
            };
            let ash = data(&world).join("MCM/Settings/Ash.ini");
            let lamp = data(&world).join("SKSE/Plugins/Lamp.ini");
            let read = || [&lamp, &ash].map(|file| fs::read_to_string(file).unwrap());
            let go = |world: &mut World| {
                let target = world.target();
                deploy(world, Some(target));
            };
            set(&mut world, "Lamp.ini", "fSize", Some("9")).unwrap();
            save(&mut world).unwrap();
            set(&mut world, "Lamp.ini", "fSize", Some(later)).unwrap();
            fs::write(&ash, "bLeaves=5").unwrap();
            let now = [format!("bOn=1\nfSize={later}"), "bLeaves=5".into()];
            // Another profile in between, which changes the same file, and one more deployment.
            deploy(&mut world, Some(other));
            fs::write(&ash, "bLeaves=3").unwrap();
            for _ in 0..2 {
                go(&mut world);
                assert_eq!(read(), now);
            }
            // Without a change, it is the file of the mod, so a newer version of that counts.
            save(&mut world).unwrap();
            go(&mut world);
            assert_eq!(read(), now);
            let sql = "SELECT COUNT(*) FROM kept_settings WHERE path_key LIKE '%|%' AND
                 path_key LIKE '%|'||(SELECT mod_id FROM variants WHERE id LIKE 'made-%' LIMIT 1)";
            let kept = world.store.0.query_row(sql, [], |r| r.get::<_, u32>(0));
            // The newer version does not have a file that is as its mod brought it.
            assert_eq!(kept, Ok(u32::from(later == "2")));
            // Deleting a file is still the way back to the one of the mod.
            set(&mut world, "Lamp.ini", "fSize", Some("6")).unwrap();
            save(&mut world).unwrap();
            fs::remove_file(&lamp).unwrap();
            go(&mut world);
            assert_eq!(read()[0], "bOn=1\nfSize=6");
        }
    }

    #[test]
    fn a_mod_with_older_settings_is_named_when_all_are_undone() {
        let mut world = world();
        let ash = data(&world).join("MCM/Settings/Ash.ini");
        fs::remove_file(ash).unwrap();
        let why = |world: &mut World| save(world).unwrap_err().message;
        assert!(!why(&mut world).contains("disable it"));
        set(&mut world, "Lamp.ini", "fSize", Some("9")).unwrap();
        save(&mut world).unwrap();
        set(&mut world, "Lamp.ini", "fSize", Some("2")).unwrap();
        assert!(why(&mut world).contains("still has older ones, so disable it in Mods"));
        world.rows = read_rows(&world.store.0, "default").unwrap();
        world.rows.last_mut().unwrap().enabled = false;
        world.save();
        assert!(!why(&mut world).contains("disable it"));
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
        let refused = save(&mut world).unwrap_err();
        assert!(refused.message.contains("so it stays on this PC"));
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
        let refused = world
            .store
            .mod_settings(stand_in(), &other, &Places::default())
            .unwrap_err();
        assert_eq!(refused.code, "NOT_DEPLOYED");
        let place = ["Lamp.ini", "fSize"];
        let refused = change(&mut world.store, &other, place, Some("9"), false);
        assert_eq!(refused.unwrap_err().code, "NOT_DEPLOYED");
        deploy(&mut world, None);
        let target = world.target();
        let refused = world
            .store
            .mod_settings(stand_in(), &target, &Places::default())
            .unwrap_err();
        assert_eq!(refused.code, "NOT_DEPLOYED");
    }

    #[test]
    fn a_program_that_does_not_do_its_work_says_so() {
        let mut world = world();
        let refused = set(&mut world, "Lamp.ini", "fSize", Some("refuse")).unwrap_err();
        let said = (refused.code, &*refused.message);
        assert_eq!(said, ("MOD_SETTINGS", "Not this value."));
        // Nobody needs to see the folders above Data.
        let folder = data(&world);
        fs::write(folder.join("SKSE/Plugins/Odd.ini"), [255]).unwrap();
        let odd = Path::new("SKSE").join("Plugins").join("Odd.ini");
        let odd = format!("{}: It is not UTF-8.", odd.display());
        assert_eq!(ask(&mut world)["problems"], json!([odd]));
        let refused = set(&mut world, "Odd.ini", "iOne", Some("1")).unwrap_err();
        assert_eq!(refused.message, odd);
        let target = world.target();
        let gone = world
            .store
            .mod_settings(None, &target, &Places::default())
            .unwrap_err();
        assert_eq!(gone.code, "NO_SETTINGS_PROGRAM");
        let gone = Some(world.dir.path().join("gone"));
        let gone = world
            .store
            .mod_settings(gone, &target, &Places::default())
            .unwrap_err();
        assert!(
            gone.message.starts_with("The settings program: "),
            "{gone:?}"
        );
        fs::write(folder.join("MCM/Settings/Ash.ini"), "odd=1").unwrap();
        let odd = list(&stand_in().unwrap(), &folder, &folder, None).unwrap_err();
        assert!(odd.message.starts_with("Its answer is odd: "), "{odd:?}");
        fs::write(folder.join("MCM/Settings/Ash.ini"), "hang=1").unwrap();
        let start = Instant::now();
        let short = Duration::from_millis(300);
        let hung = run(&stand_in().unwrap(), &["list"], &folder, [], short).unwrap_err();
        assert!(hung.message.contains("did not finish"), "{hung:?}");
        assert!(start.elapsed() < Duration::from_secs(20));
        // While something else changes the library, nothing changes here.
        let busy = library::lock(&world.store.1).unwrap();
        let refused = set(&mut world, "Lamp.ini", "fSize", Some("5")).unwrap_err();
        assert_eq!(refused.code, "LIBRARY_BUSY");
        // A window of a tool waits for that instead, until it shall not wait any longer.
        let refused = crate::patient(
            || Box::new(|| false),
            || set(&mut world, "Lamp.ini", "fSize", Some("5")).unwrap_err(),
        );
        assert_eq!(refused.code, "CANCELLED");
        let (busy, asked) = (Rc::new(RefCell::new(Some(busy))), Rc::new(Cell::new(0)));
        let asks = asked.clone();
        let waiter = move || -> crate::Waiter {
            let (busy, asks) = (busy.clone(), asks.clone());
            Box::new(move || {
                asks.set(asks.get() + 1);
                // The other one is done.
                if asks.get() == 3 {
                    busy.take();
                }
                true
            })
        };
        crate::patient(waiter, || {
            set(&mut world, "Lamp.ini", "fSize", Some("5")).unwrap();
        });
        assert_eq!(asked.get(), 3);
        let busy = library::lock(&world.store.1).unwrap();
        let refused = set(&mut world, "Lamp.ini", "fSize", Some("6")).unwrap_err();
        assert_eq!(refused.code, "LIBRARY_BUSY", "only what asks for it waits");
        drop(busy);
    }
}
