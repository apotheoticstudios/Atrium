//! What the logs and crash reports say that a run left behind.
//!
//! Only files that changed during the run count, so nothing here depends on dates in their names.
//! A log that goes on from earlier runs is read from where it was before this one.
use super::{
    capture::locate,
    causes::{self, Cause, Owners},
    watch::{self, Folder},
};
use crate::{
    events::{FileChange, Happened},
    launcher::is_regular,
    path_key::fold,
};
use atrium_traces::{
    crash, dump,
    log::{self, Position},
    skse::{self, PluginState},
    wer, Level,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeSet, HashMap},
    fs::{self, File},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// The largest crash report that is read.
const REPORT: u64 = 8 << 20;
/// Problems of one log and of a whole run that are kept.
const MOST_OF_LOG: usize = 100;
const MOST: usize = 1000;
/// Logs that are looked at.
const MOST_LOGS: usize = 500;

/// Something that a file says about a run.
#[derive(Debug, Serialize)]
pub struct Finding {
    /// crash, freeze, skse, log or windows.
    pub kind: String,
    pub file: String,
    /// The same for the same problem in another run.
    pub key: Option<String>,
    pub data: Value,
    #[serde(skip)]
    pub(super) text: Option<Vec<u8>>,
}

fn is_log(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".log")
}
/// Logs that may go on where they stopped.
pub(super) fn logs(folders: &[Folder]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for folder in folders {
        let places: &[&str] = match folder.name.as_str() {
            "" => &["", "Data/SKSE/Plugins", "Logs"],
            "Documents" => &["SKSE", "Logs/Script"],
            "Tool" => &["", "Logs"],
            _ => &[],
        };
        for place in places {
            let entries = fs::read_dir(folder.path.join(place)).into_iter().flatten();
            let files = entries.flatten().map(|entry| entry.path());
            found.extend(files.filter(|path| is_log(&path.to_string_lossy()) && is_regular(path)));
        }
    }
    found.truncate(MOST_LOGS);
    found
}

