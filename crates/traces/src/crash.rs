//! Reads the reports of Crash Logger SSE, Trainwreck and .NET Script Framework.
//!
//! - Every part of a report is found by its heading. Which parts there are and in which order
//!   depends on the version.
//! - A report can stop at any line, because the game was already broken when it was written.
//! - Only the thread that crashed counts. Newer reports add the call stack of the main thread.
#[cfg(test)]
mod tests;

use crate::text::{add, decode, hex, kept, patterns, plain, some};
use serde::Serialize;

const MOST_FRAMES: usize = 500;
const MOST_OBJECTS: usize = 500;
/// How many objects Crash Logger lists itself, and so what is taken from registers and memory.
const MOST_FOUND: usize = 128;
const MOST_MODULES: usize = 2000;
/// More than the 255 regular and 4,096 light plugins that Skyrim can load.
const MOST_PLUGINS: usize = 5000;
const MOST_FILES: usize = 500;
/// Frames that make up a signature.
const SIGNATURE: usize = 4;

/// Modules of Windows, its runtimes and Steam, without `.dll`. They only do what they are told.
/// `d3d11` and `dxgi` can also be ENB or ReShade, which a report does not tell apart.
const SYSTEM: [&str; 74] = [
    "advapi32",
    "amsi",
    "apphelp",
    "audioses",
    "bcrypt",
    "bcryptprimitives",
    "bink2w64",
    "cfgmgr32",
    "clr",
    "clrjit",
    "combase",
    "concrt140",
    "coreclr",
    "coremessaging",
    "crypt32",
    "cryptbase",
    "d3d11",
    "d3d12",
    "d3d12core",
    "d3d9",
    "d3dcompiler_47",
    "d3dscache",
    "dbgcore",
    "dbghelp",
    "dcomp",
    "ddraw",
    "dsound",
    "dwmapi",
    "dxcore",
    "dxgi",
    "gameoverlayrenderer64",
    "gdi32",
    "gdi32full",
    "hid",
    "imm32",
    "kernel.appcore",
    "kernel32",
    "kernelbase",
    "mmdevapi",
    "msctf",
    "msvcrt",
    "mswsock",
    "ntdll",
    "ntmarta",
    "ole32",
    "oleaut32",
    "powrprof",
    "profapi",
    "propsys",
    "psapi",
    "rpcrt4",
    "sechost",
    "setupapi",
    "shcore",
    "shell32",
    "shlwapi",
    "steam_api64",
    "steamclient64",
    "textinputframework",
    "tier0_s64",
    "ucrtbase",
    "umpdc",
    "user32",
    "uxtheme",
    "vcomp140",
    "version",
    "vstdlib_s64",
    "win32u",
    "windows.storage",
    "winhttp",
    "wininet",
    "winmm",
    "wintypes",
    "ws2_32",
];
/// Starts of the names of runtimes with a version in it, and of graphics drivers.
const SYSTEM_STARTS: [&str; 19] = [
    "api-ms-",
    "ext-ms-",
    "msvcp",
    "msvcr1",
    "vcruntime",
    "xaudio2",
    "x3daudio",
    "xinput",
    "nvwgf2",
    "nvoglv",
    "nvgpucomp",
    "nvapi",
    "atidxx",
    "atiumd",
    "amdxx",
    "amdxc",
    "igd",
    "igc64",
    "igxelp",
];

