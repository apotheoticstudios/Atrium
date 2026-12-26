use super::{db, worker_error};
use atrium_storage::{
    launcher::{LaunchAction, LaunchState},
    Failure, Target,
};
use rfd::AsyncFileDialog;
use std::{path::Path, process::Command};
use tauri::AppHandle;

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

/// No arbitrary filesystem paths or command lines cross the webview boundary.
#[tauri::command]
pub async fn launcher(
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
            Some(AsyncFileDialog::new().set_title(title).pick_folder().await)
        }
        LaunchAction::AddTool {} => {
            let dialog = AsyncFileDialog::new().set_title("Register a local application");
            #[cfg(target_os = "macos")]
            let dialog = dialog.add_filter("Applications", &["app", "exe"]);
            #[cfg(not(target_os = "macos"))]
            let dialog = dialog.add_filter("Windows applications", &["exe"]);
            Some(dialog.pick_file().await)
        }
        LaunchAction::RunTool { id } => {
            let path = db(&app)?.tool_path(id)?;
            let answer = rfd::AsyncMessageDialog::new()
                .set_title("Open this application?")
                .set_description(format!(
                    "macOS will open this registered application with your account’s permissions.\n\n{}",
                    path.display()
                ))
                .set_buttons(rfd::MessageButtons::OkCancel)
                .show().await;
            if answer != rfd::MessageDialogResult::Ok {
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
            LaunchAction::RunTool { id } => {
                let current = store.tool_path(&id)?;
                if approved.as_ref() != Some(&current) {
                    return Err(Failure::new(
                        "STALE_TOOL",
                        "The registered application changed. Try again.",
                    ));
                }
                open_local(&current)?;
                LaunchAction::Status {}
            }
            other => other,
        };
        store.launcher(target, action, picked.as_deref()).map(Some)
    })
    .await
    .map_err(worker_error)?
}
