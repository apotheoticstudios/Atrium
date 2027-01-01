//! Whom clothes of a style are made for. They get them first, and nobody gets by itself what is
//! only made for others. Whoever asks for exactly this style gets it in any case.
use crate::combine::{BODY, is_ours};
use crate::kinds::{Kind, Kinds, Main};
use crate::rules::Rule;
use crate::tags::{self, Tags};
use atrium_plugins::{Game, Id};

/// The reason for those who keep their clothes because of this. The window counts them.
pub const NOTHING: &str = "nothing in your mods suits them";
/// With fewer clothes of a style than this, all of them would look the same. So they also get what
/// suits everybody.
const ENOUGH: usize = 3;

struct Made {
    style: &'static str,
    /// Tags of those whom this suits best.
    first: &'static [&'static str],
    /// Tags of the others who can have it. `None` is everybody.
    others: Option<&'static [&'static str]>,
    /// The clothes of their work, so one is enough.
    work: bool,
}

/// Those without a tag for their work.
const NO_WORK: &str = "no work";

const fn work(style: &'static str, first: &'static [&'static str]) -> Made {
    Made {
        style,
        first,
        others: Some(&[]),
        work: true,
    }
}

const fn only(
    style: &'static str,
    first: &'static [&'static str],
    others: &'static [&'static str],
) -> Made {
    Made {
        style,
        first,
        others: Some(others),
        work: false,
    }
}

const fn best(style: &'static str, first: &'static [&'static str]) -> Made {
    Made {
        style,
        first,
        others: None,
        work: false,
    }
}

/// The place of armor that looks as good as what dragons and Daedra leave behind.
const STRONG: usize = 0;
/// Fine clothes that no style says more about, such as those for a party.
pub const FINE: usize = 1;
/// Nobody with one of these as their main work wears them, and nobody who has little, if they are not
/// well off.
const NOT_FINE: [&str; 7] = [
    "hard-workers",
    "outdoors",
    "servant",
    "cook",
    "fighters",
    "thalmor",
    "outlaws",
];
/// All others are for everybody. What has the name of a town, an army or a guild belongs to those,
/// see `OWNERS`.
const MADE: &[Made] = &[
    only("", &["jarl", "housecarl", "leader"], &[]),
    // `Suits::new` says for whom.
    only("", &[], &[]),
    // Clothes of a work.
    work("cook", &["cook"]),
    work("smith", &["smith"]),
    work("miner", &["miner"]),
    work("jester", &["jester"]),
    work("bard", &["bard"]),
    work("prisoner", &["prisoner"]),
    Made {
        others: Some(&["prisoner"]),
        ..work("beggar", &["beggar"])
    },
    Made {
        others: Some(&["cook"]),
        ..work("tavern", &["innkeeper", "servant"])
    },
    work("priest", &["priest"]),
    work("mage", &["mage", "warlock"]),
    work("necromancer", &["warlock"]),
    only(
        "worker",
        &["worker", "lumberjack", "hostler"],
        &["hard-workers"],
    ),
    only("farmer", &["farmer"], &["hard-workers", "poor", NO_WORK]),
    only("sailor", &["sailor", "fisher"], &[]),
    only("party", &["bard"], &[]),
    only("merchant", &["merchant"], &["rich", "innkeeper", "steward"]),
    only("noble", &["well-off"], &[]),
    only("royal", &["jarl", "ruler"], &["noble", "rich"]),
    best("traveler", &["traveller", "courier", "hunter"]),
    best("dunmer", &["dark-elf"]),
    // Armor of some.
    only("vampire", &["vampire"], &[]),
    only("assassin", &["assassin"], &["thief"]),
    only("thief", &["thief"], &["assassin", "bandit", "sailor"]),
    only("forsworn", &["forsworn"], &["bandit", "hunter"]),
    only("guard", &["guard"], &["soldier"]),
    only("dawnguard", &["vampire-hunter"], &[]),
    only("wolf", &["companion"], &["bandit", "hunter"]),
    only(
        "knight",
        &["housecarl", "vampire-hunter", "jarl"],
        &["companion", "guard", "soldier", "mercenary", "noble"],
    ),
    only(
        "bandit",
        &["bandit"],
        &["mercenary", "thief", "hunter", "forsworn"],
    ),
    // Nobody in the game wears it.
    only("falmer", &[], &[]),
    only("draugr", &[], &[]),
    best("ranger", &["hunter", "vampire-hunter", "traveller"]),
    // What it is made of.
    best("orcish", &["orc"]),
    best("elven", &["thalmor", "high-elf", "wood-elf"]),
    best("morrowind", &["dark-elf"]),
    best("nordic", &["housecarl", "guard", "companion", "skaal"]),
    best(
        "steel",
        &[
            "housecarl",
            "guard",
            "soldier",
            "companion",
            "vampire-hunter",
        ],
    ),
    best("scaled", &["housecarl", "guard", "bandit"]),
    best("chain", &["guard", "soldier", "bandit"]),
    best("iron", &["soldier", "bandit"]),
    best("leather", &["soldier", "thief", "bandit", "hunter"]),
    best(
        "fur",
        &[
            "guard",
            "companion",
            "forsworn",
            "bandit",
            "hunter",
            "skaal",
        ],
    ),
    best("bone", &["forsworn"]),
];

/// How well something suits somebody. Better ones are smaller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// The clothes of their work.
    Work,
    Best,
    Fine,
    /// It is only made for others.
    Not,
}

