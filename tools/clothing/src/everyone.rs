//! Rules that only name mods, or all of them. Each person gets clothes of the type that fits.
use crate::combine::{FEET, HANDS_AND_FEET};
use crate::kinds::{For, Kind, Kinds, Main, OF_THE_GAME, Stock, WORN};
use crate::person::{Adults, Person, same};
use crate::rules::{
    Given, Groups, Others, Rule, Rules, given, in_parallel, is_somebody, is_stripped,
};
use crate::spid::What;
use crate::suits::{self, Rank, Suits};
use crate::types::OWNERS;
use crate::{choices, general, groups, rules};
use atrium_plugins::{Game, Id};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// All mods with clothes that nobody wears yet, and those in `Rules::also`.
const ALL: &str = "*";

/// What only the program decides, for rules that go by types.
#[derive(Clone, Debug, Default)]
pub struct Auto {
    /// The mods that came from the star.
    pub all: BTreeSet<String>,
    /// The mods are the files of the game, so only what many people wear there.
    pub of_game: bool,
    /// Only clothes that are made for these, and what they have in the game.
    pub owner: Option<For>,
    /// Only these people.
    pub only: Option<HashSet<Id>>,
    /// What suits most of these people, if that matters: where all get the same, and where there
    /// are several types to choose from.
    pub suits: Option<Suits>,
    /// The type of a slider that this stands for, for women or men.
    pub share: Option<(bool, Kind)>,
    /// How many of 100 have something of this type on top of their clothes.
    pub top: Option<u8>,
}

/// What these groups should wear, whatever they have on. All others stay with the kind of clothes
/// that they wear now, so a bandit chief keeps heavy armour and a merchant fine clothes.
const KINDS: [(&str, &[Main]); 6] = [
    ("Housecarls", &[Main::Strong, Main::Heavy, Main::Light]),
    ("Guards", &[Main::Heavy, Main::Light]),
    ("Soldiers", &[Main::Heavy, Main::Light]),
    ("Companions", &[Main::Heavy, Main::Light]),
    (
        "Vampire hunters and Silver Hand",
        &[Main::Heavy, Main::Light],
    ),
    ("Farmers and workers", &[Main::Simple]),
];

/// The rules that dress everybody who belongs to a group. The user can change them.
pub fn everyone() -> Vec<Value> {
    let rule = |(name, _): &(&str, &[&str])| {
        let kinds = KINDS.iter().find(|(group, _)| group == name);
        let kinds = kinds.map_or(&[][..], |(_, mains)| mains).iter();
        let kinds: Vec<_> = kinds.map(|main| Kind::of(*main)).collect();
        let mut rule = json!({
            "name": name,
            "who": {"groups": [name]},
            "except": {"own_look": true},
            "mods": [ALL],
            "kinds": kinds,
        });
        if ["Guards", groups::ARMIES].contains(name) {
            rule["uniform"] = true.into();
        }
        rule
    };
    groups::GROUPS.iter().map(rule).collect()
}

/// The rule for a town, before the user says what they wear there.
pub fn for_town(name: &str) -> Value {
    let others = groups::GROUPS.iter().map(|(name, _)| *name);
    let others = others.filter(|name| !groups::OF_A_TOWN.contains(name));
    json!({
        "name": name,
        "who": {"groups": [name]},
        "except": {"groups": others.collect::<Vec<_>>(), "own_look": true},
        "mods": [ALL],
        "kinds": [],
    })
}

