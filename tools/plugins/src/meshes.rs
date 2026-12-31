//! Whether the meshes that the plugins name are there, loose or in an archive.
use crate::archive::Archive;
use crate::record::{Armor, Race, Record};
use crate::{Data, Game};
use std::collections::HashSet;
use std::io;

impl Game {
    /// For `lacks_mesh`. A mesh is only called missing if the archives of the game are in the Data
    /// folder, and all archives there could be read.
    ///
    /// shortcut: an archive counts also if its plugin is not active, and the game does not load it
    /// then. Check that if somebody ever is invisible because of it.
    pub fn look_for_meshes(&mut self, data: &Data) -> io::Result<()> {
        self.lost.clear();
        let (mut packed, mut of_game) = (HashSet::new(), false);
        for (name, path) in data.files("")? {
            let name = name.to_lowercase();
            if !name.ends_with(".bsa") {
                continue;
            }
            of_game |= name.starts_with("skyrim - meshes");
            let is_wanted = |folder: &str| folder == "meshes" || folder.starts_with("meshes\\");
            let Some((_, files)) = Archive::open(&path, is_wanted) else {
                return Ok(());
            };
            packed.extend(files.into_iter().map(|(file, _)| file));
        }
        if !of_game {
            return Ok(());
        }
        let addons = self.records.values().filter_map(|record| match record {
            Some(Record::Addon(addon)) => Some(&addon.meshes),
            _ => None,
        });
        let named: HashSet<_> = addons.flatten().filter(|mesh| !mesh.is_empty()).collect();
        let is_lost = |mesh: &&&String| {
            let file = below_meshes(mesh);
            !packed.contains(&file) && data.find(&file).is_none()
        };
        let lost: HashSet<_> = named
            .iter()
            .filter(is_lost)
            .map(|m| (**m).clone())
            .collect();
        self.lost = lost;
        Ok(())
    }

    /// If a mesh that somebody of this race wears with this piece is not there. Only known after
    /// `look_for_meshes`.
    pub fn lacks_mesh(&self, race: &Race, armor: &Armor, female: bool) -> bool {
        let meshes = || self.meshes(race, armor, female);
        !self.lost.is_empty() && meshes().iter().any(|mesh| self.lost.contains(*mesh))
    }
}

/// The path from the Data folder on. A plugin may leave out the first folder or not.
pub fn below_meshes(mesh: &str) -> String {
    let path = mesh.to_lowercase().replace('/', "\\");
    let path = path.trim_start_matches('\\');
    let path = path.strip_prefix("data\\").unwrap_or(path);
    format!("meshes\\{}", path.strip_prefix("meshes\\").unwrap_or(path))
}
