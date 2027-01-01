//! Chiefs and other leaders, who wear the best of what the tool can choose from.
use crate::kinds::on_body;
use crate::person::Person;
use crate::rules::Found;
use atrium_plugins::{Game, Id};
use std::cmp::Reverse;

/// If this person leads others, and the rule leaves the choice to the tool.
pub fn is_one(game: &Game, rule: &Found, person: &Person) -> bool {
    rule.rule.by_kind && !rule.rule.uniform && rule.kinds.about(game, person).0.has("leader")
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