/// Puts the names of the mods into the rules. One that stays with the type that people wear
/// becomes one rule for each type. What is made for some people goes to them first, and to nobody
/// else. Behind all of them come the rules for those who have none.
pub fn expand(
    game: &Game,
    mut rules: Rules,
    others: &Others,
    kinds: &Kinds,
    problems: &mut Vec<String>,
) -> Rules {
    let takes_all = |rule: &Rule| rule.mods.iter().any(|name| name == ALL);
    let survey = (rules.general.is_some() || rules.rules.iter().any(takes_all))
        .then(|| Survey::new(game, others, kinds));
    let free = survey.as_ref().map_or(Vec::new(), |survey| {
        unworn(game, survey, kinds, &rules.also)
    });
    // Else that is the reason, and the plan says it.
    let is_read = game.plugins.iter().all(|plugin| !plugin.broken);
    if free.is_empty() && is_read && survey.is_some() {
        problems.push("There is no mod with clothes that nobody wears yet.".into());
    }
    let of_free = special(game, kinds, &free);
    // A town that keeps its clothes also gets nothing from the rules for the work of its people.
    let general = rules.general.as_ref();
    let keeps = general.map_or(&[][..], |general| &general.keeps).iter();
    let keeps: Vec<_> = keeps.filter(|n| groups::is_town(n)).cloned().collect();
    let is_theirs = |name: &String| groups::OF_A_TOWN.iter().any(|one| same(one, name));
    for rule in rules.rules.iter_mut() {
        if rule.who.groups.iter().any(is_theirs) {
            rule.except.groups.extend(keeps.iter().cloned());
        }
    }
    let mut expanded = Vec::new();
    for mut rule in std::mem::take(&mut rules.rules) {
        if rule.mods.is_empty() {
            expanded.push(rule);
            continue;
        }
        if let Some(kind) = rule.kinds.iter().find(|kind| !kind.is_for_body()) {
            problems.push(format!(
                "Rule \"{}\": {} goes on top of other clothes, so nobody gets it instead of them.",
                rule.name,
                kind.text()
            ));
            rule.kinds.retain(|kind| kind.is_for_body());
        }
        let mut mods = BTreeSet::new();
        for name in &rule.mods {
            // `Plan::gone` has those that are not there.
            if let Some(plugin) = game.plugin(name) {
                mods.insert(plugin.name.clone());
            }
        }
        if takes_all(&rule) {
            let all = free.iter().filter(|name| !mods.contains(*name));
            rule.auto.all = all.cloned().collect();
            mods.extend(rule.auto.all.iter().cloned());
        }
        rule.mods = mods.into_iter().collect();
        rule.by_kind = true;
        for owner in of_free.iter().filter(|_| !rule.auto.all.is_empty()) {
            expanded.extend(for_owner(game, &rule, *owner, kinds));
        }
        if !rule.kinds.is_empty() {
            if rule.uniform || rule.kinds.len() > 1 {
                rule.auto.suits = most(game, &rule, kinds);
            }
            expanded.push(rule);
            continue;
        }
        for kind in WORN.map(Kind::of) {
            if rule.who.wears.is_empty() || rule.who.wears.contains(&kind) {
                let mut one = rule.clone();
                (one.who.wears, one.kinds) = (vec![kind], vec![kind]);
                if rule.uniform {
                    one.auto.suits = most(game, &one, kinds);
                }
                expanded.push(one);
            }
        }
    }
    if let (Some(general), Some(survey)) = (rules.general.take(), &survey) {
        let is_kept = |name| general.keeps.iter().any(|one| same(one, name));
        let mut at_home = Vec::new();
        if general.keeps.iter().any(|name| groups::is_town(name)) {
            let groups = Groups::new(game);
            let people = survey.people.iter().map(|seen| &seen.person);
            let those = people.filter(|person| groups.town(person).is_some_and(is_kept));
            at_home = those.map(|person| game.text_id(person.npc.id)).collect();
        }
        let all = general::Everybody {
            game,
            kinds,
            survey,
            free: &free,
            own: &of_game(game),
            special: &of_free,
            people: &rules.people,
            keeps: &general.keeps,
            at_home: &at_home,
        };
        let more = all.rules(&general, &expanded);
        expanded.extend(more.rules);
        (rules.shares, rules.kept) = (Some(more.shares), more.kept);
        rules.crowd = more.crowd;
    }
    // The outfit that somebody chose for one person counts, wherever it is in the list.
    expanded.sort_by_key(|rule| !rule.is_choice());
    rules.rules = expanded;
    rules
}

