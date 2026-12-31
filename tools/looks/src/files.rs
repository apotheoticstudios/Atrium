//! The files that the game can load from a Data folder, loose and in archives.
use crate::archives;
use crate::rules::in_parallel;
use atrium_plugins::Data;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::{fs, io};

#[derive(Clone, Copy, PartialEq)]
pub enum Place {
    Loose,
    Archive,
    Game,
    Nowhere,
}

impl Place {
    pub fn is_mod(self) -> bool {
        matches!(self, Self::Loose | Self::Archive)
    }
}

/// Whether it can be one. With an empty or other file, the game makes people purple.
// shortcut: one that is cut off later counts as whole. Compare its size with its head if that happens.
pub fn is_texture(file: &Path) -> bool {
    let mut head = [0; 4];
    match fs::File::open(file).and_then(|mut file| file.read_exact(&mut head)) {
        Ok(()) => head == *b"DDS ",
        // One that is in use is not damaged.
        Err(e) => e.kind() != ErrorKind::UnexpectedEof,
    }
}

#[derive(Default)]
pub struct Files {
    pub data: Data,
    /// Each file in an archive, and which one of `mods` brings it. `None` if only the game does.
    pub archives: HashMap<String, Option<usize>>,
    /// The archives of mods, by their names in Data.
    pub mods: Vec<(String, PathBuf)>,
    /// What could not be read.
    pub open: Vec<String>,
    /// All archives were read, those of the game too. Only then a file can be called missing.
    all: bool,
}

impl Files {
    pub fn read(data: &Data) -> io::Result<Self> {
        let mut files = Self {
            data: data.clone(),
            all: true,
            ..Self::default()
        };
        let mut games = [("skyrim - meshes", false), ("skyrim - textures", false)];
        // The game loads them in some order. Here it is at least the same each time.
        for (spelled, path) in data.files("")? {
            let name = spelled.to_lowercase();
            if !name.ends_with(".bsa") {
                continue;
            }
            for (start, found) in &mut games {
                *found |= name.starts_with(*start);
            }
            // The Creations of Bethesda are named like ccBGSSSE001.
            let creation = name.starts_with("cc") && name.get(5..8) == Some("sse");
            let game =
                creation || name.starts_with("skyrim - ") || name.starts_with("_resourcepack");
            match archives::names(&path) {
                Ok(names) => {
                    for name in names {
                        let home = files.archives.entry(name).or_insert(None);
                        if !game {
                            *home = Some(files.mods.len());
                        }
                    }
                    if !game {
                        files.mods.push((spelled, path));
                    }
                }
                Err(e) => {
                    files.all = false;
                    files.open.push(e.to_string());
                }
            }
        }
        if games.iter().any(|(_, found)| !found) {
            files.all = false;
            files.open.push(
                "Missing textures and morphs: the archives of the game are not in this folder"
                    .into(),
            );
        }
        Ok(files)
    }

    /// Gives the content of these files, named in lower case, to `then`, if a mod brings them. It
    /// leaves out what is packed in a way that it cannot read.
    pub fn read_all(
        &self,
        names: &BTreeSet<String>,
        mut then: impl FnMut(&str, &[u8]),
    ) -> io::Result<()> {
        let mut inside: BTreeMap<usize, HashSet<&str>> = BTreeMap::new();
        let mut loose = Vec::new();
        for name in names {
            if let Some(path) = self.data.find(name) {
                loose.push((name, path));
            } else if let Some(Some(home)) = self.archives.get(&name.to_lowercase()) {
                inside.entry(*home).or_default().insert(name);
            }
        }
        // Not all at once, since a mesh can be large.
        for some in loose.chunks(16) {
            let read = in_parallel(some, |(_, path)| fs::read(path));
            for ((name, _), file) in some.iter().zip(read) {
                then(name, &file?);
            }
        }
        for (home, names) in inside {
            archives::read(&self.mods[home].1, |name| names.contains(name), &mut then)?;
        }
        Ok(())
    }

    /// Whether it is there and in no archive.
    pub fn has(&self, file: &str) -> bool {
        self.data.find(file).is_some()
    }

    pub fn place(&self, file: &str) -> Place {
        if self.has(file) {
            return Place::Loose;
        }
        match self.archives.get(&file.to_lowercase()) {
            Some(None) => Place::Game,
            Some(Some(_)) => Place::Archive,
            None => Place::Nowhere,
        }
    }

    /// The file in Data that has it: itself, or the archive of a mod.
    pub fn home(&self, file: &str) -> Option<String> {
        if self.has(file) {
            return Some(file.replace('\\', "/"));
        }
        let home = (*self.archives.get(&file.to_lowercase())?)?;
        Some(self.mods[home].0.clone())
    }

    pub fn is_missing(&self, file: &str) -> bool {
        self.all && self.place(file) == Place::Nowhere
    }
}

/// A path as a mesh names it, which may leave out the first folder.
pub fn below(folder: &str, path: &str) -> String {
    let path = path.to_lowercase().replace('/', "\\");
    let path = path.trim_start_matches('\\');
    let path = path.strip_prefix("data\\").unwrap_or(path);
    let inside = path.strip_prefix(folder).and_then(|p| p.strip_prefix('\\'));
    format!("{folder}\\{}", inside.unwrap_or(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_comes_with_its_own_content() {
        let folder =
            std::env::temp_dir().join(format!("atrium-looks-files-{}", std::process::id()));
        let names: BTreeSet<_> = (0..40).map(|n| format!("textures\\{n}.dds")).collect();
        fs::create_dir_all(folder.join("textures")).unwrap();
        for name in &names {
            fs::write(folder.join(name.replace('\\', "/")), name).unwrap();
        }
        let files = Files::read(&Data::new(&*folder)).unwrap();
        let mut found = Vec::new();
        let gone = files.read_all(&names, |name, content| {
            assert_eq!(content, name.as_bytes());
            found.push(name.to_owned());
        });
        fs::remove_dir_all(&folder).unwrap();
        gone.unwrap();
        assert!(names.iter().eq(&found), "{found:?}");
    }
}