/// Where a style stands in `MADE`.
pub fn place_of(style: &str) -> Option<usize> {
    MADE.iter().position(|made| made.style == style)
}

/// The same for something with this type. Armor can also be made for some work, such as the boots
/// of a mage, and look strong although it is not.
pub fn of(kind: Kind, looks_strong: bool, work: Option<&str>) -> Option<usize> {
    let own = kind.style.and_then(place_of);
    let is_armor = matches!(kind.main, Some(Main::Heavy | Main::Light | Main::Strong));
    match own {
        _ if is_armor && (looks_strong || kind.main == Some(Main::Strong)) => Some(STRONG),
        Some(at) if MADE[at].others.is_some() => own,
        _ => work.and_then(place_of).or(own),
    }
}

pub fn is_only_for_some(place: usize) -> bool {
    MADE[place].others.is_some()
}

/// People with this work or this standing, or of this group of tags, in the middle of a sentence, like "cooks".
pub fn several(tag: &str) -> Option<String> {
    let names = tags::names();
    let sets = tags::SETS.map(|(id, name, _)| [id, name]);
    let mut all = names.work.iter().chain(&names.standing).chain(&sets);
    let name = all.find(|[id, _]| *id == tag)?[1];
    // These are names and no usual words.
    let is_name = ["jarl", "forsworn", "companion", "thalmor"].contains(&tag);
    Some(match is_name {
        true => name.to_owned(),
        false => name.to_lowercase(),
    })
}

/// For a window, such as "Only for cooks". Nothing if everybody gets it.
pub fn for_whom(style: &str) -> Option<String> {
    let made = &MADE[place_of(style)?];
    let others = made.others?;
    let first: Vec<_> = made.first.iter().filter_map(|tag| several(tag)).collect();
    let start = if others.is_empty() { "Only" } else { "Mostly" };
    Some(match first.as_slice() {
        [] => "Only if you choose them".to_owned(),
        [one] => format!("{start} for {one}"),
        // "innkeepers, servants and waitresses"
        all if all[all.len() - 1].contains(" and ") => format!("{start} for {}", all.join(", ")),
        [all @ .., last] => format!("{start} for {} and {last}", all.join(", ")),
    })
}

/// The styles that are the clothes of some work.
pub fn is_work(style: &str) -> bool {
    place_of(style).is_some_and(|at| MADE[at].work)
}

/// What suits somebody: one bit for each in `MADE`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Suits {
    first: u64,
    others: u64,
}

impl Suits {
    pub fn new(tags: &Tags) -> Self {
        let has = |tag: &&str| match *tag {
            NO_WORK => tags.work.is_empty(),
            tag => tags.has(tag),
        };
        let bits = |test: &dyn Fn(&Made) -> bool| {
            let all = MADE.iter().enumerate().filter(|(_, made)| test(made));
            all.fold(0, |bits, (at, _)| bits | 1 << at)
        };
        let main = tags.work.first();
        let is_other =
            main.is_some_and(|main| NOT_FINE.iter().any(|one| tags::means(one, main.id)));
        let is_fine = tags.has("well-off") || !(is_other || tags.has("needy"));
        Self {
            first: bits(&|made| made.first.iter().any(&has)),
            others: bits(&|made| made.others.is_none_or(|all| all.iter().any(&has)))
                | u64::from(is_fine) << FINE,
        }
    }

