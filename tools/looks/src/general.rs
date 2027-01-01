//! What everybody gets who has nothing else, by the sliders of a page: so many of 100 women with a strong
//! shape, so many with a tattoo. And what a mod made for one race, group or person, which comes before.
use crate::catalog::About;
use crate::dice::Share;
use crate::kinds::{CREATURES, Said};
use crate::rules::{EVERYBODY, Rule, Rules, Sex, Source, Who, people};
use crate::special::MadeFor;
use crate::with_commas;
use atrium_plugins::{Game, Id, Npc};
use serde::Deserialize;
use shared::tags::{Tags, means};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// How many of 100 get one of a kind, like `tattoos/back`. Nobody has to say it for each: the rest is for
/// those that have no number, as much for each look. Kinds that are not there do not count.
pub type Numbers = BTreeMap<String, u8>;

/// Ready numbers for shapes, for those that there are. So they still fit when the mods change.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Start {
    Natural,
    Bold,
}

impl Start {
    /// The window has the same in `LookTypes.tsx`. Average shapes, and those that nobody knows, have the rest.
    fn numbers<'a>(self, kinds: impl Iterator<Item = &'a str>) -> Numbers {
        let all = match self {
            Self::Natural => [("slim", 20), ("athletic", 20), ("curvy", 10), ("heavy", 5)],
            Self::Bold => [("slim", 10), ("athletic", 30), ("curvy", 35), ("heavy", 10)],
        };
        let mains: BTreeSet<_> = kinds.filter_map(|kind| kind.split('/').next()).collect();
        let mut own = all.to_vec();
        if !mains.contains("average") && !mains.contains("other") {
            own.retain(|(kind, _)| mains.contains(kind));
            let sum: u32 = own.iter().map(|(_, number)| number).sum();
            own.sort_by_key(|(_, number)| Reverse(*number));
            // Here the largest one has the rest, so that nobody goes without a shape.
            let others = own.into_iter().skip(1);
            own = others
                .map(|(kind, n)| (kind, (n * 100 + sum / 2) / sum))
                .collect();
        }
        let numbers = own.into_iter();
        numbers
            .map(|(kind, number)| (kind.to_owned(), number as u8))
            .collect()
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shares {
    /// Instead of numbers for `presets`.
    pub start: Option<Start>,
    pub women: OfSex,
    pub men: OfSex,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OfSex {
    pub presets: Numbers,
    pub skins: Numbers,
    /// Here a kind without a number is for nobody, since tattoos on everybody would be a surprise.
    pub paints: Numbers,
}

impl Shares {
    pub fn is_fine(&self) -> bool {
        let of_sex = |all: &OfSex| {
            let all = [&all.presets, &all.skins, &all.paints].into_iter();
            all.flat_map(BTreeMap::values).all(|number| *number <= 100)
        };
        of_sex(&self.women) && of_sex(&self.men)
    }

    /// Whether there are numbers for shapes, and for skins.
    pub fn are_set(&self) -> [bool; 2] {
        let both = [&self.women, &self.men];
        let some = |of: fn(&OfSex) -> &Numbers| both.iter().any(|sex| !of(sex).is_empty());
        let shapes = self.start.is_some() || some(|sex| &sex.presets);
        [shapes, some(|sex| &sex.skins)]
    }

    fn of(&self, sex: Sex) -> &OfSex {
        match sex {
            Sex::Female => &self.women,
            Sex::Male => &self.men,
        }
    }
}

/// Which shapes people have more often than others, and which less. Each shape that the numbers allow stays
/// possible.
pub struct Work {
    /// Of `tags.rs`, with its groups: what they do, how they fight, or how they live.
    tags: &'static [&'static str],
    more: &'static [&'static str],
    less: &'static [&'static str],
}

/// Never by race. A tag by itself counts before a group with it, and then the first group.
const WORK: [Work; 6] = [
    Work {
        tags: &["hunter", "courier", "bow", "sneaky"],
        more: &["slim", "athletic"],
        less: &["curvy", "heavy"],
    },
    Work {
        tags: &["bandit", "light", "outdoors"],
        more: &["average", "athletic"],
        less: &[],
    },
    Work {
        tags: &[
            "lumberjack",
            "forsworn",
            "heavy",
            "fighters",
            "hard-workers",
        ],
        more: &["athletic"],
        less: &["heavy"],
    },
    Work {
        tags: &["magic", "learned"],
        more: &["slim", "average"],
        less: &["athletic", "curvy", "heavy"],
    },
    Work {
        tags: &["needy"],
        more: &["slim"],
        less: &["athletic", "curvy", "heavy"],
    },
    Work {
        tags: &["cook", "innkeeper", "merchant", "well-off"],
        more: &["average", "curvy", "heavy"],
        less: &["athletic"],
    },
];

