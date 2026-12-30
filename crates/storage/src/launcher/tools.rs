//! Programs that the user registered: what Atrium knows about them, and how they start.
//!
//! The arguments of a tool stay one text, as in a Windows shortcut. Tools disagree on what a
//! backslash before a quotation mark means, so taking the text apart and quoting it again would
//! break some of them. Atrium only puts real folders in the place of `{game}`, `{data}`,
//! `{plugins}` and `{output}`.
use super::{
    from_mods::{find, is_from_mod, unavailable, InMod},
    install, TOOL,
};
use crate::{
    check, library,
    path_key::plain_path,
    preview::real_directory,
    profile_data::{self, Group},
    Failure, Result, Store, Target,
};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::{
    fmt,
    path::{Path, PathBuf},
};

const PINS: usize = 4;
const LONGEST_NAME: usize = 64;
const LONGEST_ARGUMENTS: usize = 1000;
/// ShellExecuteW, which starts what needs administrator rights, does not take much more.
const LONGEST_COMMAND: usize = 2000;
/// The arguments of these are commands that start any other program.
const SHELLS: [&str; 14] = [
    "bash",
    "cmd",
    "conhost",
    "cscript",
    "explorer",
    "forfiles",
    "msiexec",
    "mshta",
    "powershell",
    "pwsh",
    "regsvr32",
    "rundll32",
    "wscript",
    "wsl",
];

const GONE: Failure = Failure::new(
    "TOOL_GONE",
    "This tool is no longer in the list. Reload the list, then try again.",
);
const GAME_TOOL: Failure = Failure::new(
    "GAME_TOOL",
    "Skyrim and SKSE are not tools. Choose the game folder here, then start them from the Run box in Mod Organizer.",
);
pub(super) const UNAVAILABLE: Failure = Failure::new(
    "TOOL_UNAVAILABLE",
    "This tool was moved or deleted, or it does not run on this computer.",
);
const LONG: Failure = Failure::new(
    "LONG_ARGUMENTS",
    "The arguments are too long for Windows. Shorten them, then try again.",
);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub path: String,
    /// "ready", "unsupported", "missing", or "undeployed" if its mod is not in the game yet.
    pub status: &'static str,
    /// Which known tool this is, for its icon, or "other".
    pub kind: &'static str,
    pub arguments: String,
    /// The arguments that this known tool needs. Newly added ones start out with them.
    pub suggested: &'static str,
    /// It works on what is in the game folder, so the profile should be deployed first.
    pub needs_deployment: bool,
    pub pinned: bool,
}

/// How to start a tool. As a text it is the whole command, for the question before the start.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolStart {
    pub program: PathBuf,
    /// Everything after the program, as one text.
    pub arguments: String,
    pub folder: PathBuf,
    /// What the user calls it.
    pub name: String,
    /// Steam may start it again itself, so only the end of this very program counts.
    pub by_steam: bool,
}
impl fmt::Display for ToolStart {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "\"{}\"", self.program.display())?;
        if !self.arguments.is_empty() {
            write!(f, " {}", self.arguments)?;
        }
        Ok(())
    }
}

