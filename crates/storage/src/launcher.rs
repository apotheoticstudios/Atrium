//! Offline launch preparation. Only a native picker supplies new filesystem
//! paths. Inspecting a game never starts it or writes into its installation.
mod install;
mod version;
use crate::{
    check, library,
    path_key::plain_path,
    preview::real_directory,
    profile_data::{self, Group, ProfileData},
    Failure, Inspect, Result, Store, Target,
};
pub use install::Installation;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
    RunTool { id: String },
    RemoveTool { id: String },
}

#[derive(Debug, Serialize)]
pub struct LaunchState {
    pub game: Option<Installation>,
    pub platform: &'static str,
    pub data: Option<ProfileData>,
    pub tools: Vec<Tool>,
    pub checks: Vec<Check>,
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

fn app_bundle(path: &Path) -> bool {
    path.extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("app"))
        && real_directory(path)
        && real_directory(&path.join("Contents"))
        && install::regular(&path.join("Contents/Info.plist"))
}
fn tool_status(path: &Path) -> &'static str {
    if !path.is_absolute() || path.canonicalize().ok().as_deref() != Some(path) {
        return "missing";
    }
    if app_bundle(path) {
        if cfg!(target_os = "macos") {
            "ready"
        } else {
            "unsupported"
        }
    } else if path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("exe"))
        && install::regular(path)
    {
        "unsupported"
    } else {
        "missing"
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
    fn selected_game(&self) -> Result<Option<Installation>> {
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
        if tool_status(Path::new(&path)) != "ready" {
            return Err(Failure::new(
                "TOOL_UNAVAILABLE",
                "Only installed Mac applications can be opened on this build.",
            ));
        }
        Ok(path.into())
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
            // The desktop handles these two native operations separately.
            LaunchAction::Show { .. } | LaunchAction::RunTool { .. } => return Err(NO_PICK),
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
        let mut report = None;
        if checking {
            let selected = target.ok_or(PROFILE)?;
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
                let n = analysis.blockers.len();
                let blockers = n + checks.iter().filter(|c| c.level == "blocked").count();
                for b in analysis.blockers.iter().take(20) {
                    checks.push(Check::new(
                        if b.path.is_empty() { &b.code } else { &b.path },
                        "blocked",
                        b.message.clone(),
                    ));
                }
                if n > 20 {
                    checks.push(Check::new(
                        "More issues",
                        "blocked",
                        format!("{} further issues. Open Conflicts for details.", n - 20),
                    ))
                }
                if n == 0 {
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
            report,
        })
    }
}
