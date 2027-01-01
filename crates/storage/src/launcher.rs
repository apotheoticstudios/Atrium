//! Offline launch preparation. Only a native picker supplies new filesystem
//! paths. Inspecting a game never starts it or writes into its installation.
//! The desktop starts programs, with what `tool_start` or `game_path` gives it.
mod bodyslide;
mod change;
mod compat;
mod from_mods;
mod install;
mod nemesis;
mod pandora;
pub(crate) mod programs;
mod steam;
mod tools;
mod version;
use crate::{
    check, library,
    path_key::plain_path,
    plugins,
    preview::{Analysis, ROOT},
    priority,
    profile_data::{self, Group, ProfileData},
    screen::Screen,
    unpack, Failure, Inspect, Result, Store, Target,
};
pub(crate) use change::stopped as version_stopped;
pub use from_mods::Offer;
pub use install::Installation;
pub(crate) use install::{is_game, regular as is_regular, small_text};
pub use programs::{runtimes, Programs, SetUp, ToolFolders};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
pub use steam::Page as SteamPage;
pub(crate) use steam::{order, tail};
pub(crate) use tools::kind_of;
use tools::startable;
pub use tools::{Tool, ToolStart};
pub(crate) use version::version_of;
#[cfg(test)]
pub(crate) use version::{fixture, fixture_of};

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum LaunchAction {
    Status {},
    Choose {},
    Detect {},
    Demo {},
    BindDemo {},
    Forget {},
    Check {},
    AddTool {},
    Show {
        group: Group,
    },
    Import {
        group: Group,
    },
    Export {
        group: Group,
    },
    RunGame {
        skse: bool,
        /// Without one, Skyrim runs in the size that its own files say.
        #[serde(default)]
        screen: Option<Screen>,
    },
    RunTool {
        id: String,
    },
    RemoveTool {
        id: String,
    },
    RenameTool {
        id: String,
        name: String,
    },
    SetArguments {
        id: String,
        arguments: String,
    },
    PinTool {
        id: String,
        pinned: bool,
    },
    /// Says where the program of a tool is now.
    FindTool {
        id: String,
    },
    /// Adds these kinds of tools that the profile has in its mods.
    SetUpTools {
        kinds: Vec<String>,
    },
    /// Names every tool once.
    OrderTools {
        ids: Vec<String>,
    },
}

#[derive(Debug, Serialize)]
pub struct LaunchState {
    pub game: Option<Installation>,
    pub platform: &'static str,
    pub data: Option<ProfileData>,
    pub tools: Vec<Tool>,
    /// What the mods of the profile have besides, and Atrium could set up.
    pub offers: Vec<Offer>,
    /// Lists no more than 20 of the problems with plugins and files.
    pub checks: Vec<Check>,
    /// How many problems block the launch, listed or not.
    pub blockers: usize,
    pub report: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Check {
    pub label: String,
    pub detail: String,
    pub level: &'static str,
    /// The files that a check has something against.
    pub found: Option<Found>,
}
#[derive(Debug, Serialize)]
pub struct Found {
    /// Which check it was, such as "archive_unused".
    pub code: &'static str,
    /// No more than 100 of the names.
    pub files: Vec<String>,
    pub count: usize,
    /// The versions of mods that have them.
    #[serde(skip)]
    pub mods: Vec<String>,
}
/// A version of Skyrim as people write it, without the last of its four numbers.
fn short(version: &str) -> &str {
    version.strip_suffix(".0").unwrap_or(version)
}
/// Each of them once, and no more than 100.
pub(crate) fn distinct(ids: impl Iterator<Item = String>) -> Vec<String> {
    let ids: std::collections::BTreeSet<_> = ids.collect();
    ids.into_iter().take(100).collect()
}
impl Check {
    fn new(label: &str, level: &'static str, detail: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            level,
            detail: detail.into(),
            found: None,
        }
    }
}

