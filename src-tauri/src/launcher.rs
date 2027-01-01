use super::{db, dialog, logs, runs, work};
use atrium_run::Start;
use atrium_storage::{
    launcher::{LaunchAction, LaunchState},
    Failure, Store, Target,
};
use std::{
    path::Path,
    process::Command,
    sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard, TryLockError},
};
use tauri::{AppHandle, Manager};

pub fn open_local(path: &Path) -> Result<(), Failure> {
    #[cfg(target_os = "macos")]
    let mut cmd = Command::new("/usr/bin/open");
    #[cfg(windows)]
    let mut cmd = Command::new(
        std::path::PathBuf::from(
            std::env::var_os("SystemRoot")
                .ok_or_else(|| Failure::new("OPEN", "Explorer is unavailable."))?,
        )
        .join("explorer.exe"),
    );
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut cmd = Command::new("xdg-open");
    let mut child = cmd
        .arg(path)
        .spawn()
        .map_err(|_| Failure::new("OPEN", "Could not open the selection."))?;
    #[cfg(target_os = "macos")]
    if !child.wait()?.success() {
        return Err(Failure::new("OPEN", "macOS could not open the selection."));
    }
    #[cfg(not(target_os = "macos"))]
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Read while a program starts, when nobody holds the library, and written by a deployment.
static STARTING: RwLock<()> = RwLock::new(());

/// Keeps a deployment from changing the files of a program that starts, or that builds outfits.
/// Take it with the library held, so that none runs.
pub fn starting() -> RwLockReadGuard<'static, ()> {
    STARTING.read().unwrap_or_else(PoisonError::into_inner)
}
/// Refuses a deployment while a program starts.
pub fn none_starts() -> Result<RwLockWriteGuard<'static, ()>, Failure> {
    match STARTING.try_write() {
        Ok(guard) => Ok(guard),
        Err(TryLockError::Poisoned(guard)) => Ok(guard.into_inner()),
        Err(TryLockError::WouldBlock) => Err(Failure::new(
            "STARTING",
            "A program is still starting, or outfits are being built. If Windows asks about it, answer that first. Then try again.",
        )),
    }
}

/// What a request to run something means, with the name that the user knows. `last` is right
/// before it starts, when Skyrim needs every launch check.
fn program(
    store: &mut Store,
    target: &Option<Target>,
    action: &LaunchAction,
    last: bool,
) -> Result<(Start, String), Failure> {
    match action {
        LaunchAction::RunTool { id } => {
            let tool = store.tool_start(target.as_ref(), id)?;
            let start = Start {
                real: tool.by_steam.then(|| tool.program.clone()),
                program: tool.program,
                arguments: tool.arguments,
                folder: tool.folder,
                ..Start::default()
            };
            Ok((start, tool.name))
        }
        LaunchAction::RunGame { skse, .. } if cfg!(windows) => {
            let program = store.game_path(target.clone(), *skse, last)?;
            let start = Start {
                folder: program.parent().unwrap_or(&program).to_owned(),
                // Without it, Steam ends the game and opens Skyrim's launcher instead.
                environment: vec![("SteamAppId".into(), "489830".into())],
                real: Some(program.with_file_name("SkyrimSE.exe")),
                program,
                ..Start::default()
            };
            Ok((start, "Skyrim".into()))
        }
        _ => Err(Failure::new("NOT_WINDOWS", "Skyrim only runs on Windows.")),
    }
}

/// Windows marks what a browser saved. It only warns about that when Explorer starts a program.
fn is_downloaded(program: &Path) -> bool {
    let mark = format!("{}:Zone.Identifier", program.display());
    let text = std::fs::read_to_string(mark).unwrap_or_default();
    cfg!(windows)
        && text
            .lines()
            .any(|line| matches!(line.trim(), "ZoneId=3" | "ZoneId=4"))
}

/// Asks before a tool starts with the permissions of the user. Skyrim starts without a question.
pub async fn confirm(app: &AppHandle, start: &Start) -> bool {
    let text = "Atrium will start it in its own folder, with your account’s permissions.";
    let warning = if is_downloaded(&start.program) {
        "\n\nThis program was downloaded from the internet. Only open it if you trust where it is from."
    } else {
        ""
    };
    let command = format!("\"{}\" {}", start.program.display(), start.arguments);
    let dialog = rfd::AsyncMessageDialog::new()
        .set_title("Open this application?")
        .set_description(format!("{text}{warning}\n\n{}", command.trim_end()))
        .set_buttons(rfd::MessageButtons::OkCancel);
    let dialog = match app.get_webview_window("main") {
        Some(window) => dialog.set_parent(&window),
        None => dialog,
    };
    dialog.show().await == rfd::MessageDialogResult::Ok
}