/// What counts for the shape of somebody, and the words for it. Whoever wears heavy armor is strong,
/// whatever they do. Then their main work says the most.
fn work_of(tags: &Tags) -> Option<(usize, &'static str)> {
    const FIGHTS: &str = "for how they fight";
    let fights = tags.fights.as_ref().map(|tag| tag.id);
    let all = [
        (fights.filter(|id| *id == "heavy"), FIGHTS),
        (tags.work.first().map(|tag| tag.id), "for their work"),
        (fights, FIGHTS),
        (Some(tags.standing.id), "for how they live"),
    ];
    all.into_iter().find_map(|(id, why)| {
        let id = id?;
        let at = |is_it: fn(&str, &str) -> bool| {
            let mut all = WORK.iter();
            all.position(|work| work.tags.iter().any(|tag| is_it(tag, id)))
        };
        Some((at(|tag, id| tag == id).or_else(|| at(means))?, why))
    })
}

/// Whom something suits that would look wrong on others. By a choice of the user anybody can have it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Suits {
    Everybody,
    /// Skins that wind and cold have made rough: those who live in the snow, and all of the next.
    Weathered,
    /// Scars and dirt: those who work hard, live poorly or fight.
    Worn,
    /// War paint and tribal tattoos.
    Fighters,
}

impl Suits {
    /// For a skin only its name can say it.
    fn of(Item { name, about, .. }: &Item, is_skin: bool) -> Self {
        // People are born with these, or have them from the sun.
        const BORN: &str = "freckle, mole, birthmark, beauty mark, vitiligo, stretch mark, \
            stretchmark, tan line, tanline";
        const ROUGH: &str = "dirt, dirty, grime, grimy, mud, muddy, blood, bloody, scar, scarred, \
            bruise, bruised, battle";
        let said = Said::by(name);
        match about.kind[0] {
            _ if is_skin && said.any(ROUGH) => Self::Worn,
            _ if is_skin && said.any("weathered, rugged") => Self::Weathered,
            _ if is_skin => Self::Everybody,
            "war-paint" => Self::Fighters,
            _ if about.kind.contains(&"nordic") => Self::Fighters,
            "scars" | "dirt" if !said.any(BORN) => Self::Worn,
            _ => Self::Everybody,
        }
    }

    fn is_for(self, tags: &Tags) -> bool {
        let is = |all: &[&str]| all.iter().any(|id| tags.has(id));
        // Of the others with armor nothing says what they do.
        let fights = || {
            is(&["fighters", "skaal", "reach"])
                || tags.work.is_empty() && is(&["heavy", "light", "bow"])
        };
        let is_clean = || is(&["well-off", "priest"]);
        match self {
            Self::Everybody => true,
            Self::Weathered => !is_clean() && is(&["cold"]) || Self::Worn.is_for(tags),
            Self::Worn => {
                !is_clean() && (is(&["hard-workers", "outdoors", "needy", "thief"]) || fights())
            }
            Self::Fighters => !is_clean() && fights(),
        }
    }
}

/// How a rule shares out its looks. Without numbers each of them is for as many.
#[derive(Clone, Default)]
pub struct Split {
    pub numbers: Numbers,
    /// Moves the shares, but not how many get a look at all. With the words for why.
    pub work: Option<(&'static Work, &'static str)>,
    /// Of each look, by its name.
    pub kinds: HashMap<String, String>,
    /// Only of this kind.
    pub of: String,
}

/// The shares are of 100 times 100, since a part of a percent counts too.
const ALL: u32 = 100;

