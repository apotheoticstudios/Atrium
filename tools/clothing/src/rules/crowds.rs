//! Different outfits for those who come in crowds, such as bandits. SPID decides who gets which, by
//! the text of the line, the player and the person. So a line that changes gives everybody in it
//! something else, and one that stays as it is changes nobody.
use super::{Chosen, NAMES, Planner, by_chance, chance_id};
use super::{has_a_hole, is_bare, looks, suits_person};
use crate::combine::is_ours;
use crate::fit::Fit;
use crate::leaders;
use crate::person::{Fits, Person};
use crate::spid::{Share, What};
use crate::suits;
use atrium_plugins::Id;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// How many other outfits each of them can have. With the chance of a `Share`, more than half of those
/// who are made from one NPC look different, and all others have what was chosen for that NPC.
const SPREAD: usize = 6;
/// SPID looks at all of these lines, and writes each into its log, for everybody whom the game
/// loads.
const MOST: usize = 60;
/// How many outfits of a rule are looked at.
const OUTFITS: usize = 100;

/// Those of one rule.
struct Crowd {
    /// The lines stand in the file that comes before those of others.
    first: bool,
    outfits: Vec<Outfit>,
}

struct Outfit {
    thing: Id,
    /// Who can have it.
    may: BTreeMap<Id, Chosen>,
    /// Those of them who do not have it anyway.
    new: BTreeSet<Id>,
    /// Who would also be reached by a line for one of these, and must not be.
    not: HashMap<Id, Vec<Id>>,
}

/// The lines so far, and what they mean for each person.
#[derive(Default)]
struct Dealt {
    shares: Vec<Share>,
    has: HashMap<Id, HashSet<Id>>,
}

impl Dealt {
    fn push(&mut self, share: Share) {
        for id in &share.npcs {
            self.has.entry(*id).or_default().insert(share.thing);
        }
        self.shares.push(share);
    }

    /// How many outfits this one could still have.
    fn lacks(&self, id: &Id) -> usize {
        SPREAD.saturating_sub(self.has.get(id).map_or(0, HashSet::len))
    }

    /// Who could still have this one.
    fn open<'a>(&'a self, outfit: &'a Outfit) -> impl Iterator<Item = &'a Id> {
        outfit.new.iter().filter(|id| {
            let has = self.has.get(id);
            self.lacks(id) > 0 && !has.is_some_and(|has| has.contains(&outfit.thing))
        })
    }
}

