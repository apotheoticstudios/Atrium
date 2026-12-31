//! Shows and changes the settings of mods while the game is closed.
mod chords;
mod comments;
mod dmenu;
mod game;
mod ini;
mod json;
mod keys;
mod letters;
mod machine;
mod menus;
mod needs;
mod papyrus;
mod plugins;
mod presets;
mod saves;
mod scripts;
mod texts;
mod value;

use menus::Menus;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs, io};

const HELP: &str = "\
atrium-settings list  <Data folder> [<first>]
atrium-settings set   <Data folder> <mod> <setting> <value> [<first>]
atrium-settings reset <Data folder> <mod> <setting> [<first>]
atrium-settings keep  <Data folder> <mod or \"\"> <setting or \"\"> <true or false>
atrium-settings take  <Data folder> <true or false>
atrium-settings forget <Data folder> <mod>
atrium-settings make  <output folder>

`list` prints the menus of all mods that use MCM Helper, the settings files of SKSE plugins, the
menus of SkyUI, as our part in the game saw them or as the scripts of the mods make them, and the
keys that Skyrim uses itself, as JSON. `set` takes a
value as `list` shows it. `reset` goes back to the default of the mod, which only the menus have.
<first> is a folder like Data with the settings files as their mods brought them. With it, `list`
has the defaults of SKSE plugins too, and the settings that only the file of the mod has. `set` adds
these to the file that is there. If a mod brought settings for the menu of another one, as those of
a collection do, they are the defaults, and `reset` goes back to them.
`keep` says whether our part in the game sets this setting in every save, or all of a mod, or
anything at all. With `take`, the next save that is loaded gives all its settings to the others.
`forget` drops all that is set in every save for a mod, such as one that is gone.
`make` writes a mod with our part in the game, if AtriumSettings.dll is beside this program.
Close the game before a change: it reads these files only when it starts, and writes the one with
the hotkeys anew.";

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[&str]) -> Result<(), String> {
    if let ["keep", data, name, id, on @ ("true" | "false")] = *args {
        let data = Path::new(data);
        let menus = Menus::read(data, None, Some(name)).map_err(|e| e.to_string())?;
        return menus.keep(data, name, id, on == "true");
    }
    if let ["make", output] = *args {
        return saves::make(Path::new(output));
    }
    if let ["take", data, on @ ("true" | "false")] = *args {
        return saves::take(Path::new(data), on == "true");
    }
    if let ["forget", data, name] = *args {
        return saves::forget(Path::new(data), name);
    }
    let (data, change, first) = match *args {
        ["list", data] => (data, None, None),
        ["list", data, first] => (data, None, Some(first)),
        ["set", data, name, id, value] => (data, Some((name, id, Some(value))), None),
        ["set", data, name, id, value, first] => (data, Some((name, id, Some(value))), Some(first)),
        ["reset", data, name, id] => (data, Some((name, id, None)), None),
        ["reset", data, name, id, first] => (data, Some((name, id, None)), Some(first)),
        _ => return Err(HELP.into()),
    };
    let (data, first) = (Path::new(data), first.map(Path::new));
    for folder in [Some(data), first].into_iter().flatten() {
        if !folder.is_dir() {
            return Err(format!("There is no folder {}.", folder.display()));
        }
    }
    let only = change.map(|(name, ..)| name);
    let menus = Menus::read(data, first, only).map_err(|e| e.to_string())?;
    if let Some((name, id, value)) = change {
        return menus.set(data, first, name, id, value);
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&menus).map_err(|e| e.to_string())?
    );
    Ok(())
}

/// What is in a folder, by name. Nothing if there is no such folder.
fn entries(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(io::Error::new(
                e.kind(),
                format!("{}: {e}", folder.display()),
            ));
        }
    };
    let mut paths = entries
        .map(|e| Ok(e?.path()))
        .collect::<io::Result<Vec<_>>>()?;
    paths.sort_by_key(|path| path.to_string_lossy().to_lowercase());
    Ok(paths)
}
