//! What probably caused the problem of a run, in words for the player.
//!
//! Each cause says how certain it is. Proved is what a log says itself. Strong is where the crash
//! happened. A hint is only what Skyrim worked with at that moment, which is often innocent.
use crate::{events::Event, history::Difference, path_key::fold};
use atrium_traces::{
    crash::{self, Crash},
    dump::Dump,
    skse::{Problem, SksePlugin},
    wer::Report,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Hints from one report.
const MOST_HINTS: usize = 8;
/// Changed mods that are named if nothing else is known.
const MOST_CHANGES: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Certainty {
    Proved,
    Strong,
    Hint,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Cause {
    pub certainty: Certainty,
    pub text: String,
    /// The file that it is about, and the mod that the file comes from.
    pub file: Option<String>,
    pub source: Option<String>,
    /// The finding that says so in other runs too.
    pub key: Option<String>,
    /// Whether this is new or different since the last run that went well.
    pub changed: bool,
    /// Whether the last run that went well had this too.
    pub old: bool,
}
impl Cause {
    fn new(certainty: Certainty, text: String) -> Self {
        Self {
            certainty,
            text,
            file: None,
            source: None,
            key: None,
            changed: false,
            old: false,
        }
    }
    fn about(mut self, file: &str, owners: &Owners) -> Self {
        self.source = owners.of(file);
        self.file = Some(file.to_owned());
        self
    }
}

/// The mod of every file of a profile, by its key in the folder of the game.
pub(super) struct Owners<'a>(pub &'a HashMap<String, String>);
impl Owners<'_> {
    /// The mod of a file that a log names, with or without its folder.
    pub fn of(&self, name: &str) -> Option<String> {
        let key = fold(&name.replace('\\', "/"));
        let key = key.trim_start_matches("data/");
        let places = match key.rsplit('.').next().unwrap_or_default() {
            "dll" => vec![format!("data/skse/plugins/{key}"), key.to_owned()],
            "esp" | "esm" | "esl" | "bsa" => vec![format!("data/{key}")],
            "nif" | "hkx" | "tri" | "btr" | "bto" => {
                vec![format!("data/{key}"), format!("data/meshes/{key}")]
            }
            "dds" => vec![format!("data/{key}"), format!("data/textures/{key}")],
            // Papyrus names scripts without an ending, and folders in them with a colon.
            _ if !key.contains(['.', '/']) => {
                vec![format!("data/scripts/{}.pex", key.replace(':', "/"))]
            }
            _ => vec![format!("data/{key}"), key.to_owned()],
        };
        places.iter().find_map(|place| self.0.get(place)).cloned()
    }
}

/// The files that everybody has.
fn is_official(name: &str) -> bool {
    let name = fold(name);
    let base = name.trim_end_matches(".bsa");
    [
        "skyrim.esm",
        "update.esm",
        "dawnguard.esm",
        "hearthfires.esm",
        "dragonborn.esm",
    ]
    .contains(&name.as_str())
        || base.starts_with("skyrim - ")
}

pub(super) fn of_crash(crash: &Crash, owners: &Owners) -> Vec<Cause> {
    use Certainty::*;
    let mut causes = Vec::new();
    for missing in &crash.missing_masters {
        let needs = missing.needed_by.first().map_or("A plugin", String::as_str);
        let text = format!(
            "{needs} needs {}, which Skyrim does not load. Turn it on, or turn {needs} off.",
            missing.master
        );
        causes.push(Cause::new(Proved, text).about(needs, owners));
    }
    for file in crash.missing_files.iter().take(MOST_HINTS) {
        let text = format!("The report says that {file} is missing.");
        causes.push(Cause::new(Strong, text).about(file, owners));
    }
    if let Some(memory) = crash.committed_memory {
        if memory.used >= 0.97 * memory.limit {
            causes.push(Cause::new(
                Strong,
                format!(
                    "Windows ran out of memory: {:.1} of {:.1} GB were in use. Let Windows manage the size of the page file, or make it larger.",
                    memory.used, memory.limit
                ),
            ));
        }
    }

    let mut named = HashSet::new();
    let thrown = crash.thrown.as_ref();
    if let Some(module) = thrown
        .and_then(|t| t.module.as_deref())
        .filter(|m| crash::of_a_mod(m))
    {
        named.insert(fold(module));
        let says = thrown.and_then(|t| t.info.as_deref());
        let says = says
            .map(|text| format!(" It says: {text}"))
            .unwrap_or_default();
        let text = format!("{module} gave up with an error.{says}");
        causes.push(Cause::new(Strong, text).about(module, owners));
    }
    let place = crash.exception.as_ref().and_then(|e| e.module.as_deref());
    if let Some(module) = place.filter(|m| crash::of_a_mod(m)) {
        if named.insert(fold(module)) {
            let text = format!("Skyrim crashed inside {module}.");
            causes.push(Cause::new(Strong, text).about(module, owners));
        }
    }
    for model in crash.models.iter().filter(|model| model.loading) {
        let text = format!("Skyrim was reading {} when it crashed.", model.path);
        causes.push(Cause::new(Strong, text).about(&model.path, owners));
        named.insert(fold(&model.path));
    }

    let mut hints = Vec::new();
    let mut hint = |file: &str, text: String| {
        if hints.len() < MOST_HINTS && !is_official(file) && named.insert(fold(file)) {
            hints.push(Cause::new(Hint, text).about(file, owners));
        }
    };
    let probable = crash.frames.iter().filter(|frame| frame.probable);
    for module in probable.filter_map(|frame| frame.module.as_deref()) {
        if crash::of_a_mod(module) {
            let text = format!("Code of {module} led to the place of the crash.");
            hint(module, text);
        }
    }
    for object in &crash.objects {
        // The player is in every report.
        if matches!(object.form_id.as_deref(), Some("00000007" | "00000014")) {
            continue;
        }
        let name = object.name.as_deref().filter(|name| !name.is_empty());
        let what = name.or(object.kind.as_deref()).unwrap_or("something");
        // The last plugin that changes a record decides what is in it.
        if let Some(file) = object.file.as_deref().or(object.plugin.as_deref()) {
            let text = format!("Skyrim was working with “{what}” from {file}.");
            hint(file, text);
        }
    }
    for model in &crash.models {
        let text = format!("Skyrim was working with {}.", model.path);
        hint(&model.path, text);
    }
    causes.extend(hints);
    causes
}

