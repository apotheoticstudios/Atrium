//! Records what the commands do and every failure they return. `atrium_storage::log` keeps it.
use super::DeploymentAction;
use atrium_storage::{
    launcher::LaunchAction,
    log::{Level, Log, LogPage, LogQuery, Source},
    profile_data::Group,
    Action, DeploymentPlan, DeploymentState, Failure, ImportResult, Resolution, Target, Workspace,
};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};
use tauri::{AppHandle, Emitter, Manager};

struct Logs {
    log: Log,
    names: Mutex<Names>,
}
/// Names of profiles by their ID, or by that of a deployment preview for them. The log would
/// otherwise have to ask the library, which can be busy or damaged.
type Names = HashMap<String, String>;

/// Call this before the window opens, because its first commands already write to the log.
pub fn start(app: &AppHandle) {
    // Without a folder there is no log, and everything else works.
    if let Ok(folder) = app.path().app_log_dir() {
        app.manage(Logs {
            log: Log::new(&folder, app.path().home_dir().ok()),
            names: Mutex::default(),
        });
        let version = env!("CARGO_PKG_VERSION");
        done(
            app,
            Source::Atrium,
            None,
            &format!("Atrium {version} started."),
        );
    }
}

fn names(logs: &Logs) -> MutexGuard<'_, Names> {
    logs.names.lock().unwrap_or_else(PoisonError::into_inner)
}
fn name(app: &AppHandle, id: Option<&str>) -> Option<String> {
    let logs = app.try_state::<Logs>()?;
    let names = names(&logs);
    names.get(id?).cloned()
}
fn write(app: &AppHandle, level: Level, source: Source, profile: Option<&str>, message: &str) {
    if let Some(logs) = app.try_state::<Logs>() {
        let id = logs.log.write(level, source, profile, message);
        // Open pages show the line at once.
        let _ = app.emit("log", id);
    }
}
/// Records something that worked. `profile` is a name here, and an ID wherever something can fail.
pub fn done(app: &AppHandle, source: Source, profile: Option<&str>, message: &str) {
    write(app, Level::Info, source, profile, message);
}

/// For these, trying again is enough, or the person stopped it. Nothing is wrong.
fn level(failure: &Failure) -> Level {
    match failure.code {
        "CANCELLED" | "BUSY" | "LIBRARY_BUSY" | "EXPIRED" | "OFFLINE" | "SERVER_DOWN"
        | "NEXUS_LIMIT" | "GITHUB_LIMIT" => Level::Warning,
        code if code.starts_with("STALE_") => Level::Warning,
        _ => Level::Error,
    }
}
/// Records a failure and passes everything on as it is.
pub fn check<T>(
    app: &AppHandle,
    source: Source,
    profile: Option<&str>,
    result: Result<T, Failure>,
) -> Result<T, Failure> {
    if let Err(failure) = &result {
        let profile = name(app, profile);
        let profile = profile.as_deref();
        write(app, level(failure), source, profile, &failure.message);
    }
    result
}
/// Runs the work of a command on a thread for that, and records if it fails.
pub async fn run<T: Send + 'static>(
    app: AppHandle,
    source: Source,
    profile: Option<String>,
    work: impl FnOnce(&AppHandle) -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    named(app, "A request", source, profile, work).await
}
/// The same for work with a name, which the technical log also has.
pub async fn named<T: Send + 'static>(
    app: AppHandle,
    what: &'static str,
    source: Source,
    profile: Option<String>,
    work: impl FnOnce(&AppHandle) -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    let handle = app.clone();
    let result = super::work(what, move || work(&handle)).await;
    check(&app, source, profile.as_deref(), result)
}

