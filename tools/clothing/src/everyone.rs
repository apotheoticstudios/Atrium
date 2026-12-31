//! Rules that only name mods, or all of them. Each person gets clothes of the kind that fits.
use crate::covers::is_for_body;
use crate::kinds::{self, Kind, Kinds, OF_THE_GAME, Stock, WORN};
use crate::person::{Adults, same};
use crate::rules::{Others, Rule, Rules};
use crate::{choices, groups};
use atrium_plugins::{Game, Id};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// All mods with clothes that nobody wears yet.
const ALL: &str = "*";

/// What these groups should wear, whatever they have on. All others stay with the kind of clothes
/// that they wear now, so a bandit chief keeps heavy armour and a merchant fine clothes.
const KINDS: [(&str, &[Kind]); 6] = [
    ("Housecarls", &[Kind::Strong, Kind::Heavy, Kind::Light]),
    ("Guards", &[Kind::Heavy, Kind::Light]),
    ("Soldiers", &[Kind::Heavy, Kind::Light]),
    ("Companions", &[Kind::Heavy, Kind::Light]),
    (
        "Vampire hunters and Silver Hand",
        &[Kind::Heavy, Kind::Light],
    ),
    ("Farmers and workers", &[Kind::Simple]),
];

/// The rules that dress everybody who belongs to a group. The user can change them.
pub fn everyone() -> Vec<Value> {
    let rule = |(name, _): &(&str, &[&str])| {
        let kinds = KINDS.iter().find(|(group, _)| group == name);
        let mut rule = json!({
            "name": name,
            "who": {"groups": [name]},
            "except": {"own_look": true},
            "mods": [ALL],
            "kinds": kinds.map_or(&[][..], |(_, kinds)| kinds),
        });
        if ["Guards", groups::ARMIES].contains(name) {
            rule["uniform"] = true.into();
        }
        rule
    };
    groups::GROUPS.iter().map(rule).collect()
}

/// Puts the names of the mods into the rules. One that stays with the kind that people wear
/// becomes one rule for each kind.
pub fn expand(
    game: &Game,
    rules: Rules,
    others: &Others,
    kinds: &Kinds,
    problems: &mut Vec<String>,
) -> Rules {
    let takes_all = |rule: &Rule| rule.mods.iter().any(|name| name == ALL);
    let free = match rules.rules.iter().any(takes_all) {
        true => unworn(game, others, kinds),
        false => Vec::new(),
    };
    // Else that is the reason, and the plan says it.
    let is_read = game.plugins.iter().all(|plugin| !plugin.broken);
    if free.is_empty() && is_read && rules.rules.iter().any(takes_all) {
        problems.push("There is no mod with clothes that nobody wears yet.".into());
    }
    let mut expanded = Vec::new();
    for mut rule in rules.rules {
        if rule.mods.is_empty() {
            expanded.push(rule);
            continue;
        }
        let mut mods = BTreeSet::new();
        for name in &rule.mods {
            match game.plugin(name) {
                Some(plugin) => drop(mods.insert(plugin.name.clone())),
                None if name == ALL => mods.extend(free.iter().cloned()),
                None => problems.push(format!(
                    "Rule \"{}\": The plugin {name} is not active.",
                    rule.name
                )),
            }
        }
        rule.mods = mods.into_iter().collect();
        rule.by_kind = true;
        if !rule.kinds.is_empty() {
            expanded.push(rule);
            continue;
        }
        for kind in WORN {
            if rule.who.wears.is_empty() || rule.who.wears.contains(&kind) {
                let mut one = rule.clone();
                (one.who.wears, one.kinds) = (vec![kind], vec![kind]);
                expanded.push(one);
            }
        }
    }
    // The outfit that somebody chose for one person counts, wherever it is in the list.
    let is_outfit = |rule: &Rule| !rule.outfits.is_empty() || !rule.combine.is_empty();
    expanded.sort_by_key(|rule| !(rule.who.is_personal() && is_outfit(rule)));
    Rules {
        rules: expanded,
        clothes: rules.clothes,
        people: rules.people,
        covered: rules.covered,
    }
}

/// What the mods of a rule have of one kind.
pub fn stock<'a>(rule: &Rule, kinds: &'a Kinds, kind: Kind) -> Vec<&'a Stock> {
    let stock = rule.mods.iter().filter_map(|name| kinds.stock(name, kind));
    stock.collect()
}

/// What the mods of a rule have of the first of its kinds that they have at all.
pub fn things(game: &Game, rule: &Rule, kinds: &Kinds) -> (Vec<Id>, Vec<Id>) {
    let of_kind = |kind: &Kind| -> (Vec<_>, Vec<_>) {
        let stock = stock(rule, kinds, *kind);
        let outfits = stock.iter().flat_map(|stock| &stock.outfits).copied();
        let pieces = stock.iter().flat_map(|stock| &stock.pieces).copied();
        let covers =
            |id: &Id| [false, true].map(|female| kinds.covers(game, *id, female)) != [false; 2];
        let bodies = outfits.clone().chain(pieces.clone());
        let bodies = bodies.filter(|id| is_for_body(game, *id));
        let mut bodies = bodies.map(|id| covers(&id)).peekable();
        // Shoes alone are no reason to take this kind.
        if bodies.peek().is_some() && !bodies.any(|covers| covers) {
            return Default::default();
        }
        (
            outfits.filter(covers).collect(),
            pieces.filter(covers).collect(),
        )
    };
    let mut all = rule.kinds.iter().map(of_kind);
    let first = all.find(|(outfits, pieces)| !outfits.is_empty() || !pieces.is_empty());
    first.unwrap_or_default()
}

/// The mods with clothes of which nobody wears anything, not even because of the rules of others.
fn unworn(game: &Game, others: &Others, kinds: &Kinds) -> Vec<String> {
    let adults: Adults = game.adults().map(|npc| (npc.id, npc)).collect();
    let worn = choices::worn(game, others, &adults);
    let names = game.plugins.iter().map(|plugin| &plugin.name);
    let has_clothes = |name: &&String| {
        kinds::ALL
            .iter()
            .any(|kind| kinds.stock(name, *kind).is_some())
    };
    names
        .filter(|name| !OF_THE_GAME.iter().any(|one| same(one, name)))
        .filter(has_clothes)
        .filter(|name| !worn.contains(&***name))
        .cloned()
        .collect()
}
