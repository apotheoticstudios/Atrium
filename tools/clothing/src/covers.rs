//! Which clothes cover more of the body than they leave bare, for those who only want such.
use crate::colours;
use crate::combine::BODY;
use crate::everyone::stock;
use crate::kinds::Kinds;
use crate::picture;
use crate::rules::{Named, Rules, in_parallel, named};
use atrium_plugins::{Data, Game, Id};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io;
use std::path::Path;

#[derive(Default)]
pub struct Covering {
    /// Clothes, and if a woman wears them. Also those that the tool cannot see.
    pub too_little: HashSet<(Id, bool)>,
    /// Those that it can see, for the user to read.
    pub bare: Vec<Bare>,
}

/// Clothes that leave more bare than they cover.
#[derive(Clone, Debug, Serialize)]
pub struct Bare {
    #[serde(flatten)]
    thing: Named,
    /// On men, on women, or on both.
    men: bool,
    women: bool,
}

/// Of all that the rules may choose by themselves. `seen` is a file for the results, so that the
/// next plan is faster.
pub fn covering(
    game: &Game,
    data: &Data,
    rules: &Rules,
    kinds: &Kinds,
    seen: Option<&Path>,
) -> io::Result<Covering> {
    let by_kind = rules.rules.iter().filter(|rule| rule.by_kind);
    let stock =
        by_kind.flat_map(|rule| rule.kinds.iter().flat_map(|kind| stock(rule, kinds, *kind)));
    let things = stock.flat_map(|stock| stock.outfits.iter().chain(&stock.pieces));
    let things: BTreeSet<_> = things.filter(|id| is_for_body(game, **id)).collect();
    let things = things.into_iter().filter(|id| !kinds.is_picked(**id));
    // Where the game takes one of several, none of them may be too bare.
    let things = things.flat_map(|id| {
        let looks = 0..picture::looks(game, *id);
        looks.flat_map(|look| [(*id, false, look), (*id, true, look)])
    });
    let things: Vec<_> = things.collect();
    let meshes = picture::Meshes::read(game, data)?;
    let (mut known, mut covering) = (colours::known(seen), Covering::default());
    let mut bare: BTreeMap<Id, [bool; 2]> = BTreeMap::new();
    // On a slow disk, somebody can give up on the first plan. The next one goes on from there.
    for some in things.chunks(256) {
        let found = in_parallel(some, |one| meshes.bare(*one, &known));
        let mut is_new = false;
        for ((id, female, _), now) in some.iter().zip(found) {
            let share = now.as_ref().and_then(|(_, now)| now.found);
            if share.is_none_or(|bare| bare >= 0.5) {
                covering.too_little.insert((*id, *female));
            }
            let Some((name, now)) = now else {
                continue;
            };
            if covering.too_little.contains(&(*id, *female)) {
                bare.entry(*id).or_default()[usize::from(*female)] = true;
            }
            is_new |= known
                .bare
                .get(&name)
                .is_none_or(|seen| seen.from != now.from);
            known.bare.insert(name, now);
        }
        if let Some(file) = seen.filter(|_| is_new) {
            colours::keep(&known, file);
        }
    }
    let bare = bare.into_iter().map(|(id, [men, women])| Bare {
        thing: named(game, id),
        men,
        women,
    });
    covering.bare = bare.collect();
    Ok(covering)
}

/// An outfit, or a piece that takes its place. Shoes and hats cover little by themselves.
pub fn is_for_body(game: &Game, thing: Id) -> bool {
    game.armor(thing)
        .is_none_or(|armor| armor.slots & BODY != 0)
}
