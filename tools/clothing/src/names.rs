//! What the things of each mesh are called in the game. The files of the outfit builder only have the
//! names that their makers gave them.
use crate::fit::key;
use crate::kinds::is_clothes;
use crate::rules::is_no_piece;
use atrium_plugins::Game;
use std::collections::BTreeMap;

/// The name of a thing for each mesh, which is named as the outfit builder does. Of several things
/// the first one without magic.
pub fn names(game: &Game) -> BTreeMap<String, &str> {
    let is_one = |id| is_no_piece(game, id).is_none();
    let all = game.armors().filter(|armor| !armor.name.is_empty());
    let all = all.filter(|armor| is_one(armor.id) && is_clothes(game, armor));
    let mut all: Vec<_> = all.collect();
    all.sort_by_key(|armor| (armor.enchanted, armor.id));
    let mut names = BTreeMap::new();
    for armor in all {
        for mesh in game.all_meshes(armor) {
            names.entry(key(mesh)).or_insert(&*armor.name);
        }
    }
    names
}