/// What suits the most of those whom a rule is about.
fn most(game: &Game, rule: &Rule, kinds: &Kinds) -> Option<Suits> {
    let adults: Adults = game.adults().map(|npc| (npc.id, npc)).collect();
    let found = rules::find(game, &adults, rule, kinds, &mut Vec::new());
    let all: Vec<_> = adults.values().copied().collect();
    let suits = in_parallel(&all, |npc| {
        let person = Person::new(game, &adults, npc, None);
        let fits = is_somebody(game, &person) && found.fits(game, &person, npc.id);
        fits.then(|| kinds.about(game, &person).1)
    });
    let mut counts: BTreeMap<Suits, usize> = BTreeMap::new();
    for suits in suits.into_iter().flatten() {
        *counts.entry(suits).or_default() += 1;
    }
    let most = counts.into_iter().max_by_key(|(_, count)| *count);
    Some(most.map_or_else(Suits::default, |(suits, _)| suits))
}

/// The files of the game itself that are active.
fn of_game(game: &Game) -> Vec<String> {
    let names = game.plugins.iter().map(|plugin| &plugin.name);
    let is_own = |name: &&String| OF_THE_GAME.iter().any(|one| same(one, name));
    names.filter(is_own).cloned().collect()
}

/// Whom these mods have clothes for that nobody else gets by itself.
fn special(game: &Game, kinds: &Kinds, mods: &[String]) -> Vec<For> {
    let stock = mods.iter().filter_map(|name| kinds.stock(name));
    let things = stock.flat_map(|stock| stock.outfits.iter().chain(&stock.bodies));
    let things = things.filter(|id| !kinds.is_at_home(game, **id));
    let owners = things.filter_map(|id| kinds.tag(*id)?.owner);
    let owners: BTreeSet<_> = owners.collect();
    let is_somebody = |owner: &For| matches!(owner, For::Some(_) | For::One(_));
    owners.into_iter().filter(is_somebody).collect()
}

/// The same rule, only for those whom something is made for. `None` if the mods have nothing.
pub fn for_owner(game: &Game, rule: &Rule, owner: For, kinds: &Kinds) -> Option<Rule> {
    let mut one = rule.clone();
    one.auto.owner = Some(owner);
    if one.kinds.is_empty() {
        one.kinds = vec![Kind::default()];
    }
    match owner {
        For::Some(at) if kinds.owners.are_there(at) => one.uniform |= OWNERS[at].uniform,
        For::One(id) => one.auto.only = Some(HashSet::from([id])),
        _ => return None,
    }
    let is_there = one
        .kinds
        .iter()
        .any(|kind| !bodies(game, &one, kinds, *kind).is_empty());
    is_there.then_some(one)
}

/// If a rule gives what a mod made for these. Whoever names the mod wants it for everybody.
fn gives(rule: &Rule, name: &str, owner: Option<For>) -> bool {
    match (rule.auto.owner, owner) {
        (own, owner) if own == owner => true,
        (Some(_), _) | (_, Some(For::Creatures)) => false,
        _ => !rule.auto.all.contains(name),
    }
}

/// The outfits and the pieces for the body that a rule may give of one type.
pub fn bodies(game: &Game, rule: &Rule, kinds: &Kinds, kind: Kind) -> Vec<Id> {
    let fits = |name: &str, id: &Id| {
        if rule.auto.of_game && !kinds.is_common(game, *id) {
            return false;
        }
        let Some(tag) = kinds.tag(*id) else {
            return false;
        };
        // Whoever names a style wants it for these people.
        let is_asked_for = kind.style.is_some() && rule.auto.owner.is_none();
        let is_theirs = is_asked_for && tag.owner != Some(For::Creatures);
        (is_theirs || gives(rule, name, tag.owner))
            && tag
                .kind
                .is_ok_and(|one| kind.takes(one) && one.is_for_body())
    };
    let stock = rule
        .mods
        .iter()
        .filter_map(|name| Some((name, kinds.stock(name)?)));
    let all = stock.flat_map(|(name, stock)| {
        let all = stock.outfits.iter().chain(&stock.bodies);
        all.filter(move |id| fits(name, id)).copied()
    });
    all.collect()
}