pub(super) struct Known {
    pub(super) kind: &'static str,
    pub(super) name: &'static str,
    /// Its file names as `file_key` returns them.
    files: &'static [&'static str],
    pub(super) arguments: &'static str,
    needs_deployment: bool,
}
impl Known {
    /// Which of its files this is.
    pub(super) fn rank(&self, path: &Path) -> Option<usize> {
        let key = file_key(path);
        self.files.iter().position(|file| *file == key)
    }
}
const fn known(
    kind: &'static str,
    name: &'static str,
    files: &'static [&'static str],
    arguments: &'static str,
) -> Known {
    Known {
        kind,
        name,
        files,
        arguments,
        needs_deployment: true,
    }
}
const XEDIT: &str = r#"-SSE -D:"{data}" -P:"{plugins}""#;
/// For one that Atrium set up. Without the last one it keeps its backups in Data.
const OWN_XEDIT: &str = r#"-SSE -D:"{data}\" -P:"{plugins}" -B:"{backups}\""#;
/// These end their folders with a backslash, and only take the plugins.txt that the game uses.
const DYNDOLOD: &str = r#"-sse -d:"{data}\" -o:"{output}\""#;
const KNOWN: [Known; 21] = [
    known(
        "xedit",
        "SSEEdit",
        &["sseedit", "xedit", "tes5edit", "xtesedit"],
        XEDIT,
    ),
    known(
        "xedit",
        "SSEEdit Quick Auto Clean",
        &[
            "sseeditquickautoclean",
            "xeditquickautoclean",
            "tes5editquickautoclean",
        ],
        XEDIT,
    ),
    known(
        "loot",
        "LOOT",
        &["loot"],
        r#"--game="Skyrim Special Edition" --game-path="{game}""#,
    ),
    known(
        "pandora",
        "Pandora Behaviour Engine+",
        &["pandorabehaviourengine"],
        r#"--tesv:"{game}" --output:"{output}""#,
    ),
    known(
        "fnis",
        "FNIS",
        &["generatefnisforusers", "generatefnisformodders"],
        r#"RedirectFiles="{output}""#,
    ),
    known(
        "nemesis",
        "Nemesis",
        &["nemesisunlimitedbehaviorengine"],
        "",
    ),
    // `launcher/bodyslide.rs` gives it the same folder for what its own window builds.
    known(
        "bodyslide",
        "BodySlide",
        &["bodyslide"],
        r#"--targetdir "{output}""#,
    ),
    known("outfitstudio", "Outfit Studio", &["outfitstudio"], ""),
    known("dyndolod", "DynDOLOD", &["dyndolod"], DYNDOLOD),
    known("texgen", "TexGen", &["texgen"], DYNDOLOD),
    // Without a folder for its output it writes into the game.
    known(
        "xlodgen",
        "xLODGen",
        &["xlodgen", "sselodgen"],
        r#"-sse -d:"{data}\" -o:"{output}\""#,
    ),
    // The option has this name for every game.
    known(
        "wryebash",
        "Wrye Bash",
        &["wryebash"],
        r#"--oblivionPath="{game}""#,
    ),
    known("pgpatcher", "PGPatcher", &["pgpatcher", "parallaxgen"], ""),
    known("creationkit", "Creation Kit", &["creationkit"], ""),
    known("synthesis", "Synthesis", &["synthesis"], ""),
    // Those of `BESIDE`.
    Known {
        needs_deployment: false,
        ..known("clothing", "NPC clothing", &["atriumclothing"], "")
    },
    Known {
        needs_deployment: false,
        ..known("outfits", "Outfit builder", &["atriumoutfits"], "")
    },
    Known {
        needs_deployment: false,
        ..known("looks", "NPC looks", &["atriumlooks"], "")
    },
    Known {
        needs_deployment: false,
        ..known("settings", "Mod settings", &["atriumsettings"], "")
    },
    Known {
        needs_deployment: false,
        ..known("nifskope", "NifSkope", &["nifskope"], "")
    },
    Known {
        needs_deployment: false,
        ..known(
            "cao",
            "Cathedral Assets Optimizer",
            &["cathedralassetsoptimizer"],
            "",
        )
    },
];

fn stem(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default();
    stem.to_string_lossy().to_lowercase()
}
/// The same for `SSEEdit.exe` and `SSEEdit64.exe`, or `BodySlide.exe` and `BodySlide x64.exe`.
fn file_key(path: &Path) -> String {
    let mut key = stem(path);
    key.retain(|c| c.is_ascii_alphanumeric());
    key.replace("x64", "").replace("64", "")
}
pub(super) fn recognise(path: &Path) -> Option<&'static Known> {
    let key = file_key(path);
    KNOWN.iter().find(|tool| tool.files.contains(&key.as_str()))
}

/// What the folder of a tool is called in the output of a profile. Each has its own, so that nothing
/// mixes what they write.
// shortcut: two unknown programs of the same name share one, add their ID once somebody has that
fn output_name(path: &Path) -> String {
    recognise(path).map_or_else(|| stem(path), |known| known.kind.into()) + "_output"
}

/// What the first program of a kind is called.
pub(super) fn name_of(kind: &str) -> Option<&'static str> {
    KNOWN
        .iter()
        .find(|tool| tool.kind == kind)
        .map(|tool| tool.name)
}
/// The arguments of a tool that Atrium gave a folder of its own.
pub(super) fn own_arguments(tool: &Known) -> &'static str {
    match tool.kind {
        "xedit" => OWN_XEDIT,
        _ => tool.arguments,
    }
}

/// Which known tool a program is.
pub(crate) fn kind_of(path: &Path) -> Option<&'static str> {
    recognise(path).map(|known| known.kind)
}