const INVALID_VERSION: Failure = Failure::new(
    "INVALID_VERSION",
    "Atrium does not know this version of Skyrim.",
);
const PROFILE: Failure = Failure::new("NO_PROFILE", "Choose a profile first.");
const NO_PICK: Failure = Failure::new("NO_SELECTION", "Choose a local file or folder.");
const TOOL: Failure = Failure::new(
    "INVALID_TOOL",
    "Choose an installed Mac application or a Windows executable. Links are not supported.",
);

/// A text in the registry, such as where a program is.
#[cfg(windows)]
pub(crate) fn registered(
    root: windows_sys::Win32::System::Registry::HKEY,
    key: windows_sys::core::PCWSTR,
    name: windows_sys::core::PCWSTR,
) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_SZ};
    let mut text = [0u16; 1024];
    let mut size = std::mem::size_of_val(&text) as u32;
    // SAFETY: both names end in NUL, and `size` is the size of `text`.
    let code = unsafe {
        RegGetValueW(
            root,
            key,
            name,
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let end = text.iter().position(|unit| *unit == 0)?;
    (code == 0 && end > 0).then(|| std::ffi::OsString::from_wide(&text[..end]).into())
}

/// Where GOG and Epic say that they installed Skyrim or anything else.
fn other_stores() -> Vec<(PathBuf, &'static str)> {
    let mut folders = Vec::new();
    #[cfg(windows)]
    {
        use windows_sys::{w, Win32::System::Registry::HKEY_LOCAL_MACHINE};
        // The numbers that Vortex, Wrye Bash and MO2 look for.
        let keys = [
            w!("SOFTWARE\\WOW6432Node\\GOG.com\\Games\\1711230643"),
            w!("SOFTWARE\\WOW6432Node\\GOG.com\\Games\\1801825368"),
            w!("SOFTWARE\\WOW6432Node\\GOG.com\\Games\\1162721350"),
        ];
        for key in keys {
            folders.extend(registered(HKEY_LOCAL_MACHINE, key, w!("path")).map(|p| (p, "gog")));
        }
    }
    if let Some(data) = std::env::var_os("ProgramData") {
        let manifests = PathBuf::from(data).join("Epic/EpicGamesLauncher/Data/Manifests");
        folders.extend(install::epic(&manifests).into_iter().map(|p| (p, "epic")));
    }
    folders
}

/// Where Steam may be, the likeliest place first.
pub fn steam_roots() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(windows)]
    {
        use windows_sys::{w, Win32::System::Registry::HKEY_CURRENT_USER};
        // People install Steam in any folder.
        let (key, name) = (w!("Software\\Valve\\Steam"), w!("SteamPath"));
        dirs.extend(registered(HKEY_CURRENT_USER, key, name));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        dirs.push(home.join("Library/Application Support/Steam"));
        dirs.push(home.join(".local/share/Steam"));
    }
    for key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(root) = std::env::var_os(key) {
            dirs.push(PathBuf::from(root).join("Steam"))
        }
    }
    dirs
}

/// Files of mods that make Skyrim crash at the start. It looks at everything in Data, and the path
/// with the folder of the game in front of it can have 259 characters. Measured with 1.6.1170.
fn long_paths(data: &Path, analysis: &Analysis) -> Option<Check> {
    const MOST: usize = 259;
    let count = |text: &str| text.encode_utf16().count();
    let before = count(&plain_path(&data.to_string_lossy())) + 1;
    let files = analysis.files.iter();
    let files = files.filter(|file| !file.key.starts_with(ROOT));
    let long = files.filter_map(|file| {
        let over = (before + count(&file.path)).checked_sub(MOST + 1)? + 1;
        Some((over, file))
    });
    let mut long: Vec<_> = long.collect();
    long.sort_by_key(|(over, _)| std::cmp::Reverse(*over));
    let (over, worst) = long.first()?;
    let owner = analysis.labels.get(&worst.winner_id);
    let owner = owner.unwrap_or(&worst.winner_id);
    let more = match long.len() {
        1 => String::new(),
        n => format!(" In all, {n} files are too long."),
    };
    let s = if *over == 1 { "" } else { "s" };
    let detail = format!("Skyrim would crash at the start. {} from {owner} is {over} character{s} too long, counted with the folder of the game.{more} Disable the mod, or move the game to a folder with a shorter path.", worst.path);
    Some(Check {
        found: Some(Found {
            code: "path_too_long",
            count: long.len(),
            files: long.iter().take(100).map(|(_, f)| f.path.clone()).collect(),
            mods: distinct(long.iter().map(|(_, f)| f.winner_id.clone())),
        }),
        ..Check::new("Path too long", "blocked", detail)
    })
}

