//! Which clothes fit the body that is installed, as the outfit builder wrote it down.
use atrium_plugins::{Armor, Data, Game, Race, below_meshes};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;

/// At the top of the mod with the built clothes.
const LIST: &str = "Atrium outfits.json";

/// Only what counts here. The answers of the user are in it too.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct List {
    without: Vec<Without>,
    /// Nothing before the first build.
    no_files: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct Without {
    mesh: String,
}

/// How badly something fits. Better ones are smaller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    /// It is built for the body, or nothing says that it is not.
    #[default]
    Good,
    /// It does not follow the shape of the body.
    Stiff,
    /// There are only files for another body.
    OtherBody,
    /// It leaves more of the body bare than it covers, and the user wants no such clothes.
    Bare,
}

/// The meshes that do not fit well. Without a list there are none.
#[derive(Default)]
pub struct Meshes(HashMap<String, Fit>);

impl Meshes {
    pub fn read(data: &Data, problems: &mut Vec<String>) -> Self {
        let Some(path) = data.find(LIST) else {
            return Self::default();
        };
        let list = fs::read(path).ok();
        let list = list.and_then(|text| serde_json::from_slice::<List>(&text).ok());
        let Some(list) = list else {
            problems.push(format!(
                "{LIST} cannot be read, so clothes for another body are not told apart. Build the \
                 outfits again."
            ));
            return Self::default();
        };
        let stiff = list.no_files.into_iter().flatten();
        let stiff = stiff.map(|mesh| (key(&mesh), Fit::Stiff));
        let other = list.without.into_iter();
        let other = other.map(|one| (key(&one.mesh), Fit::OtherBody));
        Self(stiff.chain(other).collect())
    }

    /// What somebody of this race and sex wears with this piece.
    pub fn of(&self, game: &Game, race: &Race, female: bool, armor: &Armor) -> Fit {
        if self.0.is_empty() {
            return Fit::Good;
        }
        let meshes = game.meshes(race, armor, female).into_iter();
        let fits = meshes.filter_map(|mesh| self.0.get(&key(mesh)));
        fits.max().copied().unwrap_or_default()
    }
}

/// The outfit builder names a mesh without what stands for thin and heavy people.
pub fn key(mesh: &str) -> String {
    let mesh = below_meshes(mesh);
    let mesh = mesh.strip_suffix(".nif").unwrap_or(&mesh);
    let name = ["_0", "_1"].iter().find_map(|end| mesh.strip_suffix(end));
    name.unwrap_or(mesh).into()
}