fn app_bundle(path: &Path) -> bool {
    path.extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("app"))
        && real_directory(path)
        && real_directory(&path.join("Contents"))
        && install::regular(&path.join("Contents/Info.plist"))
}
/// The spelling to start a program with, if it leads back to the same file. Windows ignores a dot
/// or space at the end of a folder's name there, and could find another program.
pub(super) fn startable(path: &Path) -> Option<PathBuf> {
    let plain = PathBuf::from(plain_path(path.to_str()?));
    (path.is_absolute() && plain.canonicalize().ok()? == path).then_some(plain)
}
/// These need the launch checks, which tools do without.
fn starts_game(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default();
    [install::GAME, install::SKSE]
        .iter()
        .any(|game| name.eq_ignore_ascii_case(game))
}
pub(super) fn tool_status(path: &Path) -> &'static str {
    let is_exe = path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("exe"));
    let runs_here = if app_bundle(path) {
        cfg!(target_os = "macos")
    } else if is_exe && install::regular(path) {
        cfg!(windows) && !starts_game(path)
    } else {
        return "missing";
    };
    match startable(path) {
        None => "missing",
        Some(_) if runs_here => "ready",
        Some(_) => "unsupported",
    }
}

/// The path to save for a program that the user chose.
fn picked(selected: &Path) -> Result<String> {
    if !app_bundle(selected) && !install::regular(selected) {
        return Err(TOOL);
    }
    if starts_game(selected) {
        return Err(GAME_TOOL);
    }
    let path = selected.canonicalize().map_err(|_| TOOL)?;
    let text = path.to_str().ok_or(TOOL)?;
    if text.chars().any(char::is_control) || tool_status(&path) == "missing" {
        return Err(TOOL);
    }
    Ok(text.to_owned())
}

/// The arguments without the ones whose folder nobody has chosen yet. The tool then looks for it
/// itself.
fn fill(text: &str, mut find: impl FnMut(&str) -> Result<Option<String>>) -> Result<String> {
    let mut filled = String::new();
    let mut quoted = false;
    let one = |c: char| {
        quoted ^= c == '"';
        c == ' ' && !quoted
    };
    for argument in text.split(one).filter(|argument| !argument.is_empty()) {
        if let Some(argument) = place(argument, &mut find)? {
            if !filled.is_empty() {
                filled.push(' ');
            }
            filled += &argument;
        }
    }
    if filled.encode_utf16().count() > LONGEST_COMMAND {
        return Err(LONG);
    }
    Ok(filled)
}
fn place(
    argument: &str,
    find: &mut impl FnMut(&str) -> Result<Option<String>>,
) -> Result<Option<String>> {
    let mut filled = String::new();
    let mut rest = argument;
    while let Some((before, after)) = rest.split_once('{') {
        filled += before;
        let name = ["game", "data", "plugins", "output", "backups"]
            .into_iter()
            .find(|name| after.strip_prefix(name).is_some_and(|v| v.starts_with('}')));
        let Some(name) = name else {
            filled.push('{');
            rest = after;
            continue;
        };
        let Some(folder) = find(name)? else {
            return Ok(None);
        };
        if folder.contains(|c: char| c == '"' || c.is_control()) {
            return Err(Failure::new(
                "UNSAFE_FOLDER",
                "The name of a folder has a character that cannot be part of a command. Rename the folder, then try again.",
            ));
        }
        rest = &after[name.len() + 1..];
        let quoted = filled.matches('"').count() % 2 == 1;
        let quote = if !quoted && folder.contains(' ') {
            "\""
        } else {
            ""
        };
        filled += quote;
        filled += &folder;
        // Only the top of a drive ends like this. Most programs take `\"` for a quotation mark
        // that belongs to the text.
        if folder.ends_with('\\') && (!quote.is_empty() || rest.starts_with('"')) {
            filled.push('\\');
        }
        filled += quote;
    }
    filled += rest;
    Ok(Some(filled))
}