/// What an action is about, and the ID of its profile.
pub fn subject(action: &Action) -> (Source, Option<String>) {
    match action {
        Action::Create { .. } => (Source::Profiles, None),
        Action::Select { id }
        | Action::Rename {
            target: Target { id, .. },
            ..
        }
        | Action::Delete {
            target: Target { id, .. },
        }
        | Action::Save {
            target: Target { id, .. },
            ..
        } => (Source::Profiles, Some(id.clone())),
        Action::Load
        | Action::Bookmark { .. }
        | Action::Unbookmark { .. }
        | Action::Compact { .. } => (Source::Library, None),
    }
}
/// The name of the profile that an action changes, and the sentence for it.
fn change(action: &Action, names: &Names) -> Option<(String, String)> {
    let name = |id: &String| names.get(id).unwrap_or(id).clone();
    Some(match action {
        Action::Create { name: new, source } => {
            let new = new.trim();
            let copy = source.as_ref().map(|source| name(&source.id));
            let copy = copy.map_or(String::new(), |source| format!(" as a copy of {source}"));
            (new.into(), format!("Created the profile {new}{copy}."))
        }
        Action::Select { id } => {
            let name = name(id);
            let message = format!("Switched to the profile {name}.");
            (name, message)
        }
        Action::Rename { target, name: new } => {
            let (old, new) = (name(&target.id), new.trim());
            (new.into(), format!("Renamed the profile {old} to {new}."))
        }
        Action::Delete { target } => {
            let name = name(&target.id);
            let message = format!("Deleted the profile {name}.");
            (name, message)
        }
        Action::Save { target, .. } => {
            let name = name(&target.id);
            let message = format!("Saved the mod list of the profile {name}.");
            (name, message)
        }
        Action::Load
        | Action::Bookmark { .. }
        | Action::Unbookmark { .. }
        | Action::Compact { .. } => return None,
    })
}
/// Runs `act` and records the change to a profile that it makes.
pub fn workspace(
    app: &AppHandle,
    action: Action,
    act: impl FnOnce(Action) -> Result<Workspace, Failure>,
) -> Result<Workspace, Failure> {
    let Some(logs) = app.try_state::<Logs>() else {
        return act(action);
    };
    // Afterwards, a renamed or deleted profile no longer has its old name.
    let change = change(&action, &names(&logs));
    let view = act(action)?;
    let current = view.profiles.iter();
    names(&logs).extend(current.map(|p| (p.id.clone(), p.name.clone())));
    if let Some((profile, message)) = change {
        done(app, Source::Profiles, Some(&profile), &message);
    }
    Ok(view)
}