impl Split {
    pub fn shares<'a>(&self, all: &[usize], name: impl Fn(usize) -> &'a str) -> Vec<Share> {
        let kind = |at: &usize| self.kinds.get(name(*at)).map_or("", String::as_str);
        let all: Vec<_> = all.iter().map(|at| (*at, kind(at))).collect();
        let of = self.numbers.get(&self.of).copied().unwrap_or(100);
        let mut shares = Vec::new();
        if !all.is_empty() {
            self.split(&self.of, u32::from(of) * ALL, &all, &mut shares);
        }
        shares.retain(|(share, _)| *share > 0);
        match self.work {
            Some((work, _)) => self.fit(work, shares, name),
            None => shares,
        }
    }

    fn main(&self, name: &str) -> &str {
        let kind = self.kinds.get(name).map_or("", String::as_str);
        kind.split('/').next().unwrap_or_default()
    }

    /// The kinds that somebody with one of these looks has more often, and why.
    pub fn more(&self, names: &[&str]) -> Option<String> {
        let (work, why) = self.work?;
        let is_more = names
            .iter()
            .any(|name| work.more.contains(&self.main(name)));
        is_more.then(|| format!("{} {why}", work.more.join(" or ")))
    }

    fn fit<'a>(
        &self,
        work: &Work,
        shares: Vec<Share>,
        name: impl Fn(usize) -> &'a str,
    ) -> Vec<Share> {
        let (looks, mut nobody): (Vec<_>, Vec<_>) =
            shares.into_iter().partition(|(_, all)| !all.is_empty());
        let whole: u32 = looks.iter().map(|(share, _)| share).sum();
        let mut moved = Vec::new();
        for (share, all) in looks {
            let count = all.len() as u64;
            let mut kinds: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
            for at in all {
                kinds.entry(self.main(name(at))).or_default().push(at);
            }
            for (main, all) in kinds {
                // Three times as often, or half as often.
                let often = match main {
                    main if work.more.contains(&main) => 6,
                    main if work.less.contains(&main) => 1,
                    _ => 2,
                };
                let share = u64::from(share) * all.len() as u64 * often * 1000 / count;
                moved.push((share, all));
            }
        }
        // The usual ones first, since a page only names a few.
        moved.sort_by_key(|(share, _)| Reverse(*share));
        let sum: u64 = moved.iter().map(|(share, _)| share).sum();
        let moved = moved.into_iter().map(|(share, all)| {
            let share = share * u64::from(whole) / sum.max(1);
            (share as u32, all)
        });
        let mut shares: Vec<_> = moved.filter(|(share, _)| *share > 0).collect();
        shares.append(&mut nobody);
        shares
    }

    fn split(&self, of: &str, whole: u32, all: &[(usize, &str)], to: &mut Vec<Share>) {
        // Each kind that is one step smaller. What is of no smaller one stays here.
        let mut smaller: BTreeMap<&str, Vec<(usize, &str)>> = BTreeMap::new();
        for (at, kind) in all {
            let start = if of.is_empty() { 0 } else { of.len() + 1 };
            let end = kind.get(start..).and_then(|rest| rest.find('/'));
            let end = end.map_or(kind.len(), |end| start + end);
            smaller.entry(&kind[..end]).or_default().push((*at, kind));
        }
        let number = |kind: &str| {
            let number = self.numbers.get(kind).filter(|_| kind != of);
            number.map(|number| u32::from(*number) * ALL)
        };
        let has_number = |kind: &str| {
            let is_in =
                |known: &String| known.strip_prefix(kind).is_some_and(|r| r.starts_with('/'));
            kind != of && self.numbers.keys().any(is_in)
        };
        let set: u32 = smaller.keys().filter_map(|kind| number(kind)).sum();
        let is_open = |kind: &&&str| number(kind).is_none();
        let open: usize = smaller
            .iter()
            .filter(|(kind, _)| is_open(kind))
            .map(|(_, all)| all.len())
            .sum();
        // Too much in all, or too little of a smaller kind: then each is for as much more or less.
        let is_too_much = set > whole;
        let fills = set > 0 && open == 0 && !of.is_empty();
        let part = |share: u32| {
            if is_too_much || fills {
                share * whole / set
            } else {
                share
            }
        };
        let rest = whole.saturating_sub(set);
        let mut others = BTreeSet::new();
        for (kind, all) in &smaller {
            let share = match number(kind) {
                Some(share) => part(share),
                None if has_number(kind) => rest * all.len() as u32 / open as u32,
                None => {
                    others.extend(all.iter().map(|(at, _)| *at));
                    continue;
                }
            };
            if *kind == of {
                to.push((share, all.iter().map(|(at, _)| *at).collect()));
            } else {
                self.split(kind, share, all, to);
            }
        }
        if !others.is_empty() {
            // In the order that they came in.
            let mut mine: Vec<_> = all.iter().map(|(at, _)| *at).collect();
            mine.retain(|at| others.contains(at));
            let others = mine;
            to.push((rest * others.len() as u32 / open as u32, others));
        } else if open == 0 && !fills {
            // Whoever is left keeps what they have.
            to.push((rest, Vec::new()));
        }
    }

    /// Those that somebody can get.
    fn given(&self, names: &[String]) -> Vec<String> {
        let all: Vec<_> = (0..names.len()).collect();
        let shares = self.shares(&all, |at| &names[at]);
        let mut given: Vec<_> = shares.into_iter().flat_map(|(_, all)| all).collect();
        given.sort_unstable();
        given.into_iter().map(|at| names[at].clone()).collect()
    }
}

