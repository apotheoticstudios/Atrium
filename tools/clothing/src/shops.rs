//! Merchants who sell what people wear, with SkyPatcher. It adds goods to their chests when the game
//! starts and changes no save, and what a chest has already it does not add again.
use crate::kinds::{Kinds, OF_THE_GAME};
use crate::rules::{Plan, by_chance};
use crate::types::{For, Main, OWNERS};
use atrium_plugins::{Data, Game, Id, Shop};
use std::collections::BTreeSet;
use std::io;

/// Where it goes in Data.
pub const FILE: &str = "SKSE/Plugins/SkyPatcher/container/Atrium clothing.ini";
/// How many pieces a shop gets. All of them would drown what it has.
const MOST: usize = 20;

/// The lines, one for each shop that has something new.
pub fn lines(game: &Game, data: &Data, kinds: &Kinds, plan: &Plan) -> io::Result<Vec<String>> {
    let worn = plan.looks.values().flatten();
    let worn: BTreeSet<_> = worn.filter_map(|one| game.find(&one.named.id)).collect();
    let worn = worn.into_iter().filter_map(|id| {
        let of_game = |name: &str| OF_THE_GAME.iter().any(|one| one.eq_ignore_ascii_case(name));
        let is_new = game.home(id).is_some_and(|home| !of_game(&home.name));
        let main = kinds.kind(id).unwrap_or_default().main;
        // Nobody sells the uniform of a hold, or what was made for one person.
        let for_all = match kinds.tag(id).and_then(|tag| tag.owner) {
            None => true,
            Some(For::Some(owner)) => !OWNERS[owner].races.is_empty(),
            Some(_) => false,
        };
        let armor = game
            .armor(id)
            .filter(|_| is_new && for_all && main != Some(Main::Under))?;
        Some((armor, main, name(game, id)?))
    });
    let worn: Vec<_> = worn.collect();
    let is = |shop: &Shop, word: &str| {
        let words = shop.list.iter().filter_map(|id| game.other(*id));
        words
            .map(|word| &word.editor_id)
            .any(|own| own.eq_ignore_ascii_case(word))
    };
    // A mage sells robes and not what farmers wear.
    let is_mage = |shop: &Shop| is(shop, "VendorItemSpellTome") && !is(shop, "VendorItemArmor");
    let mut lines = Vec::new();
    for (chest, shops) in game.shops(data)? {
        let Some(chest) = name(game, chest) else {
            continue;
        };
        let mut goods: Vec<_> = worn
            .iter()
            .filter(|(armor, main, _)| {
                shops.iter().any(|shop| {
                    shop.sells(&armor.keywords) && (!is_mage(shop) || *main == Some(Main::Robes))
                })
            })
            .map(|(_, _, name)| (by_chance(&chest, name), format!("{name}~1")))
            .collect();
        goods.sort();
        goods.truncate(MOST);
        let goods: Vec<_> = goods.into_iter().map(|(_, name)| name).collect();
        if !goods.is_empty() {
            let goods = goods.join(",");
            lines.push(format!(
                "filterByContainers={chest}:addOnceToContainers={goods}"
            ));
        }
    }
    Ok(lines)
}

/// `Skyrim.esm|A6C0C`. `None` if SkyPatcher would read the name of the plugin differently.
fn name(game: &Game, id: Id) -> Option<String> {
    let id = game.text_id(id);
    let (id, plugin) = id.strip_prefix("0x")?.split_once('~')?;
    let is_plain = |letter: char| letter.is_ascii() && !",:;=|~".contains(letter);
    plugin
        .chars()
        .all(is_plain)
        .then(|| format!("{plugin}|{id}"))
}
