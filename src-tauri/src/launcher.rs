use super::{db, dialog, logs, worker_error};
use atrium_storage::{
    launcher::{LaunchAction, LaunchState},
    Failure, Store, Target,
};
use std::{
    path::{Path, PathBuf},
    process::Command,
};
use tauri::{AppHandle, Manager};

fn open_local(path: &Path) -> Result<(), Failure> {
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

/// The program that a request to run something means. `last` is right before it starts, when
/// Skyrim needs every launch check.
fn program(
    store: &mut Store,
    target: &Option<Target>,
    action: &LaunchAction,
    last: bool,
) -> Result<PathBuf, Failure> {
    match action {
        LaunchAction::RunTool { id } => store.tool_path(id),
        LaunchAction::RunGame { skse } if cfg!(windows) => {
            store.game_path(target.clone(), *skse, last)
        }
        _ => Err(Failure::new("NOT_WINDOWS", "Skyrim only runs on Windows.")),
    }
}

/// Asks before a program starts with the permissions of the user.
async fn confirm(app: &AppHandle, action: &LaunchAction, program: &Path) -> bool {
    let (title, text) = if matches!(action, LaunchAction::RunGame { .. }) {
        (
            "Start Skyrim?",
            "Atrium does not put your mods into the game folder yet. Skyrim starts with the files that are already there. If you have it from Steam, start Steam first.",
        )
    } else {
        (
            "Open this application?",
            "Atrium will start it in its own folder, with your account’s permissions.",
        )
    };
    let dialog = rfd::AsyncMessageDialog::new()
        .set_title(title)
        .set_description(format!("{text}\n\n{}", program.display()))
        .set_buttons(rfd::MessageButtons::OkCancel);
    let dialog = match app.get_webview_window("main") {
        Some(window) => dialog.set_parent(&window),
        None => dialog,
    };
    dialog.show().await == rfd::MessageDialogResult::Ok
}

#[cfg(not(windows))]
fn start(_: &AppHandle, program: PathBuf) -> Result<(), Failure> {
    open_local(&program)
}
/// Starts a program in its own folder, where most tools look for their files. Windows may ask for
/// administrator rights first, and only the thread of the window is set up for that.
#[cfg(windows)]
fn start(app: &AppHandle, program: PathBuf) -> Result<(), Failure> {
    let (done, result) = std::sync::mpsc::channel();
    let asked = app.run_on_main_thread(move || {
        let _ = done.send(super::shell_open(
            &program.to_string_lossy(),
            program.parent(),
        ));
    });
    match asked.ok().and_then(|()| result.recv().ok()) {
        Some(Ok(())) => Ok(()),
        _ => Err(Failure::new(
            "OPEN",
            "Windows did not start this program. Open it in Explorer to find out why.",
        )),
    }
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
        LaunchAction::AddTool {} => {
            let dialog = dialog(&app).set_title("Register a local application");
            #[cfg(target_os = "macos")]
            let dialog = dialog.add_filter("Applications", &["app", "exe"]);
            #[cfg(not(target_os = "macos"))]
            let dialog = dialog.add_filter("Windows applications", &["exe"]);
            Some(dialog.pick_file().await)
        }
        LaunchAction::RunTool { .. } | LaunchAction::RunGame { .. } => {
            let path = program(&mut *db(&app)?, &target, &action, false)?;
            if !confirm(&app, &action, &path).await {
                return Ok(None);
            }
            approved = Some(path);
            None
        }
        _ => None,
    };
    let picked = match selection {
        Some(Some(handle)) => Some(handle.path().to_path_buf()),
        Some(None) => return Ok(None),
        None => None,
    };
    tauri::async_runtime::spawn_blocking(move || {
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
                let current = program(&mut store, &target, &action, true)?;
                if approved.as_ref() != Some(&current) {
                    return Err(Failure::new(
                        "STALE_TOOL",
                        "This program changed in the meantime. Try again.",
                    ));
                }
                start(&app, current.clone())?;
                logs::started(&app, target.as_ref(), &action, &current);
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
    .map_err(worker_error)?
}