pub(super) fn of_freeze(dump: &Dump, owners: &Owners) -> Option<Cause> {
    let module = dump.module.as_deref()?;
    let text = format!("Skyrim stopped responding in {module}.");
    Some(Cause::new(Certainty::Strong, text).about(module, owners))
}

pub(super) fn of_plugin(plugin: &SksePlugin, owners: &Owners) -> Option<Cause> {
    let problem = plugin.problem.as_ref()?;
    let text = format!("SKSE did not load {}: {}", plugin.file, problem.reason);
    let mut cause = Cause::new(Certainty::Proved, text).about(&plugin.file, owners);
    cause.key = Some(format!("skse {}", fold(&plugin.file)));
    Some(cause)
}
pub(super) fn of_skse(problem: &Problem) -> Cause {
    let text = format!("SKSE did not start Skyrim: {}", problem.reason);
    Cause::new(Certainty::Proved, text)
}

pub(super) fn of_windows(report: &Report, owners: &Owners) -> Option<Cause> {
    let module = report.module.as_deref().filter(|m| crash::of_a_mod(m))?;
    let text = format!("Windows says that Skyrim crashed inside {module}.");
    Some(Cause::new(Certainty::Strong, text).about(module, owners))
}

/// What the exit code alone says.
pub(super) fn of_exit(code: u32) -> Option<Cause> {
    let text = match code {
        0xC000_0135 => "A DLL that the program needs is missing. Install the Visual C++ Redistributable from Microsoft, then try again.",
        0xC000_007B => "One of the DLLs beside the program is broken or made for another kind of Windows program.",
        0xC000_0142 => "A DLL failed while the program started.",
        0xC000_0017 => "Windows ran out of memory. Let Windows manage the size of the page file.",
        _ => return None,
    };
    Some(Cause::new(Certainty::Strong, text.into()))
}

/// Puts forward what is new since the last run that went well, and says what else changed if there
/// is no better lead.
pub(super) fn weigh(causes: &mut Vec<Cause>, since: &Difference, run: &Event, good: &Event) {
    let updated = since.updated.iter();
    let updated: Vec<_> = updated.map(|u| format!("{} {}", u.name, u.to)).collect();
    let new = [&since.mods.added, &since.mods.on, &updated];
    let new: HashSet<&str> = new.into_iter().flatten().map(String::as_str).collect();
    let plugins = [&since.plugins.added, &since.plugins.on];
    let plugins: HashSet<_> = plugins
        .into_iter()
        .flatten()
        .map(|name| fold(name))
        .collect();
    for cause in causes.iter_mut() {
        let by_mod = cause
            .source
            .as_deref()
            .is_some_and(|label| new.contains(label));
        let by_file = cause
            .file
            .as_deref()
            .is_some_and(|file| plugins.contains(&fold(file)));
        if by_mod || by_file {
            cause.changed = true;
            cause.certainty = cause.certainty.min(Certainty::Strong);
        }
    }

    let text = |event: &Event, name: &str| Some(event.details.get(name)?.as_str()?.to_owned());
    for name in ["version", "build"] {
        if let (Some(old), Some(now)) = (text(good, name), text(run, name)) {
            if old != now {
                let mut cause = Cause::new(
                    Certainty::Strong,
                    format!("Skyrim itself was updated from {name} {old} to {now} since it last went well. SKSE plugins may need an update too."),
                );
                cause.changed = true;
                causes.push(cause);
                break;
            }
        }
    }
    if causes.iter().any(|cause| cause.changed) {
        return;
    }
    let change = |text: String, label: Option<&str>| Cause {
        source: label.map(str::to_owned),
        changed: true,
        ..Cause::new(Certainty::Hint, text)
    };
    let added = since.mods.added.iter().chain(&since.mods.on);
    let added = added.map(|name| (format!("{name} is new"), name.as_str()));
    let removed = since.mods.removed.iter().chain(&since.mods.off);
    let removed = removed.map(|name| (format!("{name} is gone"), name.as_str()));
    let updated = since.updated.iter().zip(&updated).map(|(u, label)| {
        let text = format!("{} was updated from {} to {}", u.name, u.from, u.to);
        (text, label.as_str())
    });
    let all: Vec<_> = added.chain(updated).chain(removed).collect();
    let more = all.len().saturating_sub(MOST_CHANGES);
    for (text, label) in all.into_iter().take(MOST_CHANGES) {
        let text = format!("{text} since Skyrim last went well.");
        causes.push(change(text, Some(label)));
    }
    if more > 0 {
        let mods = if more == 1 { "mod" } else { "mods" };
        let text = format!("{more} more {mods} changed as well.");
        causes.push(change(text, None));
    }
}