    /// Only what counts for these, so that more people are alike.
    pub fn among(self, places: u64) -> Self {
        Self {
            first: self.first & places,
            others: self.others & places,
        }
    }

    pub fn rank(self, place: Option<usize>) -> Rank {
        let Some(at) = place else {
            return Rank::Fine;
        };
        match (self.first >> at & 1, self.others >> at & 1) {
            (1, _) if MADE[at].work => Rank::Work,
            (1, _) => Rank::Best,
            (_, 1) => Rank::Fine,
            _ => Rank::Not,
        }
    }
}

/// If the rule leaves it to the tool who gets this, and where it stands in `MADE` then.
pub fn place_in(rule: &Rule, kinds: &Kinds, thing: Id) -> Option<usize> {
    if rule.auto.owner.is_some() || !(rule.by_kind || rule.auto.share.is_some()) {
        return None;
    }
    let tag = kinds.tag(thing)?;
    let own = tag.kind.ok()?;
    let share = rule.auto.share.map(|(_, kind)| kind);
    let is_asked_for = |kind: &Kind| {
        kind.style.is_some() && kind.takes(own)
            || tag.suits == Some(STRONG) && kind.main == Some(Main::Strong)
            // A share of everybody does not say who.
            || tag.suits == Some(FINE) && kind.main == Some(Main::Fine) && share.is_none()
    };
    let mut asked = rule.kinds.iter().chain(&share);
    tag.suits.filter(|_| !asked.any(is_asked_for))
}

/// All places that count for these things, as bits.
pub fn places<'a>(rule: &Rule, kinds: &Kinds, things: impl Iterator<Item = &'a Id>) -> u64 {
    let places = things.filter_map(|id| place_in(rule, kinds, *id));
    places.fold(0, |bits, at| bits | 1 << at)
}

/// How well this suits. What we made of pieces suits as well as its clothes for the body.
pub fn rank((game, rule, kinds): (&Game, &Rule, &Kinds), suits: Suits, thing: Id) -> Rank {
    let rank = |id: &Id| suits.rank(place_in(rule, kinds, *id));
    let Some(ours) = game.outfit(thing).filter(|_| is_ours(game, thing)) else {
        return rank(&thing);
    };
    let is_body = |id: &&Id| {
        game.armor(**id)
            .is_some_and(|armor| armor.slots & BODY != 0)
    };
    match ours.items.iter().any(|id| rank(id) == Rank::Not) {
        true => Rank::Not,
        false => {
            let body = ours.items.iter().filter(is_body).map(rank).min();
            body.unwrap_or(Rank::Fine)
        }
    }
}

/// If the user chose its mod by name.
pub fn is_named(game: &Game, rule: &Rule, thing: Id) -> bool {
    let home = game.home(thing);
    home.is_some_and(|home| !rule.auto.all.contains(&home.name))
}

/// Those of these things that suit the best. What is only made for others is never in it, except
/// of a mod that the user chose by its name and that has nothing else.
pub fn best_of<T>(
    about @ (game, rule, _): (&Game, &Rule, &Kinds),
    suits: Suits,
    mut things: Vec<T>,
    id: impl Fn(&T) -> Id,
) -> Vec<T> {
    let rank = |thing: &T| rank(about, suits, id(thing));
    let count = |one| things.iter().filter(|thing| rank(thing) == one).count();
    let worst = match () {
        () if count(Rank::Work) > 0 => Rank::Work,
        () if count(Rank::Best) >= ENOUGH => Rank::Best,
        () if things.iter().any(|thing| rank(thing) < Rank::Not) => Rank::Fine,
        () => Rank::Not,
    };
    let is_named = |thing: &T| is_named(game, rule, id(thing));
    things.retain(|thing| rank(thing) <= worst && (rank(thing) < Rank::Not || is_named(thing)));
    things
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags;
    use crate::types::STYLES;

    #[test]
    fn the_list_names_what_there_is() {
        assert!(MADE.len() <= 64, "one bit for each");
        for made in &MADE[2..] {
            let is_there = STYLES.iter().any(|style| style.id == made.style);
            assert!(is_there, "{}", made.style);
            let all = made.first.iter().chain(made.others.unwrap_or_default());
            for tag in all {
                assert!(*tag == NO_WORK || tags::is_one(tag), "{tag}");
            }
        }
    }
}