impl Store {
    /// The list for a profile, without tools from mods that are not on in it.
    pub(super) fn tools(&self, in_mods: &[InMod]) -> Result<Vec<Tool>> {
        let data = self.data_folder()?;
        let made = self.made_programs();
        let mut query = self.0.prepare(
            "SELECT id,name,path,arguments,pinned FROM local_tools ORDER BY position,id",
        )?;
        let tools = query
            .query_map([], |r| {
                let saved: String = r.get(2)?;
                let known = recognise(Path::new(&saved));
                let Some((path, status)) = find(&saved, in_mods, data.as_deref()) else {
                    return Ok(None);
                };
                Ok(Some(Tool {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    status,
                    kind: known.map_or("other", |tool| tool.kind),
                    arguments: r.get(3)?,
                    suggested: known.map_or("", |tool| match made(&path) {
                        true => own_arguments(tool),
                        false => tool.arguments,
                    }),
                    needs_deployment: known.is_some_and(|tool| tool.needs_deployment),
                    pinned: r.get(4)?,
                    path: plain_path(&path.to_string_lossy()),
                }))
            })?
            .filter_map(rusqlite::Result::transpose)
            .collect::<rusqlite::Result<_>>()?;
        Ok(tools)
    }
    pub(super) fn add_tool(&self, selected: &Path, target: Option<&Target>) -> Result<()> {
        let text = picked(selected)?;
        // It can be there from its mod.
        let there = self.tools(&self.in_mods(target)?)?;
        if there.iter().any(|tool| tool.path == plain_path(&text)) {
            return Ok(());
        }
        let path = Path::new(&text);
        let (name, arguments) = match recognise(path) {
            Some(tool) => (tool.name, tool.arguments),
            None => (path.file_stem().and_then(|v| v.to_str()).ok_or(TOOL)?, ""),
        };
        self.insert_tool(name, &text, arguments)
    }
    /// Says where the program of a tool is now. Everything else about it stays.
    pub(super) fn find_tool(&self, id: &str, selected: &Path) -> Result<()> {
        let text = picked(selected)?;
        if is_from_mod(&self.tool_file(id)?) {
            return Err(GONE);
        }
        let other = "SELECT 1 FROM local_tools WHERE path=?1 AND id<>?2";
        if self.0.prepare(other)?.exists([&text, id])? {
            return Err(Failure::new(
                "TOOL_THERE",
                "This program is in the list already.",
            ));
        }
        self.change_tool(
            "UPDATE local_tools SET path=?2 WHERE id=?1",
            params![id, text],
        )
    }
    /// Removing one twice is fine.
    pub(super) fn remove_tool(&mut self, id: &str) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute(
            "UPDATE local_tools SET position=position-1
             WHERE position>(SELECT position FROM local_tools WHERE id=?1)",
            [id],
        )?;
        tx.execute("DELETE FROM local_tools WHERE id=?1", [id])?;
        Ok(tx.commit()?)
    }
    pub(super) fn rename_tool(&self, id: &str, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > LONGEST_NAME || name.contains(char::is_control)
        {
            return Err(Failure::new(
                "INVALID_NAME",
                "Use a name with 1 to 64 visible characters.",
            ));
        }
        self.change_tool(
            "UPDATE local_tools SET name=?2 WHERE id=?1",
            params![id, name],
        )
    }
    pub(super) fn set_arguments(&self, id: &str, arguments: &str) -> Result<()> {
        let arguments = arguments.trim();
        if arguments.contains(char::is_control) {
            return Err(Failure::new(
                "INVALID_ARGUMENTS",
                "Write the arguments on one line, without tabs.",
            ));
        }
        if arguments.chars().count() > LONGEST_ARGUMENTS {
            return Err(LONG);
        }
        if !arguments.is_empty() && SHELLS.contains(&stem(Path::new(&self.tool_file(id)?)).as_str())
        {
            return Err(Failure::new(
                "SHELL_ARGUMENTS",
                "This program would run other programs from its arguments. Add the program that you want to start instead.",
            ));
        }
        self.change_tool(
            "UPDATE local_tools SET arguments=?2 WHERE id=?1",
            params![id, arguments],
        )
    }
    pub(super) fn pin_tool(&self, id: &str, pinned: bool, target: Option<&Target>) -> Result<()> {
        // Only what the list shows counts, or nobody could tell which one to unpin.
        let there = self.tools(&self.in_mods(target)?)?;
        let others = there.iter().filter(|tool| tool.pinned && tool.id != id);
        if pinned && others.count() >= PINS {
            return Err(Failure::new(
                "TOO_MANY_PINS",
                "Four tools are already pinned. Unpin one of them first.",
            ));
        }
        self.change_tool(
            "UPDATE local_tools SET pinned=?2 WHERE id=?1",
            params![id, pinned],
        )
    }
    /// `ids` names every tool once, in the new order. Those from mods can be missing, because the
    /// list only has them for some profiles. They keep their place.
    pub(super) fn order_tools(&mut self, ids: &[String]) -> Result<()> {
        let tx = self.0.transaction()?;
        // A second page may have added or removed one since this one loaded its list.
        let mut wanted: Vec<_> = ids.iter().collect();
        wanted.sort();
        let current = tx
            .prepare("SELECT id,path FROM local_tools ORDER BY position,id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<(String, String)>>>()?;
        let named = |id: &String| wanted.binary_search(&id).is_ok();
        let hidden = |(id, path): &(String, String)| is_from_mod(path) && !named(id);
        let mut listed: Vec<_> = current.iter().filter(|tool| !hidden(tool)).collect();
        listed.sort();
        if !wanted.iter().copied().eq(listed.iter().map(|(id, _)| id)) {
            return Err(Failure::new(
                "STALE_TOOLS",
                "The list of tools changed in the meantime. Reload it, then try again.",
            ));
        }
        let mut next = ids.iter();
        let order = current.iter().filter_map(|tool| {
            if hidden(tool) {
                Some(&tool.0)
            } else {
                next.next()
            }
        });
        for (position, id) in order.enumerate() {
            tx.execute(
                "UPDATE local_tools SET position=?2 WHERE id=?1",
                params![id, position],
            )?;
        }
        Ok(tx.commit()?)
    }
    fn change_tool(&self, sql: &str, values: impl rusqlite::Params) -> Result<()> {
        match self.0.execute(sql, values)? {
            0 => Err(GONE),
            _ => Ok(()),
        }
    }
    fn tool_file(&self, id: &str) -> Result<String> {
        let path = self
            .0
            .query_row("SELECT path FROM local_tools WHERE id=?1", [id], |r| {
                r.get::<_, String>(0)
            })
            .optional()?;
        path.ok_or(GONE)
    }

    /// How to start a tool for a profile. Ask again after native user confirmation, and only
    /// start it if the answer is still the same.
    pub fn tool_start(&self, target: Option<&Target>, id: &str) -> Result<ToolStart> {
        let _lock = library::lock(&self.1)?;
        if let Some(target) = target {
            check(&self.0, target)?;
        }
        let saved = self.tool_file(id)?;
        let data = self.data_folder()?;
        let (path, status) =
            find(&saved, &self.in_mods(target)?, data.as_deref()).ok_or(UNAVAILABLE)?;
        let program = Some(path.as_path())
            .filter(|_| status == "ready")
            .and_then(startable)
            .ok_or(unavailable(status))?;
        let sql = "SELECT name,arguments FROM local_tools WHERE id=?1";
        let row = |r: &rusqlite::Row| Ok((r.get(0)?, r.get(1)?));
        let (name, arguments): (String, String) = self.0.query_row(sql, [id], row)?;
        let arguments = fill(&arguments, |name| self.folder_for(target, &path, name))?;
        let folder = program.parent().ok_or(TOOL)?.to_owned();
        Ok(ToolStart {
            by_steam: super::kind_of(&program) == Some("creationkit"),
            program,
            arguments,
            folder,
            name,
        })
    }
    /// The folder that a tool gets for its output, if its arguments ask for one.
    pub(crate) fn output_for(&self, program: &Path, target: &Target) -> Result<Option<String>> {
        let path = program.canonicalize().unwrap_or(program.to_owned());
        let there = self.tools(&self.in_mods(Some(target))?)?;
        let own = plain_path(path.to_str().ok_or(TOOL)?);
        let asks = |tool: &Tool| tool.path == own && tool.arguments.contains("{output}");
        if !there.iter().any(asks) {
            return Ok(None);
        }
        self.folder_for(Some(target), &path, "output")
    }
    /// What a placeholder stands for in the arguments of a program, or nothing if it has not been
    /// chosen or saved yet.
    pub(super) fn folder_for(
        &self,
        target: Option<&Target>,
        program: &Path,
        placeholder: &str,
    ) -> Result<Option<String>> {
        let path = match placeholder {
            "game" | "data" => {
                let Some(game) = self.selected_game()? else {
                    return Ok(None);
                };
                let folder = startable(Path::new(&game.folder)).filter(|_| game.valid);
                let folder = folder.ok_or(install::INVALID)?;
                if placeholder == "game" {
                    folder
                } else {
                    folder.join("Data")
                }
            }
            "backups" => match self.program_folder(program, None)? {
                Some(folder) => folder,
                None => return Ok(None),
            },
            _ => {
                let Some(target) = target else {
                    return Ok(None);
                };
                if placeholder == "output" {
                    let own = self.program_folder(program, Some(&target.id))?;
                    let all = match own {
                        Some(folder) => folder,
                        None => profile_data::folder(&self.1, &target.id, Group::Output)?,
                    };
                    let own = all.join(output_name(program));
                    profile_data::ensure(&own)?;
                    own
                } else {
                    let list = profile_data::folder(&self.1, &target.id, Group::Plugins)?
                        .join("plugins.txt");
                    if !install::regular(&list) {
                        return Ok(None);
                    }
                    list
                }
            }
        };
        let text = path.to_str().ok_or(TOOL)?;
        Ok(Some(plain_path(text)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(text: &str) -> String {
        let find = |name: &str| {
            Ok(match name {
                "game" => Some(r"C:\My Games\Skyrim".to_owned()),
                "data" => Some(r"D:\".to_owned()),
                "output" => Some(r"C:\{game}".to_owned()),
                _ => None,
            })
        };
        fill(text, find).unwrap()
    }

    #[test]
    fn folders_go_into_the_arguments_without_changing_the_rest() {
        for (text, wanted) in [
            ("", ""),
            (r#"-SSE  -D:"{game}""#, r#"-SSE -D:"C:\My Games\Skyrim""#),
            // Only a folder outside quotation marks needs its own.
            ("--game-path={game}", r#"--game-path="C:\My Games\Skyrim""#),
            (r#"-d:"{game}\" -x"#, r#"-d:"C:\My Games\Skyrim\" -x"#),
            (r#"--a="{data}" -b {data}"#, r#"--a="D:\\" -b D:\"#),
            // What was filled in is not looked at again.
            ("{output}", r"C:\{game}"),
            // The whole argument goes, including the part in front and spaces in it.
            (r#"-a -P:"x y {plugins}" {plugins}z -c"#, "-a -c"),
            ("{other} { {game", "{other} { {game"),
            (r#""one two" three"#, r#""one two" three"#),
            (r#"open "{game}"#, r#"open "C:\My Games\Skyrim"#),
        ] {
            assert_eq!(filled(text), wanted, "{text}");
        }
        assert_eq!(
            filled("\"{game}\u{e9}{{game}"),
            "\"C:\\My Games\\Skyrim\u{e9}{C:\\My Games\\Skyrim"
        );

        let long = |name: &str| Ok(Some(name.repeat(300)));
        assert_eq!(
            fill("{game}{game}", long).unwrap_err().code,
            "LONG_ARGUMENTS"
        );
        let unsafe_name = |_: &str| Ok(Some(r#"/a" b"#.to_owned()));
        assert_eq!(
            fill("{game}", unsafe_name).unwrap_err().code,
            "UNSAFE_FOLDER"
        );
    }

    #[test]
    fn known_tools_are_found_by_their_exact_names() {
        let kind = |file: &str| recognise(Path::new(file)).map(|tool| (tool.kind, tool.name));
        for (file, kind_and_name) in [
            ("SSEEdit.exe", Some(("xedit", "SSEEdit"))),
            ("sseedit64.EXE", Some(("xedit", "SSEEdit"))),
            (
                "SSEEditQuickAutoClean.exe",
                Some(("xedit", "SSEEdit Quick Auto Clean")),
            ),
            ("LOOT.exe", Some(("loot", "LOOT"))),
            ("LootFilter.exe", None),
            (
                "Pandora Behaviour Engine+.exe",
                Some(("pandora", "Pandora Behaviour Engine+")),
            ),
            (
                "Nemesis Unlimited Behavior Engine.exe",
                Some(("nemesis", "Nemesis")),
            ),
            ("BodySlide x64.exe", Some(("bodyslide", "BodySlide"))),
            (
                "OutfitStudio x64.exe",
                Some(("outfitstudio", "Outfit Studio")),
            ),
            ("xTESEdit64.exe", Some(("xedit", "SSEEdit"))),
            ("DynDOLODx64.exe", Some(("dyndolod", "DynDOLOD"))),
            ("TexGenx64.exe", Some(("texgen", "TexGen"))),
            ("Wrye Bash.exe", Some(("wryebash", "Wrye Bash"))),
            (
                "Cathedral_Assets_Optimizer.exe",
                Some(("cao", "Cathedral Assets Optimizer")),
            ),
            ("64.exe", None),
            ("", None),
        ] {
            assert_eq!(kind(file), kind_and_name, "{file}");
        }
        for tool in &KNOWN {
            assert!(tool.name.len() <= LONGEST_NAME);
            assert!(
                tool.arguments.matches('"').count() % 2 == 0,
                "{}",
                tool.name
            );
            for file in tool.files {
                assert_eq!(file_key(Path::new(file)), *file);
            }
        }
    }
}
