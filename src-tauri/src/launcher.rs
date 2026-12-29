use super::{db, dialog, logs, runs, work};
use atrium_run::Start;
use atrium_storage::{
    launcher::{LaunchAction, LaunchState},
    Failure, Store, Target,
};
use std::{path::Path, process::Command};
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
        LaunchAction::RunGame { skse } if cfg!(windows) => {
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

/// Asks before a program starts with the permissions of the user. `ready` tells that Skyrim has
/// the files of a profile.
async fn confirm(app: &AppHandle, game: bool, ready: bool, start: &Start) -> bool {
    let (title, text) = match (game, ready) {
        (true, true) => (
            "Start Skyrim?",
            "Skyrim starts with the mods that are deployed. If you have it from Steam, start Steam first.",
        ),
        (true, false) => (
            "Start Skyrim?",
            "Atrium does not put your mods into the game folder yet. Skyrim starts with the files that are already there. If you have it from Steam, start Steam first.",
        ),
        (false, _) => (
            "Open this application?",
            "Atrium will start it in its own folder, with your account’s permissions.",
        ),
    };
    let warning = if is_downloaded(&start.program) {
        "\n\nThis program was downloaded from the internet. Only open it if you trust where it is from."
    } else {
        ""
    };
    let command = format!("\"{}\" {}", start.program.display(), start.arguments);
    let dialog = rfd::AsyncMessageDialog::new()
        .set_title(title)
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
        LaunchAction::AddTool {} => {
            let dialog = dialog(&app).set_title("Register a local application");
            #[cfg(target_os = "macos")]
            let dialog = dialog.add_filter("Applications", &["app", "exe"]);
            #[cfg(not(target_os = "macos"))]
            let dialog = dialog.add_filter("Windows applications", &["exe"]);
            Some(dialog.pick_file().await)
        }
        LaunchAction::RunTool { .. } | LaunchAction::RunGame { .. } => {
            let (start, ready) = {
                let mut store = db(&app)?;
                let (start, _) = program(&mut store, &target, &action, false)?;
                (start, store.deployment_state()?.game)
            };
            let game = matches!(action, LaunchAction::RunGame { .. });
            if !confirm(&app, game, ready, &start).await {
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
                if approved.as_ref() != Some(&current) {
                    return Err(Failure::new(
                        "STALE_TOOL",
                        "This program changed in the meantime. Try again.",
                    ));
                }
                current.window = window(&app);
                let game = matches!(action, LaunchAction::RunGame { .. });
                // The question about administrator rights can stay open for minutes.
                drop(store);
                runs::run(&app, &current, &name, game, target.as_ref())?;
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
