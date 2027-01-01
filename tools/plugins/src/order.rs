//! Which plugins the game loads, and in which order.
use crate::Data;
use crate::file::{Header, header, text};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf, absolute};

pub const OFFICIAL: [&str; 5] = [
    "Skyrim.esm",
    "Update.esm",
    "Dawnguard.esm",
    "HearthFires.esm",
    "Dragonborn.esm",
];

pub struct Active {
    pub name: String,
    pub path: PathBuf,
    /// `None` if it cannot be read.
    pub header: Option<Header>,
}

/// The active plugins that are there. `plugins.txt` comes from the user's folder or the profile.
///
/// shortcut: a master that needs a plugin that is not one does not pull it up, as the game does.
/// Add it if such a pair turns up in a real load order.
pub fn active(data: &Data, plugins_txt: &Path) -> io::Result<Vec<Active>> {
    let folder = absolute(&data.folder)?;
    let there = data.files("").map_err(|e| at(&folder, &e))?.into_iter();
    let mut there: HashMap<_, _> = there.map(|one| (one.0.to_lowercase(), one)).collect();
    let creations = match fs::read(folder.with_file_name("Skyrim.ccc")) {
        Ok(bytes) => text(&bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let chosen = text(&fs::read(plugins_txt).map_err(|e| at(plugins_txt, &e))?);
    let chosen = chosen
        .lines()
        .filter_map(|line| line.trim().strip_prefix('*'));
    let early = OFFICIAL.into_iter().chain(creations.lines());

    let mut open = |names: &mut dyn Iterator<Item = &str>| {
        let mut all = Vec::new();
        for name in names {
            let Some((name, path)) = there.remove(&name.trim().to_lowercase()) else {
                continue;
            };
            let header = File::open(&path).and_then(|mut file| header(&mut file));
            let header = header.map_err(|e| at(&path, &e))?;
            let header = header.map(|h| kind_by_name(h, &name));
            all.push(Active { name, path, header });
        }
        io::Result::Ok(all)
    };
    let mut all = open(&mut early.into_iter())?;
    let (masters, others): (Vec<_>, Vec<_>) = open(&mut chosen.into_iter())?
        .into_iter()
        .partition(|p| p.header.as_ref().is_some_and(|h| h.master));
    all.extend(masters.into_iter().chain(others));
    Ok(all)
}

/// The error with the file that it is about.
fn at(path: &Path, error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// The ending of the file counts as well as the flags.
fn kind_by_name(mut header: Header, name: &str) -> Header {
    let name = name.to_lowercase();
    header.light |= name.ends_with(".esl");
    header.master |= name.ends_with(".esl") || name.ends_with(".esm");
    header
}
