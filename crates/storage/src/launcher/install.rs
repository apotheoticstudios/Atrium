use super::version;
use crate::{preview::real_directory, Failure, Result};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MARKER: &str = "Atrium offline test installation v1\n";
pub(super) const GAME: &str = "SkyrimSE.exe";
pub(super) const SKSE: &str = "skse64_loader.exe";
pub(super) const INVALID: Failure = Failure::new(
    "INVALID_GAME",
    "Choose the Skyrim Special Edition folder containing SkyrimSE.exe and Data/Skyrim.esm. Links and incomplete installations are not supported.",
);

#[derive(Debug, Serialize)]
pub struct Installation {
    pub folder: String,
    pub runtime: Option<String>,
    pub source: String,
    pub skse: bool,
    pub valid: bool,
}

pub(crate) fn regular(path: &Path) -> bool {
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    meta.is_file()
}
pub(crate) fn small_text(path: &Path) -> Option<String> {
    if !regular(path) {
        return None;
    }
    let mut output = String::new();
    File::open(path)
        .ok()?
        .take(1024 * 1024 + 1)
        .read_to_string(&mut output)
        .ok()?;
    (output.len() <= 1024 * 1024).then_some(output)
}

/// Whether a folder has what every installation of Skyrim SE has.
pub(crate) fn is_game(root: &Path) -> bool {
    let data = root.join("Data");
    real_directory(&data) && regular(&root.join(GAME)) && regular(&data.join("Skyrim.esm"))
}

fn local(root: &Path) -> bool {
    root.is_absolute()
        && real_directory(root)
        && fs::canonicalize(root).ok().as_deref() == Some(root)
}

pub(super) fn inspect(path: &Path, source: &str) -> Installation {
    let root = local(path);
    let data = path.join("Data");
    let game = path.join(GAME);
    let demo = source == "demo";
    let marked = || small_text(&path.join(".atrium-demo")).as_deref() == Some(MARKER);
    let valid = root
        && match demo {
            true => real_directory(&data) && marked(),
            false => is_game(path),
        };
    let runtime = if valid && !demo {
        File::open(game)
            .ok()
            .and_then(|mut f| version::runtime(&mut f))
    } else {
        None
    };
    Installation {
        folder: path.to_string_lossy().into_owned(),
        source: source.into(),
        skse: valid && !demo && regular(&path.join(SKSE)),
        runtime,
        valid,
    }
}

pub(super) fn manual(folder: &Path, source: &str) -> Result<Installation> {
    if !real_directory(folder) {
        return Err(INVALID);
    }
    let root = fs::canonicalize(folder).map_err(|_| INVALID)?;
    if root.to_str().is_none() {
        return Err(INVALID);
    }
    let game = inspect(&root, source);
    if !game.valid {
        return Err(INVALID);
    }
    Ok(game)
}

/// A private test fixture next to the catalogue. It contains no game assets
/// or binaries, and can be bound to the existing disposable deployment UI.
pub(super) fn demo(catalogue: &Path) -> Result<Installation> {
    let root = catalogue.with_extension("demo");
    if !root.try_exists()? {
        fs::create_dir(&root)?;
        fs::create_dir(root.join("Data"))?;
        let mut marker = File::create_new(root.join(".atrium-demo"))?;
        marker.write_all(MARKER.as_bytes())?;
        marker.sync_all()?;
    }
    manual(&root, "demo").map_err(|_| Failure::new(
        "INVALID_DEMO",
        "The demo folder is missing its marker or Data folder. Move it aside before creating a new demo.",
    ))
}

// Only read Steam's quoted key/value pairs. Ignore unknown keys and comments,
// and don't expand environment variables or execute anything in a manifest.
pub(super) fn values<'a>(text: &'a str, wanted: &'a str) -> impl Iterator<Item = String> + 'a {
    text.lines().filter_map(move |line| {
        let mut items = line.trim_start().strip_prefix('"')?.split('"');
        if !items.next()?.eq_ignore_ascii_case(wanted) || !items.next()?.trim().is_empty() {
            return None;
        }
        let v = items.next()?;
        items.next()?;
        (!v.is_empty() && !v.chars().any(char::is_control)).then(|| v.replace("\\\\", "\\"))
    })
}
fn candidate(library: &Path) -> Option<Installation> {
    let apps = library.join("steamapps");
    if !real_directory(&apps) {
        return None;
    }
    let common = apps.join("common");
    if !real_directory(&common) {
        return None;
    }
    let text = small_text(&apps.join("appmanifest_489830.acf")).unwrap_or_default();
    let name = values(&text, "installdir")
        .next()
        .filter(|name| !name.contains(['/', '\\', ':']) && name != "." && name != "..")
        .unwrap_or_else(|| "Skyrim Special Edition".into());
    manual(&common.join(name), "steam").ok()
}