patterns! {
    // The reason in brackets behind the name has brackets itself.
    EXCEPTION = r#"^Unhandled (?:[a-z]+ )?exception\b(?:[^"]{0,20}"([^"]*)")?.*? at (0x[0-9A-Fa-f]+)(.*)$"#;
    FRAME = r"^\s*\[\s*\d+\](?:\[(.)\])?\s+0x[0-9A-Fa-f]+(?:\s+(.*))?$";
    // A module and an offset in it. A plus sign can also be part of the module's name.
    PLACE = r"^[ (]*([^\s()<>|][^\t<>|]*?\.\w{1,8})\+([0-9A-Fa-f]{1,8})\b";
    ID = r"-> (\d{1,9})\+0x([0-9A-Fa-f]{1,8})\b";
    GAME = r"^Skyrim ?(?:SSE|SE|VR) v(\d[\w.]*)";
    LOGGER = r"(?i)^(CrashLogger|trainwreck)\w* v?(\d[\w.-]*)";
    OBJECT = r"^\s+(?:\[\s*\d+\]|[A-Z][A-Z0-9+]*(?:\[[^\]]*\])?:)\s+(\S.*)$";
    NAME = r"Name: `([^`]*)`";
    FORM_ID = r"(?:\[0x|\(|FormId: |FormID: 0x)([0-9A-Fa-f]{8})\b";
    // Some versions put quotes around it, and the last form is that of a script.
    FILE = r#"(?i)\("?([^"\t]*?\.\w{3,4})"?\)|File: `([^`]*)`|- "([^"]+\.psc)""#;
    MEMORY = r"^\s+(?:COMMITTED MEMORY|PAGE FILE): ([\d.]{1,12}) Gi?B/([\d.]{1,12}) Gi?B";
    MODULE = r"^(?:\t| {2,4})(\S.*?):?\s+0x[0-9A-Fa-f]+$";
    PLUGIN_DLL = r"(?i)^\s+(\S.*?\.dll)\b\s*(.*)$";
    PLUGIN = r"(?i)^\s+\[(?:FE[: ]\s*([0-9A-F]{1,3})|\s*([0-9A-F]{1,2}))\]\s+(.+\.es[pml])$";
    TOTAL = r"^(?:\tLight: .*\tTotal: |Game plugins \()(\d{1,6})";
    PREVIOUS = r"Previous session(?: ended with a (complete) crash log|: crash handler started \(exception 0x([0-9A-F]{1,8})\) but (never created)?| stopped shortly after a fatal-class exception \(0x([0-9A-F]{1,8}))";
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Crash {
    pub logger: Logger,
    /// Such as `1.29.5.0`.
    pub logger_version: Option<String>,
    /// Such as `1.6.1170`.
    pub game_version: Option<String>,
    /// As the report has it, in local time: `2026-12-27 15:04:05`, or `27 Dec 2026 15:04:05.678`
    /// from .NET Script Framework. Older reports have none.
    pub time: Option<String>,
    pub exception: Option<Exception>,
    /// Only for an exception that C++ code threw. `exception` then names Windows as the place.
    pub thrown: Option<Thrown>,
    pub frames: Vec<Frame>,
    /// The most relevant one comes first. For reports without such a list, what the registers and
    /// the memory of the thread name.
    pub objects: Vec<Object>,
    pub models: Vec<Model>,
    pub missing_masters: Vec<MissingMaster>,
    /// Textures that the game did not find.
    pub missing_files: Vec<String>,
    pub committed_memory: Option<CommittedMemory>,
    pub modules: Vec<Module>,
    pub skse_plugins: Vec<Module>,
    /// Trainwreck never lists them. The list is also empty if the game had not loaded them yet.
    pub plugins: Vec<Plugin>,
    /// Whether the report goes on to its last part, as far as one can tell.
    pub complete: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Logger {
    #[default]
    CrashLogger,
    Trainwreck,
    NetScriptFramework,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exception {
    /// Such as `EXCEPTION_ACCESS_VIOLATION`. .NET Script Framework gives none.
    pub name: Option<String>,
    pub address: String,
    /// None if the game jumped to a place where no code is.
    pub module: Option<String>,
    pub offset: Option<u32>,
    pub instruction: Option<String>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Thrown {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// What the code that threw it says, which often names a file.
    pub info: Option<String>,
    /// Where it was thrown.
    pub module: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    /// Whether it belongs to the call stack with some certainty. If not, it is an address that
    /// was found in memory and can be left over from an earlier call.
    pub probable: bool,
    pub module: Option<String>,
    pub offset: Option<u32>,
    /// The function's number in the Address Library, which is the same in every version of Skyrim
    /// that has this function.
    pub id: Option<u32>,
    pub id_offset: Option<u32>,
    /// The rest of the line: the instruction, and names if the logger knows some.
    pub detail: Option<String>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Object {
    /// The type, such as `TESObjectREFR`.
    pub kind: Option<String>,
    pub name: Option<String>,
    /// Eight hexadecimal digits.
    pub form_id: Option<String>,
    /// The plugin that the form ID belongs to. None for forms that the game made itself, whose
    /// IDs start with FF.
    pub plugin: Option<String>,
    /// The file that the report names: mostly the plugin that changed the object last, sometimes
    /// a model or a script.
    pub file: Option<String>,
    /// All that the report says in this line.
    pub text: String,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub path: String,
    /// Whether the game was reading it. If not, it was only one of the last ones before.
    pub loading: bool,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingMaster {
    /// The file that is not there.
    pub master: String,
    /// The plugins that need it. The first one is turned on, and each of them needs the next.
    pub needed_by: Vec<String>,
}

/// Memory that Windows has promised to all programs, in GB.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommittedMemory {
    pub used: f64,
    /// Memory and page file together. A program that needs more crashes.
    pub limit: f64,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Module {
    pub name: String,
    pub version: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plugin {
    /// Its place among the regular or among the light plugins.
    pub index: u16,
    pub light: bool,
    pub name: String,
}

/// Recognises a crash again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Signature {
    /// The same for the same crash, also after a new start or in another version of Skyrim if the
    /// report has IDs of the Address Library.
    pub fine: String,
    /// The same for related crashes: those with the same exception and the same DLL of a mod on
    /// the call stack, or without one at the same place in the game. None if there is neither.
    pub coarse: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Section {
    Head,
    Thrown,
    Objects,
    Models,
    /// Whether frames without a mark are probable.
    Stack(bool),
    /// The call stack that Crash Logger writes when it has to give up.
    ShortStack,
    OtherThread,
    /// Registers and stack memory.
    Memory,
    Masters,
    Modules,
    SksePlugins,
    Plugins,
    /// The last part of .NET Script Framework if no game plugins are loaded.
    FrameworkPlugins,
    Other,
}

/// In front of the exception that led to the one above. It is written in the same form.
const NESTED: &str = "Nested Exception";
/// The headings, which end with a colon or go on with a remark in brackets.
const HEADINGS: [(&str, Section); 26] = [
    ("C++ EXCEPTION", Section::Thrown),
    (NESTED, Section::Other),
    ("POSSIBLE RELEVANT OBJECTS", Section::Objects),
    ("Possible relevant objects", Section::Objects),
    ("MODEL LOADING", Section::Models),
    ("RECENT MODEL REQUESTS", Section::Models),
    ("CALL STACK (module+offset only)", Section::ShortStack),
    ("CALL STACK", Section::Stack(true)),
    ("PROBABLE CALL STACK", Section::Stack(true)),
    ("Probable callstack", Section::Stack(true)),
    ("RECONSTRUCTED CALL STACK", Section::Stack(false)),
    ("RAW CALL STACK", Section::Stack(false)),
    ("MAIN THREAD", Section::OtherThread),
    ("REGISTERS", Section::Memory),
    ("STACK", Section::Memory),
    ("MISSING MASTERS", Section::Masters),
    ("MODULES", Section::Modules),
    ("Modules", Section::Modules),
    ("SKSE PLUGINS", Section::SksePlugins),
    ("SCRIPT EXTENDER PLUGINS", Section::SksePlugins),
    ("PLUGINS", Section::Plugins),
    ("Game plugins", Section::Plugins),
    ("Plugins", Section::FrameworkPlugins),
    ("Registers", Section::Other),
    ("Stack", Section::Other),
    ("}", Section::Other),
];
fn heading(line: &str) -> Option<(&'static str, Section)> {
    let ends = |rest: &str| rest.is_empty() || rest.starts_with(':') || rest.starts_with(" (");
    let known = HEADINGS
        .into_iter()
        .find(|(name, _)| line.strip_prefix(name).is_some_and(ends));
    let capitals = line.ends_with(':') && line.starts_with(|c: char| c.is_ascii_uppercase());
    known.or_else(|| {
        (capitals && !line.contains(char::is_lowercase)).then_some(("", Section::Other))
    })
}

/// Reads a report. None if it is not one, which includes the dumps that `dump` reads.
pub fn read(bytes: &[u8]) -> Option<Crash> {
    let mut reader = Reader::default();
    for line in plain(bytes).split(|byte| *byte == b'\n') {
        let line = decode(line);
        if line.starts_with("THREAD DUMP (") || line.starts_with("FREEZE DUMP (") {
            return None;
        }
        reader.line(&line);
    }
    reader.finish()
}

/// How the session before the last one ended.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviousSession {
    pub end: SessionEnd,
    /// The number of the exception, such as 0xC0000005.
    pub exception: Option<u32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionEnd {
    /// A crash with a complete report.
    Reported,
    /// A crash whose report stops somewhere.
    CutReport,
    /// A crash without a report.
    NoReport,
    /// It stopped within seconds after a serious exception. Another program can have ended the
    /// game, and the exception alone can be harmless.
    Unhandled,
}

/// Reads `CrashLogger.log`, which Crash Logger SSE writes for itself. At every start it tells there
/// how the session before ended. None if it says nothing, as it does when all went well.
pub fn previous_session(bytes: &[u8]) -> Option<PreviousSession> {
    let bytes = plain(bytes);
    let mut lines = bytes.split(|byte| *byte == b'\n').rev().map(decode);
    lines.find_map(|line| {
        let found = PREVIOUS.captures(&line)?;
        let end = match (found.get(1), found.get(3), found.get(4)) {
            (Some(_), _, _) => SessionEnd::Reported,
            (_, Some(_), _) => SessionEnd::NoReport,
            (_, _, Some(_)) => SessionEnd::Unhandled,
            _ => SessionEnd::CutReport,
        };
        let exception = found.get(2).or(found.get(4));
        Some(PreviousSession {
            end,
            exception: exception.and_then(|code| hex(code.as_str())),
        })
    })
}

#[derive(Default)]
struct Reader {
    crash: Crash,
    section: Option<Section>,
    /// Whether anything was found that only a report has.
    known: bool,
    nested: bool,
    other_thread: bool,
    lists_objects: bool,
    found: Vec<Object>,
    short: Vec<Frame>,
    /// Whether the line above gave the file of the last object.
    file_above: bool,
    /// Whether the models that follow are being read.
    loading: bool,
    in_info: bool,
    total: Option<usize>,
    /// Whether the last part was reached, and whether the logger gave up.
    ended: bool,
    gave_up: bool,
}
impl Reader {
    fn line(&mut self, line: &str) {
        if let Some((name, section)) = heading(line) {
            self.start(name, section);
        }
        if let Some((_, path)) = line.split_once("[MISSING] ") {
            let path = kept(path.trim_end_matches('"'));
            if !self.crash.missing_files.contains(&path) {
                add(&mut self.crash.missing_files, path, MOST_FILES);
            }
        }
        if line.starts_with("===== CRASH LOGGER ") {
            self.gave_up = true;
        }
        match self.section.unwrap_or(Section::Head) {
            Section::Head => self.head(line),
            Section::Thrown => self.thrown(line),
            Section::Objects => {
                if let Some(text) = OBJECT.captures(line) {
                    add(&mut self.crash.objects, object(&text[1]), MOST_OBJECTS);
                }
            }
            Section::Models => self.model(line),
            Section::Stack(probable) if !self.other_thread => {
                if let Some(frame) = frame(line, probable) {
                    add(&mut self.crash.frames, frame, MOST_FRAMES);
                }
            }
            Section::ShortStack if line.starts_with('\t') => {
                add(&mut self.short, place(line.trim_start()), MOST_FRAMES);
            }
            Section::Memory => self.memory(line),
            Section::Masters => {
                if let Some(names) = line.trim().strip_suffix(": NOT FOUND") {
                    let mut names: Vec<_> = names.split(" -> ").take(100).map(kept).collect();
                    let master = names.pop().unwrap_or_default();
                    let missing = MissingMaster {
                        master,
                        needed_by: names,
                    };
                    add(&mut self.crash.missing_masters, missing, MOST_FILES);
                }
            }
            Section::Modules => self.module(line),
            Section::SksePlugins => {
                if let Some(plugin) = PLUGIN_DLL.captures(line) {
                    // Some DLLs write their version as `1, 2, 3, 0`.
                    let version = plugin[2].split("md5:").next().unwrap_or_default();
                    let version = version.trim().trim_start_matches('v').replace(", ", ".");
                    let number =
                        |version: &String| version.starts_with(|c: char| c.is_ascii_digit());
                    let plugin = Module {
                        name: kept(&plugin[1]),
                        version: some(&version).filter(number),
                    };
                    add(&mut self.crash.skse_plugins, plugin, MOST_MODULES);
                }
            }
            Section::Plugins => {
                if let Some(plugin) = PLUGIN.captures(line) {
                    let light = plugin.get(1);
                    let index = light
                        .or(plugin.get(2))
                        .and_then(|index| hex(index.as_str()));
                    let plugin = Plugin {
                        index: index.unwrap_or(0) as u16,
                        light: light.is_some(),
                        name: kept(&plugin[3]),
                    };
                    add(&mut self.crash.plugins, plugin, MOST_PLUGINS);
                } else if let Some(total) = TOTAL.captures(line) {
                    self.total = total[1].parse().ok();
                }
            }
            Section::Other if self.crash.committed_memory.is_none() => {
                self.crash.committed_memory = MEMORY.captures(line).and_then(|memory| {
                    Some(CommittedMemory {
                        used: memory[1].parse().ok()?,
                        limit: memory[2].parse().ok()?,
                    })
                });
            }
            Section::Stack(_)
            | Section::ShortStack
            | Section::OtherThread
            | Section::FrameworkPlugins
            | Section::Other => {}
        }
    }

    fn start(&mut self, name: &str, section: Section) {
        self.ended |= matches!(name, "PLUGINS" | "Game plugins" | "SCRIPT EXTENDER PLUGINS")
            || name == "}" && self.section == Some(Section::FrameworkPlugins);
        self.nested |= name == NESTED;
        self.other_thread |= section == Section::OtherThread;
        self.lists_objects |= section == Section::Objects;
        let inner = self.nested && section == Section::Thrown;
        self.section = Some(if inner { Section::Other } else { section });
    }

    fn head(&mut self, line: &str) {
        let crash = &mut self.crash;
        if let Some(exception) = EXCEPTION.captures(line) {
            let Frame { module, offset, .. } = place(&exception[3]);
            let instruction = exception[3].split_once('\t');
            crash.exception = Some(Exception {
                name: exception.get(1).and_then(|name| some(name.as_str())),
                address: kept(&exception[2]),
                module,
                offset,
                instruction: instruction
                    .and_then(|(_, text)| some(text.split(" | ").next().unwrap_or_default())),
            });
            if line.starts_with("Unhandled native ") {
                crash.logger = Logger::NetScriptFramework;
            }
        } else if let Some(game) = GAME.captures(line) {
            crash.game_version = Some(kept(&game[1]));
            if line.starts_with("SkyrimSE ") {
                crash.logger = Logger::Trainwreck;
            }
        } else if let Some(logger) = LOGGER.captures(line) {
            crash.logger_version = Some(kept(&logger[2]).replace('-', "."));
            crash.logger = if logger[1].eq_ignore_ascii_case("trainwreck") {
                Logger::Trainwreck
            } else {
                Logger::CrashLogger
            };
        } else if let Some(time) = line.strip_prefix("CRASH TIME:") {
            crash.time = some(time);
        } else if line == "FrameworkName: NetScriptFramework" {
            crash.logger = Logger::NetScriptFramework;
        } else if crash.logger == Logger::NetScriptFramework {
            if let Some(version) = line.strip_prefix("ApplicationVersion:") {
                // The other loggers leave the last number out if it is 0.
                let version = kept(version);
                let short = version
                    .strip_suffix(".0")
                    .filter(|v| v.matches('.').count() == 2);
                crash.game_version = Some(short.unwrap_or(&version).to_owned());
            } else if let Some(version) = line.strip_prefix("FrameworkVersion:") {
                crash.logger_version = some(version);
            } else if let Some(time) = line.strip_prefix("Time:") {
                crash.time = some(time);
            }
            return;
        } else {
            return;
        }
        self.known = true;
    }

    fn thrown(&mut self, line: &str) {
        let thrown = self.crash.thrown.get_or_insert_default();
        let text = line.trim();
        if let Some(kind) = text.strip_prefix("Type:") {
            thrown.kind = some(kind);
        } else if let Some(info) = text.strip_prefix("Info:") {
            thrown.info = some(info);
            self.in_info = true;
        } else if let Some(at) = text.strip_prefix("Throw Location:") {
            thrown.module = place(at).module;
            self.in_info = false;
        } else if let Some(module) = text.strip_prefix("Module:") {
            // Only where its type is known, which is the next best answer.
            thrown.module = thrown.module.take().or_else(|| some(module));
            self.in_info = false;
        } else if let Some(info) = thrown.info.as_mut().filter(|_| self.in_info) {
            // The text of the exception can have several lines.
            let all = kept(&format!("{info} {text}"));
            self.in_info = all.len() > info.len();
            *info = all;
        }
    }

    fn model(&mut self, line: &str) {
        let text = line.trim();
        if text.ends_with("):") {
            self.loading = text.starts_with("loading now ");
            return;
        }
        let (path, loading) = match text.strip_suffix("(in progress)") {
            Some(path) => (path, true),
            None => (text, self.loading),
        };
        let path = if path.starts_with("[RSP") {
            path.split_once("] ")
        } else {
            path.split_once(" ms ago ")
        }
        .map_or(path, |(_, path)| path);
        if let Some(path) = some(path) {
            add(&mut self.crash.models, Model { path, loading }, MOST_FILES);
        }
    }

    /// Older reports list no objects, but describe those that registers and memory point to.
    fn memory(&mut self, line: &str) {
        let Some(line) = line.strip_prefix('\t') else {
            return;
        };
        let deep = line.starts_with('\t');
        if let (false, Some((_, kind))) = (deep, line.trim_end_matches("*)").rsplit_once(" (")) {
            self.drop_empty();
            let object = Object {
                kind: some(kind).filter(|_| line.ends_with("*)")),
                text: kept(line),
                ..Object::default()
            };
            // One too many takes the lines of all that follow, and is dropped in the end.
            add(&mut self.found, object, MOST_FOUND + 1);
            return;
        }
        let Some(object) = self.found.last_mut().filter(|_| deep) else {
            return;
        };
        let Some((key, value)) = line.trim().split_once(": ") else {
            return;
        };
        let value = value.trim_matches('"');
        let file = key == "File" && object.file.is_none();
        match key {
            "Name" if object.name.is_none() => object.name = some(value),
            "FormID" if object.form_id.is_none() => object.form_id = form_id(line),
            "File" if file => object.file = some(value),
            // The plugins that change it, in the order in which they do. The same line follows the
            // files of other objects that belong to this one.
            "Modified by" if self.file_above => {
                object.file = value.rsplit(" -> ").next().and_then(some);
            }
            _ => {}
        }
        self.file_above = file;
    }
    /// Forgets the last object if nothing says what it is.
    fn drop_empty(&mut self) {
        self.found
            .pop_if(|last| last.form_id.is_none() && last.file.is_none());
    }

    fn module(&mut self, line: &str) {
        let modules = &mut self.crash.modules;
        let listed = MODULE.captures(line).and_then(|module| module.get(1));
        // Trainwreck gives every module a block.
        let block = line.strip_prefix("    ").filter(|l| !l.starts_with(' '));
        if let Some(name) = listed.map(|name| name.as_str()).or(block) {
            let module = Module {
                name: kept(name),
                version: None,
            };
            add(modules, module, MOST_MODULES);
        } else if let Some(version) = line.trim_start().strip_prefix("Version: ") {
            if let Some(module) = modules.last_mut() {
                module.version = some(version.trim_start_matches('v'));
            }
        }
    }

    fn finish(mut self) -> Option<Crash> {
        self.drop_empty();
        self.found.truncate(MOST_FOUND);
        let mut crash = self.crash;
        if crash.frames.is_empty() {
            crash.frames = self.short;
        }
        if !self.lists_objects {
            crash.objects = self.found;
        }
        for object in &mut crash.objects {
            let id = object.form_id.as_deref().and_then(hex);
            object.plugin = id.and_then(|id| owner(&crash.plugins, id));
        }
        let listed = self
            .total
            .is_none_or(|total| crash.plugins.len() >= total.min(MOST_PLUGINS));
        crash.complete = self.ended && listed && !self.gave_up;
        self.known.then_some(crash)
    }
}

/// The plugin that a form ID belongs to: its first two digits are the place among the regular
/// plugins, or FE and three more digits the place among the light ones.
fn owner(plugins: &[Plugin], form_id: u32) -> Option<String> {
    let (light, index) = match form_id >> 24 {
        0xFF => return None,
        0xFE => (true, form_id >> 12 & 0xFFF),
        index => (false, index),
    };
    let found = |plugin: &&Plugin| plugin.light == light && u32::from(plugin.index) == index;
    plugins.iter().find(found).map(|plugin| plugin.name.clone())
}

fn form_id(text: &str) -> Option<String> {
    let id = FORM_ID.captures(text)?[1].to_ascii_uppercase();
    Some(id).filter(|id| id != "00000000")
}

/// Reads `(TESObjectREFR*) "Old Chest" [0xFE012ABC] (Some Mod.esp)`, and
/// ``TESNPC(Name: `Pony`, FormId: 00068D5B, File: `Some Mod.esp <- Skyrim.esm`)`` of
/// .NET Script Framework.
fn object(text: &str) -> Object {
    let framework = !text.starts_with('(');
    let (kind, rest) = match text.strip_prefix('(') {
        Some(text) => text.split_once(')'),
        None => text.split_once('('),
    }
    .unwrap_or((text, ""));
    let rest = rest.trim_start();
    let quoted = rest.strip_prefix('"').and_then(|rest| rest.split_once('"'));
    let (mut name, rest) = match quoted {
        Some((name, rest)) => (some(name), rest),
        None => (NAME.captures(rest).and_then(|name| some(&name[1])), rest),
    };
    let form_id = form_id(rest);
    let file = FILE.captures(rest);
    let file = file.and_then(|file| file.iter().skip(1).flatten().next().map(|f| f.as_str()));
    // The plugin that wins comes first in `Some Mod.esp <- Skyrim.esm`.
    let file = file.and_then(|file| some(file.split(" <- ").next().unwrap_or_default()));
    if !framework && name.is_none() && form_id.is_none() && file.is_none() {
        // A script, or a function of one: `Actor.StartCombat() {State=Busy}`.
        name = some(rest.split(" {").next().unwrap_or_default());
    }
    Object {
        kind: some(kind.trim_end_matches('*')),
        name,
        form_id,
        plugin: None,
        file,
        text: kept(text),
    }
}

/// Reads `[ 0][P] 0x7FF6F03FD88A  SkyrimSE.exe+032D88A -> 21488+0x3A<TAB>mov rax, [rcx]`.
/// `probable` counts for a frame without a mark.
pub(crate) fn frame(line: &str, probable: bool) -> Option<Frame> {
    let found = FRAME.captures(line)?;
    let mark = found.get(1).map(|mark| mark.as_str());
    let mut frame = place(found.get(2).map_or("", |rest| rest.as_str()));
    frame.probable = mark.map_or(probable, |mark| mark == "P");
    Some(frame)
}
/// Reads such a line from the module on.
fn place(text: &str) -> Frame {
    let mut frame = Frame::default();
    let mut rest = text.to_owned();
    if let Some(place) = PLACE.captures(text) {
        frame.module = some(&place[1]);
        frame.offset = hex(&place[2]);
        rest.drain(..place[0].len());
    }
    // With names of functions it stands at the end of the line.
    if let Some((id, range)) = ID.captures(&rest).map(|id| {
        let numbers = (id[1].parse().ok(), hex(&id[2]));
        (numbers, id.get(0).map_or(0..0, |id| id.range()))
    }) {
        (frame.id, frame.id_offset) = id;
        rest.replace_range(range, "");
    }
    frame.detail = some(rest.trim_start_matches([')', ' ', '\t']));
    frame
}

/// Whether a module is a part of Windows, Steam or the graphics driver.
fn system(module: &str) -> bool {
    let name = module.to_ascii_lowercase();
    let name = name.strip_suffix(".dll").unwrap_or(&name);
    SYSTEM.contains(&name) || SYSTEM_STARTS.iter().any(|start| name.starts_with(start))
}
fn game(module: &str) -> bool {
    module.to_ascii_lowercase().ends_with(".exe")
}
/// Whether a module came with a mod. Those that other mods build on are left out, as well as the
/// virtual folder of Mod Organizer: they are on the way of many calls.
pub fn of_a_mod(module: &str) -> bool {
    let name = module.to_ascii_lowercase();
    let between = ["skse64_", "netscriptframework", "usvfs"];
    !(game(module) || system(module) || between.iter().any(|start| name.starts_with(start)))
}

impl Crash {
    /// None if the report names no place that tells one crash from another.
    pub fn signature(&self) -> Option<Signature> {
        let exception = self.exception.as_ref();
        let name = exception.and_then(|e| e.name.as_deref()).unwrap_or("?");
        let place = exception.map(|exception| Frame {
            module: exception.module.clone(),
            offset: exception.offset,
            ..Frame::default()
        });
        let useful = |frame: &&Frame| frame.module.as_deref().is_some_and(|m| !system(m));
        let probable = self.frames.iter().filter(|frame| frame.probable);
        let mut frames: Vec<&Frame> = probable.filter(useful).collect();
        if frames.is_empty() {
            frames.extend(place.iter().filter(useful));
        }

        let thrown = self
            .thrown
            .as_ref()
            .and_then(|thrown| thrown.module.as_deref());
        let crashed = place.as_ref().and_then(|place| place.module.as_deref());
        let called = frames.iter().filter_map(|frame| frame.module.as_deref());
        let mut modules = thrown.into_iter().chain(crashed).chain(called);
        let coarse = modules
            .find(|module| of_a_mod(module))
            .map(str::to_lowercase);
        let coarse = coarse.or_else(|| {
            let is_game = |frame: &&&Frame| frame.module.as_deref().is_some_and(game);
            let frame = frames.iter().find(is_game)?;
            let function = frame.id.map(|id| format!("{}#{id}", stem(frame)));
            Some(function.unwrap_or_else(|| self.key(frame)))
        });

        // Leftovers in memory are better than nothing, but they do not make crashes related.
        if frames.is_empty() {
            frames.extend(self.frames.iter().filter(useful));
        }
        let mut fine = name.to_owned();
        for frame in frames.iter().take(SIGNATURE) {
            fine = format!("{fine}|{}", self.key(frame));
        }
        (!frames.is_empty()).then(|| Signature {
            fine,
            coarse: coarse.map(|place| format!("{name}|{place}")),
        })
    }

    /// `SkyrimSE#21488+3A` if the function has a number, else `SkyrimSE@1.6.1170+32D88A`, and
    /// `somemod.dll@1.2.0+12345` for the DLL of a mod.
    fn key(&self, frame: &Frame) -> String {
        if let (Some(id), Some(offset)) = (frame.id, frame.id_offset) {
            return format!("{}#{id}+{offset:X}", stem(frame));
        }
        let module = frame.module.as_deref().unwrap_or_default();
        let (name, version) = if game(module) {
            (stem(frame).to_owned(), self.game_version.as_ref())
        } else {
            let mut known = self.skse_plugins.iter().chain(&self.modules);
            let found = known.find(|m| m.name.eq_ignore_ascii_case(module) && m.version.is_some());
            (
                module.to_lowercase(),
                found.and_then(|found| found.version.as_ref()),
            )
        };
        let version = version
            .map(|version| format!("@{version}"))
            .unwrap_or_default();
        format!("{name}{version}+{:X}", frame.offset.unwrap_or(0))
    }
}
/// The name of the game's program without `.exe`.
fn stem(frame: &Frame) -> &str {
    let module = frame.module.as_deref().unwrap_or_default();
    module.rsplit_once('.').map_or(module, |(name, _)| name)
}