/// The window in front of which Windows asks for administrator rights.
fn window(app: &AppHandle) -> Option<isize> {
    #[cfg(windows)]
    return Some(app.get_webview_window("main")?.hwnd().ok()?.0 as isize);
    #[cfg(not(windows))]
    app.get_webview_window("main").and(None)
}

/// No arbitrary filesystem paths or command lines cross the webview boundary.
#[tauri::command]
pub async fn launcher(
    app: AppHandle,
    target: Option<Target>,
    action: LaunchAction,
) -> Result<Option<LaunchState>, Failure> {
    let source = logs::launch_source(&action);
    let profile = target.as_ref().map(|target| target.id.clone());
    let result = launch(app.clone(), target, action).await;
    logs::check(&app, source, profile.as_deref(), result)
}

async fn launch(
    app: AppHandle,
    target: Option<Target>,
    action: LaunchAction,
) -> Result<Option<LaunchState>, Failure> {
    let mut approved = None;
    let selection = match &action {
        LaunchAction::Choose {} | LaunchAction::Import { .. } | LaunchAction::Export { .. } => {
            let title = match action {
                LaunchAction::Choose {} => "Select the Skyrim Special Edition folder",
                LaunchAction::Import { .. } => {
                    "Copy matching files from this folder into your profile"
                }
                _ => "Create a new profile export inside this folder",
            };
            Some(dialog(&app).set_title(title).pick_folder().await)
        }
        LaunchAction::AddTool {} | LaunchAction::FindTool { .. } => {
            let dialog = dialog(&app).set_title("Register a local application");
            #[cfg(target_os = "macos")]
            let dialog = dialog.add_filter("Applications", &["app", "exe"]);
            #[cfg(not(target_os = "macos"))]
            let dialog = dialog.add_filter("Windows applications", &["exe"]);
            Some(dialog.pick_file().await)
        }
        LaunchAction::RunTool { .. } => {
            let (start, _) = {
                let mut store = db(&app)?;
                program(&mut store, &target, &action, false)?
            };
            if !confirm(&app, &start).await {
                return Ok(None);
            }
            approved = Some(start);
            None
        }
        _ => None,
    };
    let picked = match selection {
        Some(Some(handle)) => Some(handle.path().to_path_buf()),
        Some(None) => return Ok(None),
        None => None,
    };
    work("Preparing a launch", move || {
        let mut store = db(&app)?;
        let action = match action {
            LaunchAction::Show { group } => {
                let profile = target
                    .as_ref()
                    .ok_or_else(|| Failure::new("NO_PROFILE", "Select a profile first."))?;
                let path = store.show_group(profile, group)?;
                open_local(&path)?;
                LaunchAction::Status {}
            }
            LaunchAction::RunTool { .. } | LaunchAction::RunGame { .. } => {
                let (mut current, name) = program(&mut store, &target, &action, true)?;
                let (game, screen) = match action {
                    LaunchAction::RunGame { screen, .. } => (true, screen),
                    _ => (false, None),
                };
                if !game && approved.as_ref() != Some(&current) {
                    return Err(Failure::new(
                        "STALE_TOOL",
                        "This program changed in the meantime. Try again.",
                    ));
                }
                current.window = window(&app);
                let starting = starting();
                // The question about administrator rights can stay open for minutes.
                drop(store);
                runs::run(&app, &current, &name, game, screen, target.as_ref())?;
                drop(starting);
                logs::started(&app, target.as_ref(), &action, &current.program);
                store = db(&app)?;
                LaunchAction::Status {}
            }
            other => other,
        };
        let import = match (&target, &action, &picked) {
            (Some(target), LaunchAction::Import { group }, Some(folder)) => {
                Some((target.id.clone(), *group, folder))
            }
            _ => None,
        };
        let state = store.launcher(target, action, picked.as_deref())?;
        if let Some((profile, group, folder)) = import {
            logs::copied(&app, &profile, group, folder);
        }
        Ok(Some(state))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_deployment_runs_while_a_program_starts() {
        let (skyrim, tool) = (starting(), starting());
        assert_eq!(none_starts().unwrap_err().code, "STARTING");
        drop(skyrim);
        assert_eq!(none_starts().unwrap_err().code, "STARTING");
        drop(tool);
        drop(none_starts().unwrap());
        drop(starting());
        // A start that panics does not lock deploying forever.
        let _ = std::thread::spawn(|| {
            let _deploying = none_starts();
            panic!("stops during a deployment");
        })
        .join();
        assert!(none_starts().is_ok());
    }
}
