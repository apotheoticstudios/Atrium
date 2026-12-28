//! Reads `skse64.log`, which SKSE writes in the game, and `skse64_loader.log` of the program that
//! starts the game with it.
//!
//! Both are new at every start. If only the loader's log is, SKSE never came up in the game.
#[cfg(test)]
mod tests;

use crate::text::{add, code, decode, hex, kept, patterns, plain, some};
use serde::Serialize;

const MOST_PLUGINS: usize = 2000;

patterns! {
    INITIALIZE = r"^SKSE64 runtime: initialize \(version = ([\d.]+) ([0-9A-Fa-f]{8}) ";
    // Names of plugins can have brackets, too.
    PLUGIN = r"(?i)^plugin (.+?\.dll) \([0-9A-F]{8} (.*) [0-9A-F]{8}\) (.+?)(?: (-?\d{1,10}))? \(handle (\d{1,10})\)$";
    // Until 2.0.20.
    NO_PLUGIN = r"(?i)^plugin (.+?\.dll) (does not appear to be an SKSE plugin)$";
    NOT_LOADED = r"(?i)^(couldn't load plugin) (.+?\.dll) \(Error (-?\d{1,10})\)$";
    NAMED = r#"^(?:checking plugin (.+)|(?:pre)?loading plugin "(.*)")$"#;
    MESSAGE = r"^sending message type \d+ to plugin (\d{1,10})$";
    LOADER = r"^skse64 loader ([0-9A-Fa-f]{8}) ";
    VERSION = r"^version = ([0-9A-Fa-f]{16})$";
    NUMBER = r"failed \(([0-9A-Fa-f]{1,8})\)";
    NOT_OPENED = r"^exe open check error = ([0-9A-Fa-f]{8})$";
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkseLog {
    /// Such as `2.2.6`.
    pub version: Option<String>,
    /// Such as `1.6.1170`.
    pub game_version: Option<String>,
    pub plugins: Vec<SksePlugin>,
    /// Whether SKSE finished loading. If not, the game ended while it did, or SKSE gave up.
    pub complete: bool,
    /// If it did not finish: the plugin that the log names last, which most likely is the reason.
    /// Either the name of its DLL or the name that it gives itself.
    pub last: Option<String>,
    /// Why SKSE itself gave up.
    pub problem: Option<Problem>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SksePlugin {
    /// The name of the DLL.
    pub file: String,
    /// The name that the plugin gives itself.
    pub name: Option<String>,
    pub state: PluginState,
    /// Why it was not loaded.
    pub problem: Option<Problem>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PluginState {
    Loaded,
    /// SKSE tells the player about these.
    Refused,
    /// SKSE skipped it and tells nobody. Many mods bring DLLs that are no plugins themselves.
    Ignored,
}

/// Why something was not loaded or started.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    /// What it means and what to do. The same as `written` if the words are new.
    pub reason: String,
    /// The words of the log.
    pub written: String,
    /// The number that Windows gave, and what it means.
    pub error: Option<u32>,
    pub meaning: Option<String>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoaderLog {
    pub version: Option<String>,
    pub game_version: Option<String>,
    /// Whether it started the game with SKSE in it.
    pub started: bool,
    pub problem: Option<Problem>,
}

/// What SKSE says about a plugin, and what that means.
const REFUSED: [(&str, &str); 16] = [
    ("couldn't load plugin", "Windows could not load this DLL."),
    (
        "crashed during postload",
        "It crashed right after SKSE had loaded all plugins. Install the newest version of this mod for your Skyrim.",
    ),
    (
        "does not appear to be an SKSE plugin",
        "SKSE found nothing in it to start. It is damaged, or a part of a mod that belongs somewhere else.",
    ),
    (
        "no version data",
        "It does not say which versions of Skyrim it supports. It only helps another mod, or it is too old for this Skyrim.",
    ),
    (
        "LE plugin cannot be used with SE",
        "It was made for the first Skyrim from 2011. Install the version of this mod for Special Edition.",
    ),
    (
        "reported as incompatible",
        "The plugin itself refused to run. Check that this mod supports your Skyrim and that you have the mods it needs.",
    ),
    (
        "fatal error occurred while checking",
        "SKSE could not check it because it is damaged. Install this mod again.",
    ),
    (
        "fatal error occurred while",
        "It crashed while SKSE loaded it, so SKSE turned it off. Install the newest version of this mod for your Skyrim.",
    ),
    (
        "bad version data",
        "SKSE cannot read which versions of Skyrim it supports. Install this mod again, or a newer version of it.",
    ),
    (
        "no name specified",
        "It has no name, which SKSE does not allow. Install a newer version of this mod.",
    ),
    (
        "unsupported version independence method",
        "It needs a newer SKSE. Update SKSE, or install the version of this mod for your Skyrim.",
    ),
    (
        "incompatible with current",
        "It was made for another version of Skyrim. Install the version of this mod for yours.",
    ),
    (
        "only compatible with versions earlier than 1.6.629",
        "It only works with versions of Skyrim before 1.6.629. Install a newer version of this mod.",
    ),
    (
        "address library needs to be updated",
        "It needs a newer Address Library for SKSE Plugins. Update that mod.",
    ),
    (
        "must be recompiled",
        "It is too old for this version of Skyrim. Install a newer version of this mod.",
    ),
    (
        "requires newer script extender",
        "It needs a newer SKSE. Update SKSE.",
    ),
];

/// What stops SKSE itself.
const STOPPED: [(&str, &str); 3] = [
    (
        "this is fatal. skipping remainder of init process",
        "SKSE did not get the memory that it needs, so no plugin was loaded. Restart the computer and try again. If that does not help, turn off other programs that change the game, such as overlays.",
    ),
    (
        "exception occurred while loading plugins",
        "SKSE crashed while it loaded the plugins.",
    ),
    ("exception thrown during startup", "SKSE crashed while it started."),
];

/// Why the loader did not start the game with SKSE.
const FAILED: [(&str, &str); 23] = [
    (
        "installed the loader to the wrong folder",
        "The SKSE loader is not in Skyrim's folder. Put all files of SKSE next to SkyrimSE.exe.",
    ),
    (
        "that file does not exist",
        "A setting of SKSE names a program that does not exist. Remove the line RuntimeName from SKSE.ini.",
    ),
    ("MS Store/Gamepass version", STORE),
    ("The Windows Store (gamepass) version", STORE),
    (
        "The Epic Store version",
        "SKSE does not work with the Skyrim from the Epic store.",
    ),
    (
        "Couldn't find SKSE64 DLL",
        "SKSE has no file for your version of Skyrim. Install the SKSE that was made for it, with all of its files.",
    ),
    (
        "This version of SKSE is compatible with",
        "This SKSE is for the Skyrim of another store. Install the one for your store, Steam or GOG.",
    ),
    (
        "You are using a newer version of Skyrim",
        "Skyrim is newer than this SKSE. Update SKSE. If there is no newer one yet, wait for it or go back to the older Skyrim.",
    ),
    (
        "which is out of date and incompatible",
        "Skyrim is older than this SKSE. Install the SKSE that was made for your version of Skyrim, or update Skyrim.",
    ),
    (
        "intended for the Steam beta branch",
        "This SKSE is for a test version of Skyrim. Install the normal one.",
    ),
    ("Old SKSE DLL", MIXED),
    ("Bad SKSE DLL", MIXED),
    (
        "run the vanilla launcher",
        "SkyrimSE.exe is Skyrim's launcher under another name. Let Steam or GOG check the files of the game.",
    ),
    (
        "You have renamed skse64_loader",
        "The SKSE loader has another name. Install SKSE again and keep the names of its files.",
    ),
    ("Failed to identify EXE type", UNKNOWN_GAME),
    ("Unknown executable type", UNKNOWN_GAME),
    ("Couldn't retrieve EXE version information", UNKNOWN_GAME),
    ("Packed versions of Skyrim", UNKNOWN_GAME),
    (
        "Launching Steam failed",
        "The loader could not start Steam. Start Steam yourself, then try again.",
    ),
    ("Launching ", "Windows did not start Skyrim."),
    ("CreateRemoteThread failed", BLOCKED),
    ("DLL injection failed", BLOCKED),
    ("Couldn't inject DLL", BLOCKED),
];
const STORE: &str = "SKSE does not work with the Skyrim from the Microsoft Store or Game Pass.";
const MIXED: &str =
    "The files of SKSE come from different versions. Install SKSE again and replace all of its files.";
const UNKNOWN_GAME: &str =
    "The loader does not know this SkyrimSE.exe. Let Steam or GOG check the files of the game.";
const BLOCKED: &str = "The loader could not put SKSE into the game. A virus scanner or another security program often prevents that: allow Skyrim's folder there.";
const OUTSIDE: &str = "The game was already running before the loader had put SKSE into it. Another program or a virus scanner got in between.";

/// The errors of Windows that keep a DLL or a program from starting.
fn meaning(error: u32) -> Option<&'static str> {
    Some(match error {
        2 | 3 => "The file does not exist.",
        5 => "Windows refused access. A virus scanner or missing rights can be the reason.",
        8 | 14 | 1455 => "There was not enough memory. Close other programs or allow a bigger page file.",
        126 => "Another DLL that it needs is missing: the Visual C++ runtime, or a file of another mod.",
        127 => "Another DLL that it needs is there, but in the wrong version.",
        193 => "The file is damaged, or made for 32-bit programs.",
        225 | 226 => "The virus scanner blocked the file.",
        740 => "Windows only starts it with administrator rights.",
        998 | 1114 => "It crashed while it started.",
        1260 | 4551 => "A security setting of Windows blocked the file.",
        14001 => "The Visual C++ runtime that it needs is not installed correctly.",
        _ => return None,
    })
}
fn problem(written: &str, table: &[(&str, &str)], error: Option<u32>) -> Problem {
    let known = table.iter().find(|(words, _)| written.contains(words));
    let written = kept(written);
    Problem {
        reason: known.map_or(written.clone(), |(_, reason)| (*reason).to_owned()),
        written,
        // SKSE writes 0 where Windows was not asked.
        error: error.filter(|error| *error != 0),
        meaning: error.and_then(meaning).map(str::to_owned),
    }
}
/// `01064920` is 1.6.1170, and `02020060` is 2.2.6.
fn version(number: u32) -> String {
    let (major, minor) = (number >> 24, number >> 16 & 0xFF);
    format!("{major}.{minor}.{}", number >> 4 & 0xFFF)
}
fn file_name(path: &str) -> String {
    kept(path.rsplit(['\\', '/']).next().unwrap_or(path))
}

/// Reads `skse64.log`. None if it does not start like one.
pub fn read(bytes: &[u8]) -> Option<SkseLog> {
    let mut log = SkseLog::default();
    let mut started = false;
    let mut handles: Vec<(u32, String)> = Vec::new();
    for line in plain(bytes).split(|byte| *byte == b'\n') {
        let line = decode(line);
        if let Some(start) = INITIALIZE.captures(&line) {
            log.version = some(&start[1]);
            log.game_version = hex(&start[2]).map(version);
            started = true;
        } else if let Some(plugin) = PLUGIN.captures(&line) {
            let file = file_name(&plugin[1]);
            if let Ok(handle) = plugin[5].parse() {
                add(&mut handles, (handle, file.clone()), MOST_PLUGINS);
            }
            let error = plugin.get(4).and_then(|error| code(error.as_str()));
            keep(&mut log.plugins, file, some(&plugin[2]), &plugin[3], error);
        } else if let Some(plugin) = NO_PLUGIN.captures(&line) {
            keep(
                &mut log.plugins,
                file_name(&plugin[1]),
                None,
                &plugin[2],
                None,
            );
        } else if let Some(plugin) = NOT_LOADED.captures(&line) {
            let error = code(&plugin[3]);
            keep(
                &mut log.plugins,
                file_name(&plugin[2]),
                None,
                &plugin[1],
                error,
            );
        } else if line == "init complete" {
            log.complete = true;
        } else if STOPPED.iter().any(|(words, _)| line.contains(words)) {
            log.problem = log.problem.or_else(|| Some(problem(&line, &STOPPED, None)));
        } else if let Some(named) = NAMED.captures(&line) {
            let name = named.get(2).and_then(|name| some(name.as_str()));
            log.last = name.or_else(|| named.get(1).map(|path| file_name(path.as_str())));
        } else if let Some(message) = MESSAGE.captures(&line) {
            let to = message[1].parse().unwrap_or(0);
            let known = handles.iter().find(|(handle, _)| *handle == to);
            log.last = known.map(|(_, file)| file.clone()).or(log.last);
        }
    }
    if log.complete {
        log.last = None;
    }
    started.then_some(log)
}
fn keep(
    plugins: &mut Vec<SksePlugin>,
    file: String,
    name: Option<String>,
    written: &str,
    error: Option<u32>,
) {
    let (state, problem) = if written == "loaded correctly" {
        (PluginState::Loaded, None)
    } else {
        let state = if written == "no version data" {
            PluginState::Ignored
        } else {
            PluginState::Refused
        };
        (state, Some(problem(written, &REFUSED, error)))
    };
    let plugin = SksePlugin {
        file,
        name,
        state,
        problem,
    };
    // One that was loaded can still crash afterwards.
    let same = |known: &&mut SksePlugin| known.file.eq_ignore_ascii_case(&plugin.file);
    match plugins.iter_mut().find(same) {
        Some(known) => *known = plugin,
        None => add(plugins, plugin, MOST_PLUGINS),
    }
}

/// Reads `skse64_loader.log`. None if it does not start like one.
pub fn read_loader(bytes: &[u8]) -> Option<LoaderLog> {
    let mut log = LoaderLog::default();
    let mut not_opened = None;
    for line in plain(bytes).split(|byte| *byte == b'\n') {
        let line = decode(line);
        if let Some(start) = LOADER.captures(&line) {
            log.version = hex(&start[1]).map(version);
        } else if let Some(game) = VERSION
            .captures(&line)
            .filter(|_| log.game_version.is_none())
        {
            let part = |at: usize| hex(&game[1][at..at + 4]).unwrap_or(0);
            log.game_version = Some(format!("{}.{}.{}", part(0), part(4), part(8)));
        } else if line == "launching" {
            log.started = true;
        } else if let Some(error) = NOT_OPENED.captures(&line) {
            // The line that explains it follows.
            not_opened = hex(&error[1]);
        } else if line.starts_with("WARNING: something has started the runtime outside") {
            log.problem = Some(problem(&line, &[("", OUTSIDE)], None));
        } else if log.problem.is_none() && FAILED.iter().any(|(words, _)| line.contains(words)) {
            // Of all of these numbers, only the one about Steam is hexadecimal.
            let radix = if line.starts_with("Launching Steam") {
                16
            } else {
                10
            };
            let number = NUMBER.captures(&line);
            let error = number.and_then(|number| u32::from_str_radix(&number[1], radix).ok());
            log.problem = Some(problem(&line, &FAILED, error.or(not_opened)));
        }
    }
    log.version.is_some().then_some(log)
}
