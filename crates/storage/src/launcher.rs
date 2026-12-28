//! Offline launch preparation. Only a native picker supplies new filesystem
//! paths. Inspecting a game never starts it or writes into its installation.
//! The desktop starts programs, with the path that `tool_path` or `game_path` gives it.
mod install;
mod version;
use crate::{
    check, library,
    path_key::plain_path,
    plugins,
    preview::real_directory,
    profile_data::{self, Group, ProfileData},
    Failure, Inspect, Result, Store, Target,
};
pub(crate) use install::small_text;
pub use install::Installation;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
#[cfg(test)]
pub(crate) use version::fixture;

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
    Show { group: Group },
    Import { group: Group },
    Export { group: Group },
    RunGame { skse: bool },
    RunTool { id: String },
    RemoveTool { id: String },
}

#[derive(Debug, Serialize)]
pub struct LaunchState {
    pub game: Option<Installation>,
    pub platform: &'static str,
    pub data: Option<ProfileData>,
    pub tools: Vec<Tool>,
    /// Lists no more than 20 of the problems with plugins and files.
    pub checks: Vec<Check>,
    /// How many problems block the launch, listed or not.
    pub blockers: usize,
    pub report: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub path: String,
    pub status: &'static str,
}
#[derive(Debug, Serialize)]
pub struct Check {
    pub label: String,
    pub detail: String,
    pub level: &'static str,
}
impl Check {
    fn new(label: &str, level: &'static str, detail: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            level,
            detail: detail.into(),
        }
    }
}

const PROFILE: Failure = Failure::new("NO_PROFILE", "Choose a profile first.");
const NO_PICK: Failure = Failure::new("NO_SELECTION", "Choose a local file or folder.");
const TOOL: Failure = Failure::new(
    "INVALID_TOOL",
    "Choose an installed Mac application or a Windows executable. Links are not supported.",
);
const GAME_TOOL: Failure = Failure::new(
    "GAME_TOOL",
    "Skyrim and SKSE are not tools. Choose the game folder here, then start them from the Run box in Mod Organizer.",
);

fn app_bundle(path: &Path) -> bool {
    path.extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("app"))
        && real_directory(path)
        && real_directory(&path.join("Contents"))
        && install::regular(&path.join("Contents/Info.plist"))
}
/// The spelling to start a program with, if it leads back to the same file. Windows ignores a dot
/// or space at the end of a folder's name there, and could find another program.
fn startable(path: &Path) -> Option<PathBuf> {
    let plain = PathBuf::from(plain_path(path.to_str()?));
    (path.is_absolute() && plain.canonicalize().ok()? == path).then_some(plain)
}
/// These need the launch checks, which tools do without.
fn starts_game(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default();
    [install::GAME, install::SKSE]
        .iter()
        .any(|game| name.eq_ignore_ascii_case(game))
}
fn tool_status(path: &Path) -> &'static str {
    let is_exe = path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("exe"));
    let runs_here = if app_bundle(path) {
        cfg!(target_os = "macos")
    } else if is_exe && install::regular(path) {
        cfg!(windows) && !starts_game(path)
    } else {
        return "missing";
    };
    match startable(path) {
        None => "missing",
        Some(_) if runs_here => "ready",
        Some(_) => "unsupported",
    }
}

/// Where Steam says it is, since people install it in any folder.
#[cfg(windows)]
fn registered_steam() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::{
        w,
        Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ},
    };
    let mut text = [0u16; 1024];
    let mut size = std::mem::size_of_val(&text) as u32;
    // SAFETY: both names end in NUL, and `size` is the size of `text`.
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Valve\\Steam"),
            w!("SteamPath"),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let end = text.iter().position(|unit| *unit == 0)?;
    (code == 0 && end > 0).then(|| std::ffi::OsString::from_wide(&text[..end]).into())
}