/// What a rule gives of the first of its types that its mods have at all: outfits, and pieces with
/// all that can go with them.
pub fn things(game: &Game, rule: &Rule, kinds: &Kinds) -> (Vec<Id>, Vec<Id>) {
    let covers = |id: &Id, kind: Kind| {
        kind.skimpy
            || [false, true]
                .iter()
                .any(|sex| kinds.covers(game, *id, *sex))
    };
    let found = rule
        .kinds
        .iter()
        .map(|kind| (*kind, bodies(game, rule, kinds, *kind)));
    let about = (game, rule, kinds);
    let suits = |id: &Id| {
        let most = rule.auto.suits;
        most.is_none_or(|suits| suits::rank(about, suits, *id) < Rank::Not)
    };
    let found: Vec<_> = found.filter(|(_, all)| !all.is_empty()).collect();
    let first = found.iter().find(|(_, all)| all.iter().any(suits));
    let first = first.or(found.first()).cloned();
    let stock = || rule.mods.iter().filter_map(|name| kinds.stock(name));
    // What is made for others stays with them.
    let is_theirs = |id: &Id| {
        let owner = kinds.tag(*id).and_then(|tag| tag.owner);
        let home = game.home(*id);
        owner.is_none() || home.is_some_and(|home| gives(rule, &home.name, owner))
    };
    let Some((kind, mut all)) = first else {
        // Boots or gloves alone go with what people have on.
        let parts = stock().flat_map(|stock| &stock.parts).filter(|id| {
            let slots = game.armor(**id).map_or(0, |armor| armor.slots);
            let is_one = slots & HANDS_AND_FEET != 0 && slots & !HANDS_AND_FEET == 0;
            let own = kinds
                .kind(**id)
                .filter(|_| is_one && rule.auto.owner.is_none());
            is_theirs(id) && own.is_some_and(|own| rule.kinds.iter().any(|kind| kind.takes(own)))
        });
        return (Vec::new(), parts.copied().collect());
    };
    all.retain(|id| covers(id, kind));
    let (outfits, mut pieces): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|id| game.outfit(*id).is_some());
    let homes: HashSet<_> = pieces
        .iter()
        .filter_map(|id| Some(&game.home(*id)?.name))
        .collect();
    let class = |id: &Id| game.armor(*id).map(|armor| kinds.class(armor));
    let classes: HashSet<_> = pieces.iter().map(class).collect();
    let parts = stock().flat_map(|stock| &stock.parts).filter(|id| {
        let is_shoe = game
            .armor(**id)
            .is_some_and(|armor| armor.slots & FEET != 0);
        let is_own = game
            .home(**id)
            .is_some_and(|home| homes.contains(&home.name));
        // A ring or a cloak has no class of its own.
        let own = kinds.kind(**id).unwrap_or_default();
        let goes = match kinds.is_picked(**id) {
            true => kind.main.is_none() || own.main == kind.main,
            false => classes.contains(&class(id)),
        };
        // The game itself has many rings, crowns and helmets that go with nothing.
        let slots = game.armor(**id).map_or(0, |armor| armor.slots);
        let is_plain = || slots & HANDS_AND_FEET != 0 && kinds.is_common(game, **id);
        let is_there = !rule.auto.of_game || is_plain();
        is_there && is_theirs(id) && (is_shoe || is_own) && (goes || !own.is_for_body())
    });
    let parts: Vec<_> = parts.copied().collect();
    pieces.extend(parts);
    (outfits, pieces)
}

