//! Warm clothes for people who live in the snow, where the tool chooses and has enough of them.
use crate::combine::is_ours;
use crate::kinds::{bodies, words};
use crate::person::Person;
use crate::rules::Found;
use atrium_plugins::{Armor, Game, Id};
use std::collections::{HashMap, HashSet};

/// The factions of the towns and holds in the snow.
const HOMES: [&str; 10] = [
    "CollegeofWinterholdFaction",
    "CrimeFactionEastmarch",
    "CrimeFactionPale",
    "CrimeFactionWinterhold",
    "DLC2SkaalVillageCitizenFaction",
    "GuardFactionDawnstar",
    "GuardFactionWindhelm",
    "TownDawnstarFaction",
    "TownWindhelmFaction",
    "TownWinterholdFaction",
];
/// Every game has these two since its Survival Mode, and many mods use them.
const WARM: &str = "Survival_ArmorWarm";
const COLD: &str = "Survival_ArmorCold";
/// Of clothes without them.
const WORDS: [&str; 14] = [
    "cloak", "coat", "fur", "furs", "overcoat", "padded", "parka", "quilted", "scarf", "skaal",
    "warm", "winter", "wool", "woolen",
];
/// With fewer than this, a whole town would look the same.
const ENOUGH: usize = 4;

#[derive(Default)]
pub struct Warm {
    homes: Vec<Id>,
    /// By keywords.
    says: HashMap<Id, bool>,
    /// The uniforms that are mostly worn in the snow, by the rule and what `chooses_for` says.
    uniforms: HashSet<(usize, String)>,
}

impl Warm {
    /// `shared` is everybody with a uniform.
    pub fn new<'a>(
        game: &'a Game,
        shared: impl Iterator<Item = ((usize, String), &'a Person<'a>)>,
    ) -> Self {
        let is_home = |name: &str| HOMES.iter().any(|home| home.eq_ignore_ascii_case(name));
        let homes = game.factions().filter(|one| is_home(&one.editor_id));
        let says = game.keywords().filter_map(|word| {
            let is = |name: &str| word.editor_id.eq_ignore_ascii_case(name);
            (is(WARM) || is(COLD)).then_some((word.id, is(WARM)))
        });
        let mut warm = Self {
            homes: homes.map(|one| one.id).collect(),
            says: says.collect(),
            uniforms: HashSet::new(),
        };
        let mut counts: HashMap<_, [usize; 2]> = HashMap::new();
        for (uniform, person) in shared {
            counts.entry(uniform).or_default()[usize::from(warm.is_home_of(person))] += 1;
        }
        let uniforms = counts.into_iter().filter(|(_, [not, there])| there > not);
        warm.uniforms = uniforms.map(|(uniform, _)| uniform).collect();
        warm
    }

    fn is_home_of(&self, person: &Person) -> bool {
        let mut homes = self.homes.iter();
        homes.any(|home| person.has(*home, Some(false)) == Some(true))
    }

    /// If this person should rather have something warm from this rule.
    pub fn is_for(&self, game: &Game, (number, rule): (usize, &Found), person: &Person) -> bool {
        rule.rule.by_kind
            && match rule.rule.uniform {
                true => {
                    let uniform = (number, rule.chooses_for(game, person));
                    self.uniforms.contains(&uniform)
                }
                false => self.is_home_of(person),
            }
    }

    /// 2 is warm, 0 is cold, and 1 is all that nothing says it of.
    fn warmth(&self, armor: &Armor) -> usize {
        let mut says = armor.keywords.iter().filter_map(|id| self.says.get(id));
        if let Some(is_warm) = says.next() {
            return if *is_warm { 2 } else { 0 };
        }
        let words = words(&format!("{} {}", armor.editor_id, armor.name));
        1 + usize::from(words.iter().any(|word| WORDS.contains(&&**word)))
    }

    /// The warm ones of these outfits and pieces. If there are not enough of them, all but the cold
    /// ones, or else all.
    pub fn choose(&self, game: &Game, rule: &Found, things: Vec<Id>) -> Vec<Id> {
        let warmth = |id: &Id| {
            let on_body = match game.outfit(*id) {
                Some(outfit) => bodies(game, outfit),
                None => game.armor(*id).into_iter().collect(),
            };
            let warmth = on_body.iter().map(|armor| self.warmth(armor));
            warmth.min().unwrap_or(1)
        };
        for least in [2, 1] {
            let these = things.iter().copied();
            let these: Vec<_> = these.filter(|id| warmth(id) >= least).collect();
            // Each person has other outfits of ours, and they were chosen in this way already.
            let enough = match rule.rule.uniform || these.iter().any(|id| is_ours(game, *id)) {
                true => 1,
                false => ENOUGH,
            };
            if these.len() >= enough {
                return these;
            }
        }
        things
    }
}
