//! Chiefs and other leaders, who wear the best of what the tool can choose from.
use crate::kinds::{on_body, words};
use crate::person::Person;
use crate::rules::Found;
use crate::types::has;
use atrium_plugins::{Game, Id};
use std::cmp::Reverse;

/// Nothing but the name says it of all of them.
const WORDS: [&str; 7] = [
    "boss",
    "captain",
    "chief",
    "chieftain",
    "leader",
    "master",
    "warlord",
];

/// If this person leads others.
pub fn leads(person: &Person) -> bool {
    let names = [person.name(), &person.npc.editor_id];
    let mut names = names.iter().map(|name| words(name));
    names.any(|words| has(&words, &WORDS))
}

/// The same, where the rule leaves the choice to the tool.
pub fn is_one(rule: &Found, person: &Person) -> bool {
    rule.rule.by_kind && !rule.rule.uniform && leads(person)
}

/// The third of these outfits and pieces that protects best, or that costs most among clothes. At
/// least two, so that not all leaders look the same.
pub fn best_of(game: &Game, mut things: Vec<Id>) -> Vec<Id> {
    let worth = |id: Id| {
        let armors = on_body(game, id).into_iter();
        armors.map(|armor| (armor.rating, armor.price)).max()
    };
    let mut all: Vec<_> = things.iter().map(|id| worth(*id)).collect();
    all.sort_by_key(|worth| Reverse(*worth));
    if let Some(least) = all.get(all.len().div_ceil(3).max(2) - 1) {
        things.retain(|id| worth(*id) >= *least);
    }
    things
}