/// All that a rule may choose by itself for the body, of any of its types. Nobody minds how much
/// something covers who asks for skimpy clothes.
pub fn all_bodies(game: &Game, rule: &Rule, kinds: &Kinds) -> Vec<Id> {
    let plain = rule.kinds.iter().filter(|kind| !kind.skimpy);
    plain
        .flat_map(|kind| bodies(game, rule, kinds, *kind))
        .collect()
}

/// One of the adults who can wear clothes, with what other mods do.
pub struct Seen<'a> {
    pub person: Person<'a>,
    /// Another mod surely gives an outfit.
    pub is_dressed: bool,
    /// Or an empty one, so that they would stand there with nothing on.
    pub is_stripped: bool,
}

pub struct Survey<'a> {
    pub people: Vec<Seen<'a>>,
    /// The plugins with something that somebody wears.
    worn: HashSet<&'a str>,
}

impl<'a> Survey<'a> {
    fn new(game: &'a Game, others: &Others, kinds: &Kinds) -> Self {
        let adults: Adults = game.adults().map(|npc| (npc.id, npc)).collect();
        let homes_of = choices::homes_of(game);
        let with_sellers = choices::with_sellers(game);
        let mut all: Vec<_> = adults.values().copied().collect();
        all.sort_by_key(|npc| npc.id);
        let seen = in_parallel(&all, |npc| {
            let person = Person::new(game, &adults, npc, None);
            if !is_somebody(game, &person) {
                return None;
            }
            // It takes some time, and here many can do it at once.
            kinds.about(game, &person);
            let given = given(game, others, &adults, npc);
            let is_outfit = |given: &Given| given.what == What::Outfit && given.fits.is_some();
            let is_stripped = is_stripped(game, &given);
            let is_dressed = !is_stripped && given.iter().any(is_outfit);
            let worn = choices::wears(game, (&homes_of, &with_sellers), &person, &given);
            let seen = Seen {
                person,
                is_dressed,
                is_stripped,
            };
            Some((seen, worn))
        });
        let (people, worn): (Vec<_>, Vec<_>) = seen.into_iter().flatten().unzip();
        Self {
            people,
            worn: worn.into_iter().flatten().collect(),
        }
    }
}

/// The plugins with something that somebody wears who may be a child, or is very small. Nobody else
/// gets what was made for them, whatever the user says about the mods that count as new.
pub fn not_for_adults(game: &Game) -> HashSet<&str> {
    let theirs = game.left_out().flat_map(|one| one.things);
    let theirs = theirs.flat_map(|id| choices::homes(game, id));
    // A mod whose only people are like that made all its clothes for them.
    let home = |id| game.home(id).map(|plugin| &*plugin.name);
    let of_adults: HashSet<_> = game.adults().filter_map(|npc| home(npc.id)).collect();
    let alone = game.left_out().filter_map(|one| home(one.id));
    let alone = alone.filter(|name| !of_adults.contains(name));
    theirs.chain(alone).collect()
}

/// The mods with clothes of which nobody wears anything, not even because of the rules of others.
/// What is in `also` counts too, but never what is not for adults.
fn unworn(game: &Game, survey: &Survey, kinds: &Kinds, also: &[String]) -> Vec<String> {
    let names = game.plugins.iter().map(|plugin| &plugin.name);
    let not_for_adults = not_for_adults(game);
    let has_clothes = |stock: &Stock| {
        let mut all = [&stock.outfits, &stock.bodies, &stock.parts].into_iter();
        all.any(|things| !things.is_empty())
    };
    names
        .filter(|name| !OF_THE_GAME.iter().any(|one| same(one, name)))
        .filter(|name| kinds.stock(name).is_some_and(has_clothes))
        .filter(|name| !not_for_adults.contains(&***name))
        .filter(|name| !survey.worn.contains(&***name) || also.iter().any(|one| same(one, name)))
        .cloned()
        .collect()
}