/// `owners` has the mod of every file of the profile, and `since` is when the run started.
pub(super) fn collect(
    folders: &[Folder],
    positions: &[(PathBuf, Position)],
    changes: &[FileChange],
    owners: &HashMap<String, String>,
    since: i64,
) -> (Vec<Finding>, Vec<Cause>) {
    let owners = Owners(owners);
    let (mut findings, mut causes) = (Vec::new(), Vec::new());
    let written = changes
        .iter()
        .filter(|change| change.kind != Happened::Removed);
    for change in written {
        if findings.len() >= MOST {
            break;
        }
        let Some(path) = locate(folders, &change.path) else {
            continue;
        };
        let name = fold(change.path.rsplit('/').next().unwrap_or_default());
        let is_report = |starts: &[&str]| {
            starts.iter().any(|start| name.starts_with(start))
                && (name.ends_with(".log") || name.ends_with(".txt"))
        };
        let mut add = |kind: &str, key: Option<String>, data: Value, text: Option<Vec<u8>>| {
            findings.push(Finding {
                kind: kind.into(),
                file: change.path.clone(),
                key,
                data,
                text,
            });
        };
        if is_report(&["crash-", "crash_"]) || fold(&change.path).contains("/crashlogs/") {
            let Some(bytes) = watch::read(&path, REPORT) else {
                continue;
            };
            if let Some(crash) = crash::read(&bytes) {
                let key = crash.signature();
                causes.extend(causes::of_crash(&crash, &owners));
                let mut data = summary(&crash);
                data["related"] = json!(key.as_ref().and_then(|key| key.coarse.clone()));
                add("crash", key.map(|key| key.fine), data, Some(bytes));
            }
        } else if is_report(&["freezedump-", "threaddump-"]) {
            let Some(bytes) = watch::read(&path, REPORT) else {
                continue;
            };
            if let Some(dump) = dump::read(&bytes) {
                causes.extend(causes::of_freeze(&dump, &owners));
                add("freeze", dump.module.clone(), json!(dump), Some(bytes));
            }
        } else if name == "skse64.log" {
            let log = watch::read(&path, REPORT).and_then(|bytes| skse::read(&bytes));
            let Some(log) = log else { continue };
            let refused = |plugin: &&skse::SksePlugin| plugin.state == PluginState::Refused;
            for plugin in log.plugins.iter().filter(refused) {
                causes.extend(causes::of_plugin(plugin, &owners));
                let key = format!("skse {}", fold(&plugin.file));
                let mut data = json!(plugin);
                data["source"] = json!(owners.of(&plugin.file));
                add("skse", Some(key), data, None);
            }
            if let Some(problem) = &log.problem {
                causes.push(causes::of_skse(problem));
                add("skse", Some("skse".into()), json!(problem), None);
            }
        } else if name == "skse64_loader.log" {
            let log = watch::read(&path, REPORT).and_then(|bytes| skse::read_loader(&bytes));
            if let Some(problem) = log.and_then(|log| log.problem) {
                causes.push(causes::of_skse(&problem));
                add("skse", Some("loader".into()), json!(problem), None);
            }
        } else if is_log(&name) && name != "crashlogger.log" {
            let from = positions.iter().find(|(known, _)| *known == path);
            let read = || {
                let mut file = File::open(&path).ok().filter(|_| is_regular(&path))?;
                log::read(&mut file, from.map(|(_, position)| position)).ok()
            };
            let Some(log) = read() else { continue };
            let bad = |group: &&log::Group| group.level > Level::Info && !group.harmless;
            for group in log.groups.iter().filter(bad).take(MOST_OF_LOG) {
                let named = group.file.as_deref().or(group.script.as_deref());
                let mut data = json!(group);
                data["source"] = json!(named.and_then(|name| owners.of(name)));
                add("log", Some(format!("{name} {}", group.key)), data, None);
            }
        }
    }
    // Windows keeps its reports beside this folder.
    let local = folders.iter().find(|folder| folder.name == "AppData");
    let windows = local.and_then(|folder| folder.path.parent());
    let crashed = findings.iter().any(|finding| finding.kind == "crash");
    let reports = windows.map(windows_reports).unwrap_or_default();
    // A crash of the run before can be minutes old.
    let ours = |report: &wer::Report| report.time.is_none_or(|time| time >= since);
    for (file, report) in reports.into_iter().filter(|(_, report)| ours(report)) {
        // Skyrim's own crash logger knows more.
        if !crashed {
            causes.extend(causes::of_windows(&report, &owners));
        }
        findings.push(Finding {
            kind: "windows".into(),
            file,
            key: report.module.as_deref().map(|module| {
                let offset = report.offset.unwrap_or(0);
                format!("{}+{offset:X}", fold(module))
            }),
            data: json!(report),
            text: None,
        });
    }
    (findings, causes)
}
/// What to show and to compare. The report itself is kept as a whole.
fn summary(crash: &crash::Crash) -> Value {
    let first = |list: &mut Value, most: usize| {
        if let Some(list) = list.as_array_mut() {
            list.truncate(most);
        }
    };
    let mut data = json!(crash);
    for name in ["modules", "sksePlugins", "plugins"] {
        data[name] = Value::Null;
    }
    first(&mut data["frames"], 40);
    first(&mut data["objects"], 40);
    first(&mut data["models"], 20);
    data
}

/// Windows' own reports about Skyrim from the last minutes.
fn windows_reports(local: &Path) -> Vec<(String, wer::Report)> {
    let base = "Microsoft/Windows/WER";
    let all_users = std::env::var_os("ProgramData").map(PathBuf::from);
    let places = [Some(local.to_owned()), all_users];
    let places: BTreeSet<_> = places.into_iter().flatten().collect();
    let mut found = Vec::new();
    for place in places {
        for kind in ["ReportArchive", "ReportQueue"] {
            let folders = fs::read_dir(place.join(base).join(kind));
            for folder in folders.into_iter().flatten().flatten() {
                let name = folder.file_name().to_string_lossy().into_owned();
                if !name.contains("SkyrimSE.exe") {
                    continue;
                }
                let new = folder.metadata().and_then(|meta| meta.modified());
                let new = new
                    .ok()
                    .and_then(|at| SystemTime::now().duration_since(at).ok());
                if new.is_none_or(|age| age > Duration::from_secs(10 * 60)) {
                    continue;
                }
                let bytes = watch::read(&folder.path().join("Report.wer"), REPORT);
                found.extend(
                    bytes
                        .and_then(|bytes| wer::read(&bytes))
                        .map(|report| (format!("Windows/{name}/Report.wer"), report)),
                );
            }
        }
    }
    found
}