impl Store {
    pub(crate) fn selected_game(&self) -> Result<Option<Installation>> {
        let row = self
            .0
            .query_row("SELECT path,source FROM game_installation", [], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .optional()?;
        Ok(row.map(|(path, source)| install::inspect(Path::new(&path), &source)))
    }
    fn remember_game(&self, game: Installation) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO game_installation(singleton,path,source) VALUES(1,?1,?2)",
            params![game.folder, game.source],
        )?;
        Ok(())
    }
    /// The program that starts Skyrim, unless a launch check has something against it. Ask with
    /// `last` right before starting it. That also compares every file of the profile, which can
    /// take minutes the first time.
    pub fn game_path(&mut self, target: Option<Target>, skse: bool, last: bool) -> Result<PathBuf> {
        if last {
            let _guard = library::lock(&self.1)?;
            self.clear_folders();
        }
        let state = self.launch_state(target, last, false, None)?;
        if let Some(check) = state.checks.iter().find(|c| c.level == "blocked") {
            let mut message = format!("Skyrim was not started. {}: {}", check.label, check.detail);
            if state.blockers > 1 {
                message += &format!(" Open Problems to see all {}.", state.blockers);
            }
            return Err(Failure {
                code: "LAUNCH_BLOCKED",
                message: message.into(),
            });
        }
        let game = self.selected_game()?;
        let wrong = game.as_ref().filter(|game| skse && game.skse);
        if let Some(problem) = wrong.and_then(compat::skse_problem) {
            return Err(Failure {
                code: "LAUNCH_BLOCKED",
                message: format!("Skyrim was not started. SKSE: {problem}").into(),
            });
        }
        game.filter(|game| if skse { game.skse } else { game.source != "demo" })
            .and_then(|game| startable(Path::new(&game.folder)))
            .map(|folder| folder.join(if skse { install::SKSE } else { install::GAME }))
            .ok_or(Failure::new(
                "NO_PROGRAM",
                "The selected game folder does not have this program. Choose your Skyrim folder in Settings.",
            ))
    }
    pub fn show_group(&self, target: &Target, group: Group) -> Result<PathBuf> {
        let _lock = library::lock(&self.1)?;
        check(&self.0, target)?;
        profile_data::folder(&self.1, &target.id, group)
    }

    pub fn launcher(
        &mut self,
        target: Option<Target>,
        action: LaunchAction,
        picked: Option<&Path>,
    ) -> Result<LaunchState> {
        if let Some(target) = &target {
            check(&self.0, target)?;
        }
        let id = || target.as_ref().map(|p| p.id.as_str()).ok_or(PROFILE);
        let choice = || picked.ok_or(NO_PICK);
        let checking = matches!(action, LaunchAction::Check {});
        match action {
            LaunchAction::Status {} => (),
            LaunchAction::Check {} => {
                id()?;
            }
            LaunchAction::Choose {} => self.remember_game(install::manual(choice()?, "manual")?)?,
            LaunchAction::Demo {} => {
                let _lock = library::lock(&self.1)?;
                self.remember_game(install::demo(&self.catalogue())?)?;
            }
            LaunchAction::BindDemo {} => {
                let game = self
                    .selected_game()?
                    .filter(|g| g.valid && g.source == "demo")
                    .ok_or(install::INVALID)?;
                let root = self.catalogue().with_extension("demo").canonicalize()?;
                if root != Path::new(&game.folder) {
                    return Err(install::INVALID);
                }
                self.choose_target(&root.join("Data"))?;
            }
            LaunchAction::Forget {} => {
                self.0.execute("DELETE FROM game_installation", [])?;
            }
            LaunchAction::Detect {} => {
                self.remember_game(install::detect(steam_roots(), other_stores())?)?
            }
            LaunchAction::AddTool {} => self.add_tool(choice()?, target.as_ref())?,
            LaunchAction::FindTool { id } => self.find_tool(&id, choice()?)?,
            LaunchAction::SetUpTools { kinds } => self.set_up_tools(target.as_ref(), &kinds)?,
            LaunchAction::RemoveTool { id } => self.remove_tool(&id)?,
            LaunchAction::RenameTool { id, name } => self.rename_tool(&id, &name)?,
            LaunchAction::SetArguments { id, arguments } => self.set_arguments(&id, &arguments)?,
            LaunchAction::PinTool { id, pinned } => self.pin_tool(&id, pinned, target.as_ref())?,
            LaunchAction::OrderTools { ids } => self.order_tools(&ids)?,
            LaunchAction::Import { group } | LaunchAction::Export { group } => {
                let _lock = library::lock(&self.1)?;
                let tx = self
                    .0
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                check(&tx, target.as_ref().ok_or(PROFILE)?)?;
                if matches!(action, LaunchAction::Import { .. }) {
                    profile_data::import(&self.1, id()?, group, choice()?)?;
                } else {
                    let destination = choice()?;
                    let parent = destination.canonicalize()?;
                    let game: Option<String> = tx
                        .query_row("SELECT path FROM game_installation", [], |r| r.get(0))
                        .optional()?;
                    let deployed: Option<String> = tx
                        .query_row("SELECT folder FROM deployment", [], |r| r.get(0))
                        .optional()?;
                    if [game, deployed]
                        .into_iter()
                        .flatten()
                        .any(|p| parent.starts_with(p))
                    {
                        return Err(Failure::new(
                            "PROTECTED_FOLDER",
                            "Export to a separate folder outside the selected game and deployment.",
                        ));
                    }
                    profile_data::export(&self.1, id()?, group, destination)?;
                }
                tx.commit()?;
            }
            // The desktop handles these native operations separately.
            LaunchAction::Show { .. }
            | LaunchAction::RunGame { .. }
            | LaunchAction::RunTool { .. } => return Err(NO_PICK),
        }
        self.launch_state(target, checking, checking, None)
    }

    /// `checking` compares every file. `warnings` also looks for what does not stop a start.
    /// With `spare`, this is a check that gives way to whatever else needs the library. It ends once
    /// `spare` answers false.
    pub(crate) fn launch_state(
        &mut self,
        target: Option<Target>,
        checking: bool,
        warnings: bool,
        spare: Option<&mut unpack::Report<'_>>,
    ) -> Result<LaunchState> {
        let guard = library::lock(&self.1)?;
        let _spare = spare.is_some().then(library::Spare::begin);
        // Dropped before `_spare`, so that whoever waits for that finds the library free.
        let _guard = guard;
        let mut go_on = |_| true;
        let progress = spare.unwrap_or(&mut go_on);
        let game = self.selected_game()?;
        let in_mods = self.in_mods(target.as_ref())?;
        let deployed = self.deployment_state()?;
        let data = target
            .as_ref()
            .map(|p| {
                check(&self.0, p)?;
                profile_data::summary(&self.1, &p.id)
            })
            .transpose()?;
        let platform = if cfg!(target_os = "macos") {
            "macOS"
        } else if cfg!(windows) {
            "Windows"
        } else {
            "Linux"
        };
        let mut checks = Vec::new();
        let stopped = game
            .as_ref()
            .and_then(|game| change::stopped(Path::new(&game.folder)));
        match &game {
            // Files can be missing then, so nothing else about the folder means anything.
            _ if stopped.is_some() => checks.extend(
                stopped.map(|failure| Check::new("Skyrim version", "blocked", failure.message)),
            ),
            None => checks.push(Check::new(
                "Game folder",
                "blocked",
                "Choose a game folder or use the demo.",
            )),
            Some(g) if !g.valid => checks.push(Check::new(
                "Game folder",
                "blocked",
                "The selected installation is missing or incomplete. Choose it again.",
            )),
            Some(g) if g.source == "demo" => checks.push(Check::new(
                "Demo folder",
                "ok",
                "The offline test folder is ready. It contains no game executable.",
            )),
            Some(g) => {
                checks.push(Check::new(
                    "Game files",
                    "ok",
                    "Found SkyrimSE.exe and Data/Skyrim.esm.",
                ));
                checks.push(match &g.runtime {
                    Some(v) => Check::new("Runtime", "ok", format!("Skyrim SE {}", short(v))),
                    None => Check::new(
                        "Runtime",
                        "blocked",
                        "Atrium could not read the version from SkyrimSE.exe. Repair the game in Steam, or choose another folder.",
                    ),
                });
                checks.push(match compat::skse_problem(g) {
                    _ if !g.skse => Check::new(
                        "SKSE",
                        "warning",
                        match &g.runtime {
                            Some(v) => format!("Many mods need it. Get the file for Skyrim {} and unpack it next to SkyrimSE.exe.", short(v)),
                            None => "Many mods need it. It belongs next to SkyrimSE.exe.".into(),
                        },
                    ),
                    Some(problem) => Check::new("SKSE", "warning", problem),
                    None => Check::new("SKSE", "ok", "Installed for this version of Skyrim."),
                });
            }
        }
        if deployed.recovery.is_some() {
            checks.push(Check::new(
                "Recovery",
                "blocked",
                "Recover the interrupted deployment before continuing.",
            ));
        }
        if let Some(t) = &target {
            let item = match deployed.deployed.as_ref() {
                Some(_) if deployed.missing => Check::new(
                    "Deployment",
                    "blocked",
                    "The target folder moved or was replaced. Open Deployment to fix this.",
                ),
                Some(_) if deployed.has(t) => Check::new(
                    "Deployment",
                    "ok",
                    match deployed.game {
                        true => "This saved revision is deployed to Skyrim.",
                        false => "This saved revision is deployed to a test folder.",
                    },
                ),
                // Skyrim would start with the files of something else.
                _ if deployed.game => Check::new(
                    "Deployment",
                    "blocked",
                    "Skyrim does not have the files of this profile as it is now. Deploy it first.",
                ),
                Some(_) => Check::new(
                    "Deployment",
                    "warning",
                    "A different profile or revision is deployed to the test folder.",
                ),
                None => Check::new(
                    "Deployment",
                    "warning",
                    "No profile is deployed. You can still check the saved file list.",
                ),
            };
            checks.push(item);
        } else {
            checks.push(Check::new("Profile", "blocked", "Select a saved profile."));
        }
        let mut blockers = checks.iter().filter(|c| c.level == "blocked").count();
        let mut report = None;
        if checking {
            let selected = target.ok_or(PROFILE)?;
            let id = selected.id.clone();
            if let Some(g) = game.as_ref().filter(|g| g.valid) {
                let folder = Path::new(&g.folder).join("Data");
                let scan = self.inspect_locked(
                    Inspect {
                        target: selected,
                        draft: None,
                    },
                    Some(&folder),
                    progress,
                )?;
                let enabled = scan.order.iter().filter(|r| r.enabled).count();
                let analysis = scan.analysis.ok_or_else(|| priority::CIRCLE)?;
                if let Some(check) = long_paths(&folder, &analysis) {
                    blockers += 1;
                    checks.push(check);
                }
                let total = analysis.files.len();
                let add = analysis
                    .files
                    .iter()
                    .filter(|f| f.operation.as_deref() == Some("add"))
                    .count();
                let replace = analysis
                    .files
                    .iter()
                    .filter(|f| f.operation.as_deref() == Some("replace"))
                    .count();
                let mut problems = match self.load_order(&id, &analysis) {
                    Ok(mut list) => {
                        // An update comes before Skyrim. Only right before that it counts too.
                        if let Some(ours) = self.repairs(&id)?.filter(|_| warnings) {
                            let own = |plugin: &&mut plugins::Plugin| {
                                plugin.variant_id.as_ref() == Some(&ours)
                            };
                            list.iter_mut().filter(own).for_each(|p| p.missing.clear());
                        }
                        let problems = plugins::problems(&list);
                        let on = || list.iter().filter(|plugin| plugin.enabled);
                        if problems.is_empty() && list.iter().any(|plugin| !plugin.fixed) {
                            let light = on().filter(|plugin| plugin.light).count();
                            checks.push(Check::new(
                                "Plugins",
                                "ok",
                                format!(
                                    "{} are active, {light} of them light. Nothing they need is missing.",
                                    on().count()
                                ),
                            ));
                        }
                        if warnings {
                            checks.extend(self.compat_checks(&id, g, &list, &analysis));
                        }
                        problems
                    }
                    Err(failure) => vec![("Plugins".to_owned(), failure.message.into_owned())],
                };
                for b in &analysis.blockers {
                    let label = if b.path.is_empty() { "Files" } else { &b.path };
                    problems.push((label.to_owned(), b.message.clone()));
                }
                let n = problems.len();
                blockers += n;
                for (label, detail) in problems.into_iter().take(20) {
                    checks.push(Check::new(&label, "blocked", detail));
                }
                if n > 20 {
                    checks.push(Check::new(
                        "More issues",
                        "blocked",
                        format!(
                            "{} further issues. Conflicts lists those with files.",
                            n - 20
                        ),
                    ))
                }
                if analysis.blockers.is_empty() {
                    checks.push(Check::new(
                        "File comparison",
                        "ok",
                        format!(
                            "{add} to add, {replace} to replace, {} unchanged.",
                            total - add - replace
                        ),
                    ))
                }
                let plural = |n| if n == 1 { "" } else { "s" };
                report = Some(format!(
                    "{enabled} active mod{} · {total} winning file{} · {blockers} blocker{}. No files were deployed and no game was started.",
                    plural(enabled), plural(total), plural(blockers)
                ));
            } else {
                report =
                    Some("Checks stopped because the selected game folder is unavailable.".into());
            }
        }
        Ok(LaunchState {
            game: game.map(|game| Installation {
                folder: plain_path(&game.folder),
                ..game
            }),
            platform,
            data,
            tools: self.tools(&in_mods)?,
            offers: self.offers(&in_mods)?,
            checks,
            blockers,
            report,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn skyrim_only_starts_from_its_own_folder_while_no_check_blocks_it() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Skyrim Special Edition");
        fs::create_dir_all(root.join("Data")).unwrap();
        fs::write(root.join(install::GAME), version::fixture()).unwrap();
        fs::write(root.join("Data/Skyrim.esm"), "marker").unwrap();
        let mut store = Store::open(&tmp.path().join("local.db")).unwrap();
        let target = |revision| {
            Some(Target {
                id: "default".into(),
                revision,
            })
        };
        let refused = |result: Result<PathBuf>| result.unwrap_err().code;
        assert_eq!(
            refused(store.game_path(target(1), false, true)),
            "LAUNCH_BLOCKED"
        );

        let pick = LaunchAction::Choose {};
        store.launcher(target(1), pick, Some(&root)).unwrap();
        let folder = plain_path(root.canonicalize().unwrap().to_str().unwrap());
        assert_eq!(
            store.game_path(target(1), false, true).unwrap(),
            Path::new(&folder).join("SkyrimSE.exe")
        );
        assert_eq!(
            refused(store.game_path(target(1), true, true)),
            "NO_PROGRAM"
        );
        fs::write(root.join(install::SKSE), "loader").unwrap();
        fs::write(root.join("skse64_1_6_1170.dll"), "code").unwrap();
        assert_eq!(
            store.game_path(target(1), true, true).unwrap(),
            Path::new(&folder).join("skse64_loader.exe")
        );
        assert_eq!(
            refused(store.game_path(target(9), true, true)),
            "STALE_PROFILE"
        );
        // Nothing would run the checks if either of them were a tool.
        for name in [install::GAME, install::SKSE] {
            let add = store.launcher(None, LaunchAction::AddTool {}, Some(&root.join(name)));
            assert_eq!(add.unwrap_err().code, "GAME_TOOL");
        }

        // These mods have no file list. Only the last look finds that, since it takes longer.
        for i in 0..30 {
            let sql = format!(
                "INSERT INTO variants(id,mod_id,name,version,category,author)
                 VALUES('v{i}','m{i}','Mod {i}','1','','');
                 INSERT INTO profile_mods(profile_id,position,variant_id,enabled)
                 VALUES('default',{i},'v{i}',1);"
            );
            store.0.execute_batch(&sql).unwrap();
        }
        assert!(store.game_path(target(1), false, false).is_ok());
        let failure = store.game_path(target(1), false, true).unwrap_err();
        assert_eq!(failure.code, "LAUNCH_BLOCKED");
        assert_eq!(
            failure.message,
            "Skyrim was not started. Files: Mod 0 1 has no file list in the library. Import its archive again, or disable it. Open Problems to see all 30."
        );
        let state = store.launcher(target(1), LaunchAction::Check {}, None);
        let state = state.unwrap();
        let listed = state.checks.iter().filter(|c| c.level == "blocked");
        assert_eq!((listed.count(), state.blockers), (21, 30));

        // Skyrim crashes with one more, counted with its own folder.
        let digest = "ca978112ca1bbdcafac231b39a23dc4da786eff8147c4e72b9807785afee48bb";
        fs::write(store.1.join("blobs").join(digest), "a").unwrap();
        let start = format!("{folder}/Data/").encode_utf16().count();
        for (length, starts) in [(259, true), (260, false)] {
            let path = format!(
                "meshes/{}/{}",
                "a".repeat(80),
                "b".repeat(length - start - 88)
            );
            let sql = format!(
                "DELETE FROM profile_mods; DELETE FROM archives;
                 INSERT INTO archives(variant_id,digest,filename,bytes,expanded_bytes,file_count)
                 VALUES('v0','{digest}','a.zip',1,1,2);
                 INSERT INTO variant_files(variant_id,path_key,display_path,digest,bytes)
                 VALUES('v0','{path}','{path}','{digest}',1),('v0','root/{path}{path}','Root/{path}{path}','{digest}',1);
                 INSERT INTO profile_mods(profile_id,position,variant_id,enabled) VALUES('default',0,'v0',1);");
            store.0.execute_batch(&sql).unwrap();
            let result = store.game_path(target(1), false, true);
            assert_eq!(result.is_ok(), starts, "{result:?}");
            let state = store.launcher(target(1), LaunchAction::Check {}, None);
            let found = state
                .unwrap()
                .checks
                .into_iter()
                .filter_map(|c| c.found.zip(Some(c.detail)));
            let mut long = found.filter(|(found, _)| found.code == "path_too_long");
            assert_eq!(
                long.next().map(|(found, _)| found.files),
                (!starts).then(|| vec![path.clone()])
            );
            if let Err(failure) = result {
                assert!(failure
                    .message
                    .contains(&format!("{path} from Mod 0 1 is 1 character too long")));
            }
        }

        fs::write(root.join(install::GAME), "not a program").unwrap();
        let failure = store.game_path(target(1), false, false).unwrap_err();
        assert!(failure.message.contains("Runtime"));
        let demo = LaunchAction::Demo {};
        store.launcher(target(1), demo, None).unwrap();
        assert_eq!(
            refused(store.game_path(target(1), false, false)),
            "NO_PROGRAM"
        );
    }
}