impl Planner<'_> {
    /// Gives other outfits of the same rule to some of those who come in crowds. SPID decides who
    /// that is, always the same ones in a save. The lines for it stand before the others.
    pub(super) fn spread(&mut self, rules: &[usize], chosen: &BTreeMap<Id, Chosen>) {
        let crowds = self.crowds(rules, chosen);
        let kept = self
            .shares
            .iter()
            .filter(|share| self.holds(&crowds, share));
        let kept: Vec<_> = kept.take(MOST).cloned().collect();
        let anew = self.deal(&crowds, Vec::new());
        let kept = self.deal(&crowds, kept);
        let served = |shares: &[Share]| shares.iter().map(|share| share.npcs.len()).sum::<usize>();
        // Far more people than before, or mostly other clothes. Then it is a new start anyway.
        let shares = match served(&kept) * 3 < served(&anew) * 2 {
            true => anew,
            false => kept,
        };
        let mut texts = [String::new(), String::new()];
        for share in &shares {
            let text = &mut texts[usize::from(!share.first)];
            *text += &share.line(self.game);
            if is_ours(self.game, share.thing) {
                self.used.insert(share.thing);
            }
            for id in self.reached(&crowds, share) {
                let or = &mut self.worn.entry(id).or_default().or;
                if chosen[&id].thing != share.thing && !or.contains(&share.thing) {
                    or.push(share.thing);
                }
            }
        }
        let [first, last] = texts;
        self.plan.first.insert_str(0, &first);
        self.plan.last.insert_str(0, &last);
    }

    /// All in a line, and those who are made from them.
    fn reached(&self, crowds: &[Crowd], share: &Share) -> BTreeSet<Id> {
        let has = |outfit: &&Outfit| {
            outfit.thing == share.thing && outfit.may.contains_key(&share.npcs[0])
        };
        let outfit = crowds.iter().flat_map(|crowd| &crowd.outfits).find(has);
        let may = |id: &Id| outfit.is_some_and(|outfit| outfit.may.contains_key(id));
        let made = share.npcs.iter().flat_map(|from| {
            let users = self.users.of(*from);
            users.filter(|id| {
                self.adults
                    .get(id)
                    .is_some_and(|npc| npc.template == Some(*from))
            })
        });
        let made = made.filter(|id| may(id) && !share.not.contains(id));
        share.npcs.iter().copied().chain(made).collect()
    }

    /// Whom SPID also sees in this one.
    fn seen_in(&self, id: Id) -> impl Iterator<Item = Id> {
        let from = self.adults.get(&id).and_then(|npc| npc.template);
        self.picks(id).iter().map(|pick| pick.id).chain(from)
    }

    fn crowds(&self, rules: &[usize], chosen: &BTreeMap<Id, Chosen>) -> Vec<Crowd> {
        let mut crowds: BTreeMap<(usize, bool), Vec<(&Person, Chosen)>> = BTreeMap::new();
        for person in self.npcs.iter().map(|somebody| &somebody.person) {
            let choice = chosen.get(&person.npc.id);
            let choice = choice.filter(|choice| !self.rules[choice.rule].rule.uniform);
            if let Some(choice) = choice.filter(|_| person.is_unique() == Some(false)) {
                crowds
                    .entry((choice.rule, choice.first))
                    .or_default()
                    .push((person, *choice));
            }
        }
        let mut crowds: Vec<_> = crowds.into_iter().collect();
        // A large one could take all lines.
        crowds.sort_by_key(|(_, crowd)| crowd.len());
        let crowds = crowds.iter();
        crowds
            .map(|((number, _), crowd)| self.crowd(rules, *number, crowd))
            .collect()
    }

    fn crowd(&self, rules: &[usize], number: usize, crowd: &[(&Person, Chosen)]) -> Crowd {
        let (game, rule) = (self.game, &self.rules[number]);
        // Of those that we made, only whole ones, and not with what somebody had on before.
        let ours = |id| game.outfit(id).filter(|_| is_ours(game, id));
        let under = rule.under(game).iter();
        let under = under.filter_map(|id| Some(&game.outfit(*id)?.items));
        let under: HashSet<_> = under.flatten().copied().collect();
        let is_whole = |id: &Id| {
            ours(*id).is_none_or(|outfit| {
                let mut items = outfit.items.iter();
                !is_bare(game, outfit)
                    && items.all(|id| rule.combine.contains(id) || under.contains(id))
            })
        };
        let own = crowd.iter().map(|(_, own)| own.thing).filter(is_whole);
        let plain = rule.things(What::Outfit).iter().copied();
        let things: BTreeSet<_> = own.chain(plain.filter(|_| under.is_empty())).collect();
        let look = |id| by_chance(&rule.rule.name, &chance_id(game, id));
        let mut things: Vec<_> = things.into_iter().map(|id| (look(id), id)).collect();
        things.sort();
        // First one of each mod, or one with many outfits would win nearly always.
        let mut of_mod: HashMap<&str, usize> = HashMap::new();
        let mut turn = |id: Id| {
            let turn = of_mod
                .entry(game.home(id).map_or("", |home| &home.name))
                .or_default();
            *turn += 1;
            *turn
        };
        let things = things.into_iter().map(|(look, id)| (turn(id), look, id));
        let mut things: Vec<_> = things.collect();
        things.sort();
        let has_line: HashSet<_> = self.shares.iter().map(|share| share.thing).collect();

        // Thousands of people are alike in what they can wear.
        let mut known: HashMap<(Vec<Id>, Fits, Id), Option<Fit>> = HashMap::new();
        let rank = |person: &Person, thing: Id| {
            let about = (game, rule.rule, rule.kinds);
            suits::rank(about, rule.suits(game, person), thing)
        };
        let mut suits = |person: &Person, thing: Id| {
            let races = person.races(game).iter().map(|race| race.id).collect();
            let known = known.entry((races, person.is_female(), thing));
            *known.or_insert_with(|| {
                let (is_man, races) = (person.is_female() != Some(true), person.races(game));
                let hole = |id: &Id| races.iter().any(|race| has_a_hole(game, race, *id));
                let suits = suits_person(game, rule, person, thing)
                    && !(is_man && ours(thing).is_some_and(|ours| ours.items.iter().any(hole)));
                suits.then(|| rule.fit(game, looks(game, person), thing))
            })
        };
        // Another one for a leader is as good as the first.
        let mut leaders: HashSet<Id> = HashSet::new();
        let mut best: HashSet<Id> = HashSet::new();
        for (person, own) in crowd
            .iter()
            .filter(|(one, _)| leaders::is_one(game, rule, one))
        {
            leaders.insert(person.npc.id);
            best.insert(own.thing);
        }
        let mut outfits = Vec::new();
        for (at, (.., thing)) in things.into_iter().enumerate() {
            if at >= OUTFITS && !has_line.contains(&thing) {
                continue;
            }
            let has_it = rule.has_over(game, thing);
            let may = crowd.iter().filter(|(person, own)| {
                // Older versions of SPID left people naked who wear it anyway.
                let is_new = person.wears(thing) == Some(false);
                // Whoever has a cloak keeps one.
                let is_new = is_new && (has_it || !rule.has_over(game, own.thing));
                let is_new = is_new && (best.contains(&thing) || !leaders.contains(&person.npc.id));
                // `None` is less than all others.
                let is_new = is_new && rank(person, thing) <= rank(person, own.thing);
                let fits = is_new.then(|| suits(person, thing)).flatten();
                fits.is_some_and(|fits| suits(person, own.thing).is_none_or(|own| fits <= own))
            });
            let may = may.map(|(person, own)| (person.npc.id, Chosen { thing, ..*own }));
            let mut may: BTreeMap<_, _> = may.collect();
            let mut not = HashMap::new();
            for (id, choice) in &may {
                let those = self.others_of(What::Outfit, rules, *id, choice, &may);
                // One of them can also be seen in this one, and then no line can have both.
                let is_clear = self.seen_in(*id).all(|seen| !those.contains(&seen));
                if is_clear && self.unreadable(&those, *id, thing).is_none() {
                    not.insert(*id, those);
                }
            }
            may.retain(|id, _| not.contains_key(id));
            let own = crowd.iter().filter(|(_, own)| own.thing == thing);
            let own: HashSet<_> = own.map(|(person, _)| person.npc.id).collect();
            let new = may.keys().filter(|id| !own.contains(id)).copied();
            outfits.push(Outfit {
                thing,
                new: new.collect(),
                may,
                not,
            });
        }
        Crowd {
            first: crowd.iter().any(|(_, own)| own.first),
            outfits,
        }
    }

    /// If all in this line can still have what it gives, and nobody else gets it.
    fn holds(&self, crowds: &[Crowd], share: &Share) -> bool {
        let is_for = |outfit: &Outfit| {
            let mut npcs = share.npcs.iter();
            outfit.thing == share.thing
                && npcs.all(|id| {
                    let not = outfit.not.get(id).into_iter().flatten();
                    outfit.may.contains_key(id)
                        && not.into_iter().all(|id| share.not.contains(id))
                        && self.seen_in(*id).all(|id| !share.not.contains(&id))
                })
        };
        let mut crowds = crowds.iter().filter(|crowd| crowd.first == share.first);
        share.followers == self.followers
            && !share.npcs.is_empty()
            && crowds.any(|crowd| crowd.outfits.iter().any(is_for))
    }

    /// Adds lines to these, as long as there is room. It adds nothing to its own result.
    fn deal(&self, crowds: &[Crowd], kept: Vec<Share>) -> Vec<Share> {
        let is_new = kept.is_empty();
        let mut dealt = Dealt::default();
        kept.into_iter().for_each(|share| dealt.push(share));
        for _ in 0..if is_new { SPREAD } else { 0 } {
            for crowd in crowds {
                self.add(&mut dealt, crowd, |_| true);
            }
        }
        // Those who are new, and those whose outfits are gone. One line that is gone is no reason
        // for another one.
        let all = crowds.iter().flat_map(|crowd| &crowd.outfits);
        let few = all.flat_map(|outfit| outfit.new.iter().copied());
        let few: HashSet<_> = few.filter(|id| dealt.lacks(id) > SPREAD / 2).collect();
        let mut more = true;
        while more {
            let add = |crowd| self.add(&mut dealt, crowd, |id| few.contains(*id));
            more = crowds.iter().map(add).fold(false, |more, one| more | one);
        }
        dealt.shares
    }

    /// Lines with the outfit that is the best for the most of those who are asked for.
    fn add(&self, dealt: &mut Dealt, crowd: &Crowd, is_one: impl Fn(&&Id) -> bool) -> bool {
        if dealt.shares.len() >= MOST {
            return false;
        }
        // The first of those that are as good.
        let score = |outfit: &&Outfit| {
            let open = dealt.open(outfit).filter(&is_one);
            open.map(|id| dealt.lacks(id)).sum::<usize>()
        };
        let Some(outfit) = crowd.outfits.iter().rev().max_by_key(score) else {
            return false;
        };
        let mut open: Vec<_> = dealt.open(outfit).filter(&is_one).copied().collect();
        let mut more = false;
        for _ in 0..open.len().div_ceil(NAMES).min(MOST - dealt.shares.len()) {
            let share = self.share(crowd, outfit, &open);
            open.retain(|id| !share.npcs.contains(id));
            dealt.push(share);
            more = true;
        }
        more
    }

    /// One line for as many of these as it can have. The first one is always in it.
    fn share(&self, crowd: &Crowd, outfit: &Outfit, open: &[Id]) -> Share {
        let (mut npcs, mut not, mut seen) = (Vec::new(), BTreeSet::new(), HashSet::new());
        for id in open {
            let theirs = &outfit.not[id];
            // SPID also sees whom they are made from.
            if npcs.len() < NAMES
                && self.seen_in(*id).all(|id| !not.contains(&id))
                && theirs.iter().all(|id| !seen.contains(id))
            {
                npcs.push(*id);
                not.extend(theirs.iter().copied());
                seen.extend(self.seen_in(*id));
            }
        }
        Share {
            first: crowd.first,
            thing: outfit.thing,
            npcs,
            not: not.into_iter().collect(),
            followers: self.followers,
        }
    }
}