/// A shape, a skin or a tattoo.
pub struct Item {
    /// Whether somebody can get it who has not been chosen for it.
    pub by_chance: bool,
    pub name: String,
    pub sexes: Vec<Sex>,
    pub about: About,
}

impl Item {
    pub fn is_for_all(&self) -> bool {
        self.by_chance && self.about.made_for.is_none()
    }
}

type Looks = [Vec<String>; 3];

/// For those of a kind, and only them: first single people, then groups, then races.
fn made_for(all: &[Vec<Item>; 3], shares: &Shares) -> Vec<Rule> {
    let mut found: BTreeMap<(u8, &str), (&Who, Looks)> = BTreeMap::new();
    let mut paints: BTreeMap<_, Vec<String>> = BTreeMap::new();
    for (at, items) in all.iter().enumerate() {
        for item in items.iter().filter(|item| item.by_chance) {
            let Some(MadeFor { name, who }) = &item.about.made_for else {
                continue;
            };
            let rank = match who {
                who if !who.npcs.is_empty() => 0,
                who if !who.factions.is_empty() => 1,
                _ => 2,
            };
            let (_, looks) = found
                .entry((rank, name))
                .or_insert_with(|| (who, Looks::default()));
            looks[at].push(item.name.clone());
            if at == 2 {
                for sex in &item.sexes {
                    let place = (rank, &**name, *sex as usize, item.about.kind[0]);
                    paints.entry(place).or_default().push(item.name.clone());
                }
            }
        }
    }
    let mut rules = Vec::new();
    for ((rank, name), (who, [presets, skins, _])) in found {
        let title = format!("Made for {name}");
        rules.push(Rule {
            presets,
            skins,
            ..Rule::new(&title, who.clone(), Source::MadeFor)
        });
        for sex in [Sex::Female, Sex::Male] {
            for (kind, number) in &shares.of(sex).paints {
                let place = (rank, name, sex as usize, &**kind);
                let Some(paints) = paints.get(&place).filter(|_| *number > 0) else {
                    continue;
                };
                let who = Who {
                    sex: Some(sex),
                    ..who.clone()
                };
                rules.push(Rule {
                    paints: paints.clone(),
                    // Not each Nord has a tattoo because there is one for Nords. They get it in place of the
                    // others, as often as everybody.
                    chance: if rank == 2 { *number } else { 100 },
                    ..Rule::new(&title, who, Source::MadeFor)
                });
            }
        }
    }
    rules
}

/// If somebody with this ID and these tags is meant.
type IsOne<'a> = &'a dyn Fn(&Id, &Tags) -> bool;

/// Of these looks, those that suit one group of people after the other: first those whom the most suits, and
/// last everybody else. `None` is everybody.
fn suiting<'a>(of: &Rules, all: &[&'a Item], is_skin: bool) -> Vec<(Option<Suits>, Vec<&'a Item>)> {
    if !of.work {
        return vec![(None, all.to_vec())];
    }
    let suits: Vec<_> = all.iter().map(|item| Suits::of(item, is_skin)).collect();
    let up_to = |most: &[Suits]| -> Vec<_> {
        let mine = all.iter().zip(&suits);
        let mine = mine.filter(|(_, suits)| most.contains(suits));
        mine.map(|(item, _)| *item).collect()
    };
    const EACH: [Suits; 4] = [
        Suits::Everybody,
        Suits::Weathered,
        Suits::Worn,
        Suits::Fighters,
    ];
    let special = (1..EACH.len())
        .rev()
        .filter(|at| suits.contains(&EACH[*at]));
    let special = special.map(|at| (Some(EACH[at]), up_to(&EACH[..=at])));
    special.chain([(None, up_to(&EACH[..1]))]).collect()
}