/// The folders that Epic's launcher lists, from its folder of manifests.
pub(super) fn epic(manifests: &Path) -> Vec<PathBuf> {
    let files = fs::read_dir(manifests).into_iter().flatten().flatten();
    let folder = |entry: fs::DirEntry| {
        let text = small_text(&entry.path())?;
        let item: serde_json::Value = serde_json::from_str(&text).ok()?;
        Some(PathBuf::from(item.get("InstallLocation")?.as_str()?))
    };
    files.take(1000).filter_map(folder).collect()
}

/// Looks in Steam's libraries, and then in the folders that other stores name.
pub(super) fn detect(roots: Vec<PathBuf>, others: Vec<(PathBuf, &str)>) -> Result<Installation> {
    for root in roots {
        if let Some(game) = candidate(&root) {
            return Ok(game);
        }
        if let Some(text) = small_text(&root.join("steamapps/libraryfolders.vdf")) {
            for path in values(&text, "path").take(64) {
                let path = PathBuf::from(path);
                if !path.is_absolute()
                    || path.to_string_lossy().starts_with("//")
                    || path.to_string_lossy().starts_with(r"\\")
                {
                    continue;
                }
                if let Some(game) = candidate(&path) {
                    return Ok(game);
                }
            }
        }
    }
    let mut others = others.into_iter();
    if let Some(game) = others.find_map(|(folder, source)| manual(&folder, source).ok()) {
        return Ok(game);
    }
    Err(Failure::new(
        "GAME_NOT_FOUND",
        "Skyrim SE was not found in the libraries of Steam, GOG or Epic. Choose the game folder or use the demo.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_custom_install_in_a_secondary_steam_library_without_writing_game_files() {
        let tmp = tempfile::tempdir().unwrap();
        let steam = tmp.path().join("Steam");
        let second = tmp.path().join("More games");
        let game = second.join("steamapps/common/SSE");
        fs::create_dir_all(steam.join("steamapps")).unwrap();
        fs::create_dir_all(game.join("Data")).unwrap();
        fs::write(
            steam.join("steamapps/libraryfolders.vdf"),
            format!(
                r#""path"   "{}""#,
                second.display().to_string().replace('\\', "\\\\")
            ),
        )
        .unwrap();
        fs::write(
            second.join("steamapps/appmanifest_489830.acf"),
            r#""installdir"   "SSE""#,
        )
        .unwrap();
        fs::write(game.join("SkyrimSE.exe"), version::fixture()).unwrap();
        assert!(detect(vec![steam.clone()], vec![]).is_err());
        fs::write(game.join("Data/Skyrim.esm"), "temporary marker").unwrap();
        fs::write(game.join("skse64_loader.exe"), "temporary marker").unwrap();
        let picked = detect(vec![steam], vec![]).unwrap();
        assert_eq!(picked.runtime.as_deref(), Some("1.6.1170.0"));
        assert!(picked.skse && picked.valid);
        assert_eq!(fs::read_dir(game.join("Data")).unwrap().count(), 1);

        let manifests = tmp.path().join("Manifests");
        fs::create_dir(&manifests).unwrap();
        fs::write(manifests.join("broken.item"), "{").unwrap();
        let item = serde_json::json!({ "InstallLocation": game, "AppName": "made up" });
        fs::write(manifests.join("a.item"), item.to_string()).unwrap();
        let others = epic(&manifests).into_iter().map(|folder| (folder, "epic"));
        let picked = detect(vec![], others.collect()).unwrap();
        assert_eq!((picked.source.as_str(), picked.valid), ("epic", true));
    }
}