/// Remembers the profile of a preview, because a deployment only gets the ID of that. The profile
/// of a purge is the one that is deployed.
pub fn planned(app: &AppHandle, plan: &DeploymentPlan) {
    let profile = plan.next.as_ref().or(plan.current.as_ref());
    if let (Some(logs), Some(profile)) = (app.try_state::<Logs>(), profile) {
        names(&logs).insert(plan.id.clone(), profile.name.clone());
    }
}
/// The ID of the preview that a request goes back to.
pub fn plan(request: &DeploymentAction) -> Option<String> {
    match request {
        DeploymentAction::Apply { id }
        | DeploymentAction::Resolve { id, .. }
        | DeploymentAction::Recover { id } => Some(id.clone()),
        DeploymentAction::Status | DeploymentAction::ChooseGame | DeploymentAction::Forget => None,
    }
}
fn outcome(request: &DeploymentAction, state: &DeploymentState) -> Option<String> {
    let folder = state.folder.as_deref().unwrap_or("the test folder");
    Some(match request {
        DeploymentAction::Status => return None,
        DeploymentAction::ChooseGame => format!("Atrium deploys to {folder} from now on."),
        DeploymentAction::Apply { .. } => match &state.deployed {
            Some(profile) => format!("Deployed the profile {} to {folder}.", profile.name),
            None => format!("Purged the mods from {folder}."),
        },
        DeploymentAction::Resolve { path, action, .. } => {
            let files = path.as_deref().unwrap_or("all changed files");
            match action {
                Resolution::Keep => format!("Kept the outside changes to {files}."),
                Resolution::Reclaim => format!("Atrium manages {files} again."),
            }
        }
        DeploymentAction::Recover { .. } => {
            format!("Recovered {folder} from an interrupted deployment.")
        }
        DeploymentAction::Forget => "Ended the deployment to a folder that is gone.".into(),
    })
}
/// Says that a deployment task begins, because it can take minutes.
pub fn deploying(app: &AppHandle, request: &DeploymentAction) {
    let message = match request {
        DeploymentAction::Apply { .. } => "Started to change the deployment folder.",
        DeploymentAction::Recover { .. } => "Started to recover an interrupted deployment.",
        _ => return,
    };
    let profile = name(app, plan(request).as_deref());
    done(app, Source::Deploy, profile.as_deref(), message);
}
/// Says that the files for a deployment, or without a profile for a purge, are being checked.
pub fn planning(app: &AppHandle, profile: Option<&str>) {
    let profile = name(app, profile);
    let message = match &profile {
        Some(name) => format!("Started to check the files to deploy the profile {name}."),
        None => "Started to check the deployed files.".into(),
    };
    done(app, Source::Deploy, profile.as_deref(), &message);
}
pub fn deployment(app: &AppHandle, request: &DeploymentAction, state: &DeploymentState) {
    if let Some(message) = outcome(request, state) {
        let deployed = state.deployed.as_ref().map(|profile| profile.name.clone());
        let profile = deployed.or_else(|| name(app, plan(request).as_deref()));
        done(app, Source::Deploy, profile.as_deref(), &message);
    }
}

/// The sentence for an import of `zip` under the name and version in `title`.
fn imported(zip: &str, title: &str, result: &Result<ImportResult, Failure>) -> (Level, String) {
    match result {
        Err(failure) => (
            level(failure),
            format!("{zip} was not imported. {}", failure.message),
        ),
        Ok(done) if done.repaired => (
            Level::Warning,
            format!("Restored missing or damaged library files from {zip}."),
        ),
        Ok(done) if done.already_imported => {
            (Level::Info, format!("{zip} was already in the library."))
        }
        Ok(_) => (Level::Info, format!("Imported {title} from {zip}.")),
    }
}
pub fn importing(app: &AppHandle, zip: &Path) {
    let zip = zip.file_name().unwrap_or_default().to_string_lossy();
    let message = format!("Started to import {zip}.");
    done(app, Source::Library, None, &message);
}
pub fn import(app: &AppHandle, zip: &Path, title: &str, result: &Result<ImportResult, Failure>) {
    let zip = zip.file_name().unwrap_or_default().to_string_lossy();
    let (level, message) = imported(&zip, title, result);
    write(app, level, Source::Library, None, &message);
}

pub fn launch_source(action: &LaunchAction) -> Source {
    match action {
        LaunchAction::Show { .. } | LaunchAction::Import { .. } | LaunchAction::Export { .. } => {
            Source::Profiles
        }
        _ => Source::Tools,
    }
}
pub fn started(app: &AppHandle, target: Option<&Target>, action: &LaunchAction, program: &Path) {
    let program = match action {
        LaunchAction::RunGame { skse: true, .. } => "Skyrim with SKSE".into(),
        LaunchAction::RunGame { skse: false, .. } => "Skyrim".into(),
        _ => program.file_stem().unwrap_or_default().to_string_lossy(),
    };
    let profile = name(app, target.map(|target| target.id.as_str()));
    let message = format!("Started {program}.");
    done(app, Source::Tools, profile.as_deref(), &message);
}
pub fn copied(app: &AppHandle, profile: &str, group: Group, folder: &Path) {
    let what = match group {
        Group::Saves => "saves",
        Group::Ini => "INI files",
        Group::Plugins => "plugin list",
        Group::Output => "tool output",
    };
    let name = name(app, Some(profile)).unwrap_or_default();
    let message = format!(
        "Copied {what} into the profile {name} from {}.",
        folder.display()
    );
    done(app, Source::Profiles, Some(&name), &message);
}
pub fn ordered(app: &AppHandle, profile: &str) {
    let name = name(app, Some(profile)).unwrap_or_default();
    let message = format!("Saved the load order of the profile {name}.");
    done(app, Source::Profiles, Some(&name), &message);
}