/// All that nobody has chosen. `of.tags` has to be known. `wanted` is whether women and men get a shape and a skin
/// by chance.
pub fn rules(all: &[Vec<Item>; 3], of: &Rules, wanted: [[bool; 2]; 2]) -> Vec<Rule> {
    let shares = &of.shares;
    let mut rules = made_for(all, shares);
    for (title, sex) in EVERYBODY {
        let numbers = shares.of(sex);
        let of_sex = |at: usize| -> Vec<&Item> {
            let items = all[at].iter().filter(|item| item.is_for_all());
            items.filter(|item| item.sexes.contains(&sex)).collect()
        };
        let who = |is_one: Option<IsOne>| Who {
            sex: Some(sex),
            only: is_one.map(|is_one| {
                let tags = of.tags.iter().filter(|(id, tags)| is_one(id, tags));
                tags.map(|(id, _)| *id).collect()
            }),
            ..Who::default()
        };
        let who_suits = |suits: Option<Suits>| match suits {
            Some(suits) => who(Some(&|_, tags| suits.is_for(tags))),
            None => who(None),
        };
        let split = |items: &[&Item], numbers: &Numbers, kind: &str| {
            let kinds = items.iter();
            let kinds = kinds.map(|item| (item.name.clone(), item.about.kind.join("/")));
            let split = Split {
                numbers: numbers.clone(),
                kinds: kinds.collect(),
                of: kind.into(),
                work: None,
            };
            let names: Vec<_> = items.iter().map(|item| item.name.clone()).collect();
            (split.given(&names), split)
        };
        let wanted = |at: usize| {
            let is_wanted = wanted[at][sex as usize];
            if is_wanted { of_sex(at) } else { Vec::new() }
        };
        let shapes = wanted(0);
        let start = shares.start.map(|start| {
            let kinds: Vec<_> = shapes
                .iter()
                .map(|item| item.about.kind.join("/"))
                .collect();
            start.numbers(kinds.iter().map(|kind| &**kind))
        });
        let (presets, shapes) = split(&shapes, start.as_ref().unwrap_or(&numbers.presets), "");
        if of.work && !presets.is_empty() {
            let mut people: BTreeMap<_, HashSet<Id>> = BTreeMap::new();
            for (id, tags) in &of.tags {
                if let Some(found) = work_of(tags) {
                    people.entry(found).or_default().insert(*id);
                }
            }
            for ((at, why), people) in people {
                let split = Split {
                    work: Some((&WORK[at], why)),
                    ..shapes.clone()
                };
                rules.push(Rule {
                    presets: presets.clone(),
                    splits: [split, Split::default(), Split::default()],
                    ..Rule::new(
                        title,
                        who(Some(&|id, _| people.contains(id))),
                        Source::General,
                    )
                });
            }
        }
        let skins = wanted(1);
        for (suits, skins) in suiting(of, &skins, true) {
            let (skins, of_skins) = split(&skins, &numbers.skins, "");
            // The last one is for everybody, with the shapes of those without a tag.
            let (presets, shapes) = match suits {
                Some(_) => Default::default(),
                None => (presets.clone(), shapes.clone()),
            };
            rules.push(Rule {
                presets,
                skins,
                splits: [shapes, of_skins, Split::default()],
                ..Rule::new(title, who_suits(suits), Source::General)
            });
        }
        let paints = of_sex(2);
        for (kind, number) in &numbers.paints {
            if kind.contains('/') {
                continue;
            }
            let mine = paints.iter().filter(|item| item.about.kind[0] == kind);
            let mine: Vec<_> = mine.copied().collect();
            for (suits, mine) in suiting(of, &mine, false) {
                let (names, split) = split(&mine, &numbers.paints, kind);
                if !names.is_empty() {
                    rules.push(Rule {
                        paints: names,
                        chance: *number,
                        splits: [Split::default(), Split::default(), split],
                        ..Rule::new(title, who_suits(suits), Source::General)
                    });
                }
            }
        }
    }
    rules
}