fn steam_roots() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(windows)]
    dirs.extend(registered_steam());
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
    fn tools(&self) -> Result<Vec<Tool>> {
        let mut query = self
            .0
            .prepare("SELECT id,name,path FROM local_tools ORDER BY name COLLATE NOCASE,id")?;
        let tools = query
            .query_map([], |r| {
                let path: String = r.get(2)?;
                Ok(Tool {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    status: tool_status(Path::new(&path)),
                    path: plain_path(&path),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(tools)
    }
    fn add_tool(&self, selected: &Path) -> Result<()> {
        if !app_bundle(selected) && !install::regular(selected) {
            return Err(TOOL);
        }
        if starts_game(selected) {
            return Err(GAME_TOOL);
        }
        let path = selected.canonicalize().map_err(|_| TOOL)?;
        let name = path.file_stem().and_then(|v| v.to_str()).ok_or(TOOL)?;
        let text = path.to_str().ok_or(TOOL)?;
        if text.chars().any(char::is_control) || tool_status(&path) == "missing" {
            return Err(TOOL);
        }
        self.0.execute(
            "INSERT INTO local_tools(id,name,path) VALUES(lower(hex(randomblob(16))),?1,?2)
             ON CONFLICT(path) DO NOTHING",
            params![name, text],
        )?;
        Ok(())
    }

    /// Re-resolve the opaque ID again after native user confirmation.
    pub fn tool_path(&self, id: &str) -> Result<PathBuf> {
        let path = self
            .0
            .query_row("SELECT path FROM local_tools WHERE id=?1", [id], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
            .ok_or(TOOL)?;
        Some(Path::new(&path))
            .filter(|path| tool_status(path) == "ready")
            .and_then(startable)
            .ok_or(Failure::new(
                "TOOL_UNAVAILABLE",
                "This tool was moved or deleted, or it does not run on this computer.",
            ))
    }
    /// The program that starts Skyrim, unless a launch check has something against it. Ask with
    /// `last` right before starting it. That also compares every file of the profile, which can
    /// take minutes the first time.
    pub fn game_path(&mut self, target: Option<Target>, skse: bool, last: bool) -> Result<PathBuf> {
        let state = self.launch_state(target, last)?;
        if let Some(check) = state.checks.iter().find(|c| c.level == "blocked") {
            let mut message = format!("Skyrim was not started. {}: {}", check.label, check.detail);
            if state.blockers > 1 {
                message += &format!(
                    " Run the checks in Launcher to see all {} blockers.",
                    state.blockers
                );
            }
            return Err(Failure {
                code: "LAUNCH_BLOCKED",
                message: message.into(),
            });
        }
        self.selected_game()?
            .filter(|game| if skse { game.skse } else { game.source != "demo" })
            .and_then(|game| startable(Path::new(&game.folder)))
            .map(|folder| folder.join(if skse { install::SKSE } else { install::GAME }))
            .ok_or(Failure::new(
                "NO_PROGRAM",
                "The selected game folder does not have this program. Choose your Skyrim folder in Launcher.",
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
                self.remember_game(install::demo(&self.1)?)?;
            }
            LaunchAction::BindDemo {} => {
                let game = self
                    .selected_game()?
                    .filter(|g| g.valid && g.source == "demo")
                    .ok_or(install::INVALID)?;
                let root = self.1.with_extension("demo").canonicalize()?;
                if root != Path::new(&game.folder) {
                    return Err(install::INVALID);
                }
                self.choose_target(&root.join("Data"))?;
            }
            LaunchAction::Forget {} => {
                self.0.execute("DELETE FROM game_installation", [])?;
            }
            LaunchAction::Detect {} => self.remember_game(install::detect(steam_roots())?)?,
            LaunchAction::AddTool {} => self.add_tool(choice()?)?,
            LaunchAction::RemoveTool { id } => {
                self.0
                    .execute("DELETE FROM local_tools WHERE id=?1", [id])?;
            }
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
        self.launch_state(target, checking)
    }

    fn launch_state(&mut self, target: Option<Target>, checking: bool) -> Result<LaunchState> {
        let _guard = library::lock(&self.1)?;
        let game = self.selected_game()?;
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
        match &game {
            None => checks.push(Check::new(
                "Game folder",
                "blocked",
                "Choose a game folder or create a demo.",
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
                    Some(v) => Check::new("Runtime", "ok", format!("Skyrim SE {v}")),
                    None => Check::new(
                        "Runtime",
                        "blocked",
                        "Could not read a supported 64-bit executable version.",
                    ),
                });
                checks.push(if g.skse {
                    Check::new(
                        "SKSE",
                        "ok",
                        "Loader present. Compatibility has not been checked.",
                    )
                } else {
                    Check::new("SKSE", "warning", "Optional loader not found.")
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
                    "The test folder moved or was replaced. Open Deployment to fix this.",
                ),
                Some(current) if current.id == t.id && current.revision == t.revision => {
                    Check::new(
                        "Deployment",
                        "ok",
                        "This saved revision is deployed to a test folder.",
                    )
                }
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
                let scan = self.inspect(
                    Inspect {
                        target: selected,
                        draft: None,
                    },
                    Some(&folder),
                )?;
                let enabled = scan.order.iter().filter(|r| r.enabled).count();
                let analysis = scan.analysis.ok_or_else(|| {
                    Failure::new("RULE_CYCLE", "Resolve priority cycles in Conflicts.")
                })?;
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
                    Ok(list) => {
                        let problems = plugins::problems(&list);
                        let on = || list.iter().filter(|plugin| plugin.enabled);
                        if problems.is_empty() && list.iter().any(|plugin| !plugin.fixed) {
                            let light = on().filter(|plugin| plugin.light).count();
                            checks.push(Check::new(
                                "Plugins",
                                "ok",
                                format!(
                                    "{} are on, {light} of them light. Nothing they need is missing.",
                                    on().count()
                                ),
                            ));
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
                    "{enabled} enabled mod{} · {total} winning file{} · {blockers} blocker{}. No files were deployed and no game was started.",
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
            tools: self.tools()?,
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
            "Skyrim was not started. Files: Mod 0 1 has no file list in the library. Import its ZIP or disable it. Run the checks in Launcher to see all 30 blockers."
        );
        let state = store.launcher(target(1), LaunchAction::Check {}, None);
        let state = state.unwrap();
        let listed = state.checks.iter().filter(|c| c.level == "blocked");
        assert_eq!((listed.count(), state.blockers), (21, 30));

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