#[tauri::command]
pub async fn logs(app: AppHandle, query: LogQuery) -> Result<LogPage, Failure> {
    run(app, Source::Atrium, None, move |app| {
        match app.try_state::<Logs>() {
            Some(logs) => logs.log.page(&query),
            None => Err(Failure::new(
                "NO_LOG",
                "Atrium found no folder for its log.",
            )),
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_to_profiles_are_told_with_their_names() {
        let names = Names::from([("a".into(), "Winter".into()), ("b".into(), "Old".into())]);
        let target = |id: &str| Target {
            id: id.into(),
            revision: 1,
        };
        let told = |action| change(&action, &names).unwrap();
        let create = |source| Action::Create {
            name: " Summer ".into(),
            source,
        };
        let said = |name: &str, message: &str| (name.to_owned(), message.to_owned());
        assert_eq!(
            told(create(None)),
            said("Summer", "Created the profile Summer.")
        );
        assert_eq!(
            told(create(Some(target("a")))),
            said("Summer", "Created the profile Summer as a copy of Winter.")
        );
        let rename = Action::Rename {
            target: target("b"),
            name: "New".into(),
        };
        assert_eq!(told(rename), said("New", "Renamed the profile Old to New."));
        let delete = Action::Delete {
            target: target("b"),
        };
        assert_eq!(told(delete), said("Old", "Deleted the profile Old."));
        assert!(change(&Action::Load, &names).is_none());
        // Its address can contain a key.
        let bookmark = Action::Bookmark {
            title: "Mod".into(),
            url: "https://example.com/?key=secret".into(),
        };
        assert!(change(&bookmark, &names).is_none());
    }

    #[test]
    fn deployments_and_imports_say_what_happened() {
        let mut state = DeploymentState {
            folder: Some("/tmp/Data".into()),
            missing: false,
            game: false,
            deployed: None,
            managed: 0,
            released: Vec::new(),
            outdated: false,
            recovery: None,
        };
        let id = || "plan".to_owned();
        let purge = DeploymentAction::Apply { id: id() };
        let purged = outcome(&purge, &state).unwrap();
        assert_eq!(purged, "Purged the mods from /tmp/Data.");
        assert_eq!(plan(&purge), Some(id()));
        assert!(outcome(&DeploymentAction::Status, &state).is_none());
        state.folder = None;
        let keep = DeploymentAction::Resolve {
            id: id(),
            path: None,
            action: Resolution::Keep,
        };
        let kept = outcome(&keep, &state).unwrap();
        assert_eq!(kept, "Kept the outside changes to all changed files.");

        let import = |already_imported, repaired| {
            let result = ImportResult {
                variant_id: "v".into(),
                already_imported,
                repaired,
                notes: Vec::new(),
            };
            imported("sky.zip", "SkyUI 5.2", &Ok(result))
        };
        assert_eq!(import(false, false).1, "Imported SkyUI 5.2 from sky.zip.");
        assert_eq!(import(true, false).1, "sky.zip was already in the library.");
        assert_eq!(import(true, true).0, Level::Warning);
        let failed = |code| imported("sky.zip", "SkyUI 5.2", &Err(Failure::new(code, "Why.")));
        assert_eq!(
            failed("BAD_ZIP"),
            (Level::Error, "sky.zip was not imported. Why.".into())
        );
        assert_eq!(failed("CANCELLED").0, Level::Warning);
        assert_eq!(failed("STALE_PLAN").0, Level::Warning);
    }
}