/// What the user chose for people that it was not made for. They get it.
pub fn for_others(game: &Game, rules: &Rules, all: &[Vec<Item>; 3]) -> Vec<String> {
    let mut lines = Vec::new();
    let everybody = people(game);
    for rule in rules
        .rules
        .iter()
        .filter(|rule| rule.source == Source::User)
    {
        let lists = [&rule.presets, &rule.skins, &rule.paints];
        for (items, names) in all.iter().zip(lists) {
            let named = items.iter().filter(|item| names.contains(&item.name));
            for Item { name, about, .. } in named {
                let (of, who) = match (&about.made_for, about.out) {
                    (_, Some(CREATURES)) => ("creatures", None),
                    (Some(made), _) => (&*made.name, Some(&made.who)),
                    _ => continue,
                };
                let is_other = |npc: &&Npc| who.is_none_or(|who| !who.fits(game, npc));
                let people = everybody.iter().copied();
                let people: Vec<_> = people.filter(|npc| rule.is_for(game, npc)).collect();
                let others = match people.iter().filter(|npc| is_other(npc)).count() {
                    0 => continue,
                    all if all == people.len() => "they are not".into(),
                    1 => "1 of these people is not".into(),
                    some => format!("{} of these people are not", with_commas(some)),
                };
                let rule = &rule.name;
                lines.push(format!("{rule}: \"{name}\" is made for {of}, and {others}"));
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::tags::Tag;

    const KINDS: [&str; 6] = ["Slim", "Slim", "Curvy", "Curvy/Very", "Curvy/Very", "Other"];

    fn split(of: &str, numbers: &[(&str, u8)]) -> Vec<Share> {
        let names = ["0", "1", "2", "3", "4", "5"];
        let numbers = numbers
            .iter()
            .map(|(kind, number)| (kind.to_string(), *number));
        let kinds = names.iter().zip(KINDS);
        let split = Split {
            numbers: numbers.collect(),
            kinds: kinds
                .map(|(name, kind)| (name.to_string(), kind.to_string()))
                .collect(),
            of: of.into(),
            work: None,
        };
        let all: Vec<_> = (0..6).filter(|at| KINDS[*at].starts_with(of)).collect();
        split.shares(&all, |at| names[at])
    }

    #[test]
    fn nobody_goes_without_a_shape_by_a_ready_start() {
        let numbers = |start: Start, kinds: &[&str]| -> Vec<(String, u8)> {
            start.numbers(kinds.iter().copied()).into_iter().collect()
        };
        let is = |all: Vec<(String, u8)>, expected: &[(&str, u8)]| {
            let all: Vec<_> = all.iter().map(|(kind, n)| (&**kind, *n)).collect();
            assert_eq!(all, expected);
        };
        // The same as in the test of the window, `looktypes.test.ts`.
        let natural = [("athletic", 20), ("curvy", 10), ("heavy", 5), ("slim", 20)];
        is(
            numbers(Start::Natural, &["average", "slim/petite"]),
            &natural,
        );
        let bold = [("athletic", 30), ("curvy", 35), ("heavy", 10), ("slim", 10)];
        is(numbers(Start::Bold, &["other"]), &bold);
        let kinds = ["slim", "curvy/very-curvy", "heavy"];
        is(
            numbers(Start::Natural, &kinds),
            &[("curvy", 29), ("heavy", 14)],
        );
        is(
            numbers(Start::Natural, &["slim", "athletic"]),
            &[("athletic", 50)],
        );
        is(numbers(Start::Bold, &["heavy"]), &[]);
        is(numbers(Start::Bold, &[]), &[]);
    }

    #[test]
    fn each_kind_gets_its_number_and_the_rest_is_for_the_others() {
        // As before there were numbers.
        assert_eq!(split("", &[]), [(10_000, vec![0, 1, 2, 3, 4, 5])]);
        assert_eq!(
            split("", &[("Gone", 40)]),
            [(10_000, vec![0, 1, 2, 3, 4, 5])]
        );
        assert_eq!(
            split("", &[("Slim", 40)]),
            [(4000, vec![0, 1]), (6000, vec![2, 3, 4, 5])]
        );
        assert_eq!(split("", &[("Slim", 0)]), [(10_000, vec![2, 3, 4, 5])]);
        // A smaller kind takes its part of the larger one.
        let both = split("", &[("Curvy", 50), ("Curvy/Very", 10)]);
        assert_eq!(
            both,
            [(1000, vec![3, 4]), (4000, vec![2]), (5000, vec![0, 1, 5])]
        );
        // Of what has no number, 3 of 6 are curvy.
        let one = split("", &[("Curvy/Very", 10)]);
        assert_eq!(
            one,
            [(1000, vec![3, 4]), (4000, vec![2]), (5000, vec![0, 1, 5])]
        );
        // Whoever is left keeps what they have.
        let all = [("Slim", 20), ("Curvy", 30), ("Other", 0)];
        assert_eq!(
            split("", &all),
            [(3000, vec![2, 3, 4]), (2000, vec![0, 1]), (5000, vec![])]
        );
        // More than everybody is not possible.
        let much = [("Slim", 100), ("Curvy", 100)];
        assert_eq!(
            split("", &much),
            [(5000, vec![2, 3, 4]), (5000, vec![0, 1])]
        );
        assert_eq!(
            split("", &[("Slim", 0), ("Curvy", 0), ("Other", 0)]),
            [(10_000, vec![])]
        );
    }

    #[test]
    fn of_one_kind_the_numbers_are_of_everybody_too() {
        assert_eq!(split("Curvy", &[("Curvy", 30)]), [(3000, vec![2, 3, 4])]);
        let some = split("Curvy", &[("Curvy", 30), ("Curvy/Very", 10)]);
        assert_eq!(some, [(1000, vec![3, 4]), (2000, vec![2])]);
        assert_eq!(
            split("Curvy/Very", &[("Curvy/Very", 7)]),
            [(700, vec![3, 4])]
        );
        // If all are of smaller ones, those are for as many as the larger one says.
        let split = Split {
            numbers: [("Curvy".into(), 30), ("Curvy/Very".into(), 10)].into(),
            kinds: [("0".into(), "Curvy/Very".into())].into(),
            of: "Curvy".into(),
            work: None,
        };
        assert_eq!(split.shares(&[0], |_| "0"), [(3000, vec![0])]);
    }

    #[test]
    fn work_moves_the_shares_and_not_who_gets_a_look() {
        let kinds = ["slim", "average", "athletic", "athletic/toned", "heavy"];
        let names = ["0", "1", "2", "3", "4"];
        let split = |numbers: &[(&str, u8)], work| {
            let numbers = numbers
                .iter()
                .map(|(kind, number)| (kind.to_string(), *number));
            Split {
                numbers: numbers.collect(),
                kinds: names
                    .map(String::from)
                    .into_iter()
                    .zip(kinds.map(String::from))
                    .collect(),
                work,
                ..Split::default()
            }
        };
        let shares = |numbers: &[(&str, u8)], work| {
            split(numbers, work).shares(&[0, 1, 2, 3, 4], |at| names[at])
        };
        let strong = WORK.iter().find(|work| work.tags.contains(&"fighters"));
        let strong = strong.map(|work| (work, "for their work"));
        let more = |names: &[&str]| split(&[], strong).more(names);
        assert_eq!(
            [more(&["0"]), more(&["0", "3"])],
            [None, Some("athletic for their work".into())]
        );
        // Without numbers all are in one share, and 2 of 5 are athletic.
        let all = shares(&[], strong);
        let expected = [
            (7058, vec![2, 3]),
            (1176, vec![1]),
            (1176, vec![0]),
            (588, vec![4]),
        ];
        assert_eq!(all, expected);
        // What nobody shall have stays so, and whoever keeps the old one does too.
        let some = [
            ("slim", 20),
            ("average", 0),
            ("athletic", 20),
            ("heavy", 20),
        ];
        let all = shares(&some, strong);
        let of = |at: usize| -> u32 {
            let mine = all.iter().filter(|(_, all)| all.contains(&at));
            mine.map(|(share, _)| share).sum()
        };
        assert_eq!([0, 1, 2, 4].map(of), [1333, 0, 4000, 666]);
        assert_eq!(all.last(), Some(&(4000, vec![])));
        assert_eq!(
            shares(
                &[("slim", 0), ("average", 0), ("athletic", 0), ("heavy", 0)],
                strong
            ),
            [(10_000, vec![])]
        );
    }

    #[test]
    fn work_is_about_tags_that_there_are() {
        let mut seen = HashSet::new();
        for work in &WORK {
            for tag in work.tags {
                assert!(shared::tags::is_one(tag) && seen.insert(tag), "{tag}");
            }
            let shapes = &crate::kinds::all()[0];
            for kind in work.more.iter().chain(work.less) {
                assert!(shapes.iter().any(|known| known == kind), "{kind}");
            }
        }
    }

    fn tags(work: &[&'static str], standing: &'static str, fights: Option<&'static str>) -> Tags {
        let tag = |id| Tag {
            id,
            why: String::new(),
        };
        Tags {
            work: work.iter().map(|id| tag(*id)).collect(),
            being: None,
            role: Vec::new(),
            place: Vec::new(),
            standing: tag(standing),
            origin: None,
            fights: fights.map(tag),
            old: None,
        }
    }

    #[test]
    fn heavy_armor_counts_before_work_and_that_before_how_somebody_lives() {
        let of = |work: &[&'static str], standing, fights| {
            let found = work_of(&tags(work, standing, fights));
            found.map(|(at, why)| (WORK[at].more.concat(), why))
        };
        let [by_work, fights, lives] =
            ["for their work", "for how they fight", "for how they live"];
        let [strong, lean, learned, rich] = [
            "athletic",
            "slimathletic",
            "slimaverage",
            "averagecurvyheavy",
        ];
        let outdoors = "averageathletic";
        for (work, standing, how, expected) in [
            // Both are in a group of another kind too.
            (&["lumberjack"][..], "common", None, Some((strong, by_work))),
            (&["hunter"], "common", None, Some((lean, by_work))),
            (&["bandit"], "common", None, Some((outdoors, by_work))),
            (&["guard"], "common", None, Some((strong, by_work))),
            (
                &["smith"],
                "common",
                Some("peaceful"),
                Some((strong, by_work)),
            ),
            (&["noble"], "rich", Some("peaceful"), Some((rich, by_work))),
            (&["noble"], "rich", Some("heavy"), Some((strong, fights))),
            (
                &["scholar", "smith"],
                "common",
                None,
                Some((learned, by_work)),
            ),
            (&["bard"], "rich", Some("peaceful"), Some((rich, lives))),
            (&[], "common", Some("bow"), Some((lean, fights))),
            (&["bard"], "common", Some("peaceful"), None),
        ] {
            let expected = expected.map(|(more, why)| (more.to_owned(), why));
            assert_eq!(
                of(work, standing, how),
                expected,
                "{work:?} {standing} {how:?}"
            );
        }
    }

    #[test]
    fn war_paint_is_for_fighters_and_dirt_for_those_who_work() {
        for (work, standing, fights, [worn, fighter]) in [
            (&["bandit"][..], "common", Some("light"), [true, true]),
            (&["miner"], "common", Some("peaceful"), [true, false]),
            (&["beggar"], "poor", None, [true, false]),
            (&["bard"], "common", Some("peaceful"), [false, false]),
            (&["bard"], "common", Some("light"), [false, false]),
            (&[], "common", Some("light"), [true, true]),
            (&[], "common", None, [false, false]),
            (&["soldier"], "rich", Some("heavy"), [false, false]),
            (&["jarl"], "ruler", Some("heavy"), [false, false]),
            (&["priest", "guard"], "common", None, [false, false]),
        ] {
            let tags = tags(work, standing, fights);
            let is = [Suits::Worn, Suits::Fighters].map(|suits| suits.is_for(&tags));
            assert_eq!(is, [worn, fighter], "{work:?} {standing} {fights:?}");
            assert!(Suits::Everybody.is_for(&tags));
            assert_eq!(Suits::Weathered.is_for(&tags), worn);
        }
        for (work, expected) in [("bard", [true, false]), ("jarl", [false, false])] {
            let mut tags = tags(&[work], "common", None);
            tags.place.push(Tag {
                id: "cold",
                why: String::new(),
            });
            let is = [Suits::Weathered, Suits::Worn].map(|suits| suits.is_for(&tags));
            assert_eq!(is, expected, "{work} in the snow");
        }
        let of = |name: &str, kind: &[&'static str], is_skin| {
            let about = About {
                kind: kind.to_vec(),
                ..About::default()
            };
            let item = Item {
                by_chance: true,
                name: name.into(),
                sexes: Vec::new(),
                about,
            };
            Suits::of(&item, is_skin)
        };
        assert_eq!(of("Woad", &["war-paint", "face"], false), Suits::Fighters);
        assert_eq!(
            of("Knot", &["tattoos", "back", "nordic"], false),
            Suits::Fighters
        );
        assert_eq!(
            of("Rose", &["tattoos", "back", "plants"], false),
            Suits::Everybody
        );
        assert_eq!(of("Old Scar", &["scars", "face"], false), Suits::Worn);
        assert_eq!(of("Freckles", &["scars", "face"], false), Suits::Everybody);
        assert_eq!(of("Weathered", &["medium"], true), Suits::Weathered);
        assert_eq!(of("Weathered and dirty", &["medium"], true), Suits::Worn);
        assert_eq!(of("Fair", &["light"], true), Suits::Everybody);
    }
}
