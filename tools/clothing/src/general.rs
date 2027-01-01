//! How many of all women and men wear which type of clothes, for those whom no rule is about.
use crate::everyone::{Auto, Seen, Survey, bodies, for_owner};
use crate::groups::is_town;
use crate::kinds::{For, Kind, Kinds, Main, is_creature};
use crate::person::{Fits, same, several_records};
use crate::rules::{
    self, Groups, People, Rule, Sex, Who, by_chance, first_record, is_placeholder, wearable,
};
use crate::suits::{self, NOTHING, Rank, Suits};
use crate::tags::Tags;
use crate::types::CLOTHES;
use atrium_plugins::{Game, Id};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// The name of all rules that this makes.
pub const NAME: &str = "General";

/// What the user chose with the sliders: how many of 100, by types.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct General {
    pub women: BTreeMap<Kind, u8>,
    pub men: BTreeMap<Kind, u8>,
    /// All others get new clothes of the type that they wear now.
    pub others: bool,
    /// Groups that keep their clothes, whatever the sliders say.
    pub keeps: Vec<String>,
}

impl General {
    /// What is wrong with it.
    pub fn fault(&self) -> Option<String> {
        [("women", &self.women), ("men", &self.men)]
            .into_iter()
            .find_map(|(who, shares)| {
                let for_body = shares.iter().filter(|(kind, _)| kind.is_for_body());
                let all: u32 = for_body.map(|(_, share)| u32::from(*share)).sum();
                let is_too_much = all > 100 || shares.values().any(|share| *share > 100);
                is_too_much.then(|| format!("The types of clothes for {who} are more than 100%."))
            })
    }
}

/// How many people a slider is about, and how many wear each type because of it.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Share {
    /// Those whose clothes can change.
    pub people: usize,
    /// All of them, who can have a hat.
    pub all: usize,
    pub types: BTreeMap<Kind, usize>,
    /// Those with new clothes of the type that they wore before.
    pub others: usize,
    /// What all of `people` have on in the end, whoever decided it.
    pub wear: BTreeMap<Kind, usize>,
    /// How many people of a race can wear nothing that the mods have for the body.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub nothing: BTreeMap<String, usize>,
    /// How many keep a type of clothes because the mods have none of it for them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub lacks: BTreeMap<Kind, usize>,
    /// The types that fewer people get than the user wants.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub short: BTreeMap<Kind, Short>,
}

/// Those for whom the mods have none of a type.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Short {
    /// What they do, like `farmers`, and how many of them there are.
    pub who: BTreeMap<String, usize>,
    /// What they wear, which says what is missing.
    pub now: BTreeMap<Kind, usize>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Shares {
    pub women: Share,
    pub men: Share,
}

impl Shares {
    pub fn of(&mut self, female: bool) -> &mut Share {
        match female {
            true => &mut self.women,
            false => &mut self.men,
        }
    }
}

pub struct Everybody<'a> {
    pub game: &'a Game,
    pub kinds: &'a Kinds,
    pub survey: &'a Survey<'a>,
    /// The mods that this can use.
    pub free: &'a [String],
    /// The files of the game itself.
    pub own: &'a [String],
    /// Whom they have special clothes for.
    pub special: &'a [For],
    pub people: &'a People,
    pub keeps: &'a [String],
    /// Those who live in one of the towns in `keeps`.
    pub at_home: &'a [String],
}

pub struct More {
    pub rules: Vec<Rule>,
    pub shares: Shares,
    /// Why somebody keeps their clothes.
    pub kept: HashMap<Id, &'static str>,
    /// Whom the shares are about: women or men, and the same ID for all records of one person.
    pub crowd: HashMap<Id, (bool, Id)>,
}

/// People who get the same.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Same {
    /// The type of the slider.
    kind: Kind,
    /// What they wear now, if that matters.
    now: Option<Main>,
    /// Whom the clothes are made for.
    owner: Option<For>,
    /// No mod has any, so these are clothes of the game itself.
    of_game: bool,
}

/// Somebody whom a slider can be about.
struct One<'a> {
    seen: &'a Seen<'a>,
    /// The same for all records of one person, who gets the same type in each.
    whose: Id,
    id: String,
    now: Main,
    /// The type of that outfit.
    wears: Option<Kind>,
    tags: Arc<Tags>,
    suits: Suits,
    /// Those of the special clothes that are for this one.
    owners: Vec<For>,
    /// Only something as special may take the place of what they wear.
    is_special: bool,
}

impl Everybody<'_> {
    /// The rules of the user come first, and then what is made for somebody.
    pub fn rules(&self, general: &General, before: &[Rule]) -> More {
        let game = self.game;
        let mut rules: Vec<_> = self
            .special
            .iter()
            .filter_map(|o| self.made_for(*o))
            .collect();
        let adults = game.adults().map(|npc| (npc.id, npc)).collect();
        let mut silent = Vec::new();
        let found = before.iter().chain(&rules);
        let found = found.map(|rule| rules::find(game, &adults, rule, self.kinds, &mut silent));
        let found: Vec<_> = found.filter(|rule| rule.gives_outfits()).collect();
        let never: HashSet<_> = self
            .people
            .never
            .iter()
            .filter_map(|n| game.find(n))
            .collect();
        let groups = Groups::new(game);
        let people = self.survey.people.iter().map(|seen| seen.person.npc);
        let records = several_records(game, people);

        let mut met = HashSet::new();
        let (mut kept, mut shares) = (HashMap::new(), Shares::default());
        let mut all: [Vec<One>; 2] = Default::default();
        for seen in &self.survey.people {
            let (person, id) = (&seen.person, seen.person.npc.id);
            let Some(female) = person.is_female() else {
                continue;
            };
            let follows = person.can_follow() != Some(false) && !self.people.followers;
            if follows || never.contains(&id) || is_placeholder(game, person.npc) {
                continue;
            }
            let group = groups.first(person);
            let mut names = group.into_iter().chain(groups.town(person));
            if names.any(|name| self.keeps.iter().any(|one| same(one, name))) {
                continue;
            }
            let has_rule = || found.iter().any(|rule| rule.fits(game, person, id));
            if is_creature(game, person) {
                if !has_rule() {
                    kept.insert(id, "is not human, and keeps the clothes of their kind");
                }
                continue;
            }
            if self.kinds.about(game, person).0.being.is_some() {
                if !has_rule() {
                    kept.insert(id, "is not like other people, and keeps their clothes");
                }
                continue;
            }
            let whose = first_record(&records, id);
            shares.of(female).all += usize::from(met.insert(whose));
            let outfit = person.outfit();
            let now = outfit.and_then(|outfit| self.kinds.worn(outfit));
            let Some(now) = now.filter(|_| !seen.is_dressed && !has_rule()) else {
                continue;
            };
            let has_uniform = self.kinds.has_uniform(game, person);
            let has_own_look = !has_uniform && self.kinds.has_own_look(game, person);
            let is_special = has_uniform || has_own_look;
            if is_special {
                kept.insert(
                    id,
                    match has_uniform {
                        true => "keeps the clothes of their own group",
                        false => "has special clothes that nobody else wears",
                    },
                );
            }
            // What a whole army wears is not as special as clothes that only one has.
            let owners = self.special.iter().copied();
            let owners = owners.filter(|owner| !has_own_look || matches!(owner, For::One(_)));
            let (tags, suits) = self.kinds.about(game, person);
            all[usize::from(female)].push(One {
                seen,
                whose,
                id: game.text_id(whose),
                now,
                wears: outfit.and_then(|id| self.kinds.kind(id)),
                tags,
                suits,
                owners: owners
                    .filter(|owner| self.kinds.is_for(game, *owner, person))
                    .collect(),
                is_special,
            });
        }
        drop(found);

        let (mut able, mut crowd) = (Able::default(), HashMap::new());
        let mut chosen: BTreeMap<(bool, Same), HashSet<Id>> = BTreeMap::new();
        for (female, own) in [(true, &general.women), (false, &general.men)] {
            let mut kinds: Vec<_> = own.iter().filter(|(_, share)| **share > 0).collect();
            // The closest wishes first, or somebody else has all of those people.
            kinds.sort_by_key(|(kind, _)| (kind.style.is_none(), !kind.skimpy, kind.main));
            let mut open: Vec<&One> = all[usize::from(female)].iter().collect();
            open.retain(|one| {
                let mut kinds = kinds.iter();
                !one.is_special
                    || kinds.any(|(kind, _)| self.what(**kind, one, &mut able).is_some())
            });
            let count = open.iter().map(|one| one.whose).collect::<HashSet<_>>();
            let count = count.len();
            shares.of(female).people = count;
            crowd.extend(
                open.iter()
                    .map(|o| (o.seen.person.npc.id, (female, o.whose))),
            );
            // Whoever can have the clothes of their own work gets no others.
            let work = open
                .iter()
                .map(|one| (one.whose, self.of_work(one, &mut able)));
            let work: HashMap<_, _> = work.filter_map(|(id, same)| Some((id, same?))).collect();
            let can = |kind: Kind, one: &One, able: &mut Able| {
                self.what(kind, one, able).is_some_and(|what| {
                    let style = kind.style.and_then(suits::place_of);
                    !work.contains_key(&one.whose)
                        || what.owner.is_some()
                        || one.suits.rank(style) == Rank::Work
                        || able.rank(self, what, one) == Some(Rank::Work)
                })
            };
            for (kind, share) in kinds.iter().filter(|(kind, _)| kind.is_for_body()) {
                let mut those: Vec<_> = open
                    .iter()
                    .copied()
                    .filter(|one| can(**kind, one, &mut able))
                    .collect();
                those.sort_by_cached_key(|one| {
                    (distance(**kind, one), by_chance(&one.id, &kind.to_string()))
                });
                let wanted = (count * usize::from(**share) + 50) / 100;
                let mut taken = HashSet::new();
                for one in those {
                    if taken.len() < wanted {
                        taken.insert(one.whose);
                    }
                }
                let (those, others): (Vec<_>, Vec<_>) =
                    open.into_iter().partition(|one| taken.contains(&one.whose));
                open = others;
                if taken.len() < wanted {
                    let mut short = Short::default();
                    let mut counted = HashSet::new();
                    for one in &open {
                        let has_one = can(**kind, one, &mut able);
                        if !has_one && counted.insert(one.whose) {
                            let work = one.tags.work.first().and_then(|tag| suits::several(tag.id));
                            let who = work.unwrap_or_else(|| "people without a job".into());
                            *short.who.entry(who).or_default() += 1;
                            *short.now.entry(Kind::of(one.now)).or_default() += 1;
                        }
                    }
                    if !short.who.is_empty() {
                        shares.of(female).short.insert(**kind, short);
                    }
                }
                let (mut new, mut same_as_now) = (HashSet::new(), HashSet::new());
                for one in those {
                    let Some(same) = self.what(**kind, one, &mut able) else {
                        continue;
                    };
                    let id = one.seen.person.npc.id;
                    if same.of_game && one.has(**kind) {
                        kept.insert(id, "wears clothes of this type already");
                        same_as_now.insert(one.whose);
                        continue;
                    }
                    kept.remove(&id);
                    new.insert(one.whose);
                    chosen.entry((female, same)).or_default().insert(id);
                }
                // The others are counted when they get it.
                let count = same_as_now.difference(&new).count();
                shares.of(female).types.insert(**kind, count);
            }
            open.retain(|one| general.others && !one.is_special);
            let (mut bare, mut short) = (HashSet::new(), HashSet::new());
            for one in open {
                let what = self.what(Kind::of(one.now), one, &mut able);
                let is_made = what.is_some_and(|what| what.owner.is_some());
                let work = work.get(&one.whose).filter(|_| !is_made);
                let what = work.copied().or(what);
                // They have clothes of the game on.
                if let Some(what) = what.filter(|what| !what.of_game) {
                    // Without a slider, so its own counter goes up.
                    let same = Same {
                        kind: Kind::default(),
                        now: what.now.or(what.kind.main),
                        ..what
                    };
                    let ids = chosen.entry((female, same)).or_default();
                    ids.insert(one.seen.person.npc.id);
                } else if able.is_able(self, self.new_of(one), one) == Some(false) {
                    kept.insert(one.seen.person.npc.id, NOTHING);
                } else if self.has_nothing(one, &mut able) {
                    kept.insert(one.seen.person.npc.id, "nothing new is made for their race");
                    if bare.insert(one.whose) {
                        let races = one.seen.person.races(game);
                        let race = races.first().map_or("", |race| match &*race.name {
                            "" => &race.editor_id,
                            name => name,
                        });
                        let nothing = &mut shares.of(female).nothing;
                        *nothing.entry(race.into()).or_default() += 1;
                    }
                } else {
                    // `LACKING` in the window.
                    let why = "no mod has new ones of this type";
                    kept.insert(one.seen.person.npc.id, why);
                    if short.insert(one.whose) {
                        let lacks = &mut shares.of(female).lacks;
                        *lacks.entry(Kind::of(one.now)).or_default() += 1;
                    }
                }
            }
        }
        // Whoever gets nothing new needs the own clothes from us, if another mod takes them away.
        let new: HashSet<_> = chosen.values().flatten().copied().collect();
        let mut own: BTreeMap<Id, HashSet<Id>> = BTreeMap::new();
        for one in all.iter().flatten().filter(|one| one.seen.is_stripped) {
            let person = &one.seen.person;
            let outfit = person.outfit().filter(|_| !new.contains(&person.npc.id));
            if let Some(outfit) = outfit {
                kept.remove(&person.npc.id);
                own.entry(outfit).or_default().insert(person.npc.id);
            }
        }
        for (outfit, only) in own {
            let mut rule = self.empty();
            rule.by_kind = false;
            rule.mods.clear();
            rule.outfits = vec![game.text_id(outfit)];
            rule.auto.only = Some(only);
            rules.push(rule);
        }
        for ((female, same), only) in chosen {
            let mut rule = self.rule(same);
            rule.auto.share = Some((female, same.kind));
            rule.auto.only = Some(only);
            rules.push(rule);
        }
        for (female, own) in [(true, &general.women), (false, &general.men)] {
            let on_top = own
                .iter()
                .filter(|(kind, share)| !kind.is_for_body() && **share > 0);
            for (kind, share) in on_top {
                // It stays zero if there is nothing for anybody.
                shares.of(female).types.insert(*kind, 0);
                rules.push(self.on_top(female, *kind, *share));
            }
        }
        More {
            rules,
            shares,
            kept,
            crowd,
        }
    }

    fn made_for(&self, owner: For) -> Option<Rule> {
        let mut rule = self.empty();
        rule.kinds = vec![Kind::default()];
        rule.except.own_look = true;
        for_owner(self.game, &rule, owner, self.kinds)
    }

    fn empty(&self) -> Rule {
        Rule {
            name: NAME.into(),
            who: Who::default(),
            except: Who {
                groups: self.keeps.iter().filter(|n| !is_town(n)).cloned().collect(),
                npcs: self.at_home.to_vec(),
                ..Who::default()
            },
            chance: 100,
            outfits: Vec::new(),
            combine: Vec::new(),
            mods: self.free.to_vec(),
            kinds: Vec::new(),
            by_kind: true,
            sleep_outfits: Vec::new(),
            pieces: Vec::new(),
            over_others: false,
            uniform: false,
            auto: Auto {
                all: self.free.iter().cloned().collect(),
                ..Auto::default()
            },
        }
    }

    /// The rule for all of these.
    fn rule(&self, same: Same) -> Rule {
        let Same { kind, now, .. } = same;
        let mut rule = self.empty();
        if same.of_game {
            rule.mods = self.own.to_vec();
            rule.auto.all = self.own.iter().cloned().collect();
            rule.auto.of_game = true;
        }
        rule.kinds = match (kind.main, now) {
            (None, Some(now)) if kind.skimpy => nearest(now)
                .map(|main| Kind {
                    main: Some(main),
                    ..kind
                })
                .into(),
            (None, Some(now)) => vec![Kind::of(now)],
            _ => vec![kind],
        };
        rule.auto.owner = same.owner;
        // For women or men is not known here.
        rule.auto.share = Some((false, kind));
        rule
    }

    /// What this one would get of a type, if there is anything to wear.
    fn what(&self, kind: Kind, one: &One, able: &mut Able) -> Option<Same> {
        let any = Same {
            kind,
            now: kind.main.is_none().then_some(one.now),
            owner: None,
            of_game: false,
        };
        let own = one.owners.iter().map(|owner| Same {
            owner: Some(*owner),
            ..any
        });
        // Whoever names a style wants it for everybody.
        let own = own.filter(|_| kind.style.is_none() || one.is_special);
        let of_game = Same {
            of_game: true,
            ..any
        };
        let others = [any, of_game].into_iter().filter(|_| !one.is_special);
        let mut all = own.chain(others);
        all.find(|same| able.is_able(self, *same, one) == Some(true))
    }

    /// New clothes of the type that this one wears.
    fn new_of(&self, one: &One) -> Same {
        new(one.now)
    }

    /// The clothes of their work, if a mod has some. Those of the type that they wear now first.
    fn of_work(&self, one: &One, able: &mut Able) -> Option<Same> {
        let mut all = [one.now].into_iter().chain(CLOTHES).map(new);
        all.find(|same| !one.is_special && able.rank(self, *same, one) == Some(Rank::Work))
    }

    /// If the mods have clothes, but none of any type that this one can wear.
    fn has_nothing(&self, one: &One, able: &mut Able) -> bool {
        let all = CLOTHES.map(new);
        !all.iter()
            .any(|same| able.is_able(self, *same, one).is_some())
            && all.iter().any(|same| !able.bodies[same].is_empty())
    }

    /// Something on top of the clothes for some of all women or men.
    fn on_top(&self, female: bool, kind: Kind, share: u8) -> Rule {
        let mut rule = self.empty();
        rule.by_kind = false;
        let stock = |names: &[String]| -> Vec<Id> {
            let stock = names.iter().filter_map(|name| self.kinds.stock(name));
            stock.flat_map(|stock| &stock.parts).copied().collect()
        };
        let own = stock(self.own).into_iter();
        let own = own.filter(|id| self.kinds.is_common(self.game, *id));
        let pieces = stock(self.free).into_iter().chain(own).filter(|id| {
            let tag = self.kinds.tag(*id);
            tag.is_some_and(|tag| {
                let is_one = tag.kind.is_ok_and(|one| kind.takes(one));
                // A part of a set of bikinis is no hat for everybody.
                is_one && !tag.private && (tag.owner.is_none() || kind.style.is_some())
            })
        });
        rule.pieces = pieces.map(|id| self.game.text_id(id)).collect();
        rule.mods.clear();
        rule.who.sex = Some(if female { Sex::Female } else { Sex::Male });
        rule.auto.share = Some((female, kind));
        rule.auto.top = Some(share);
        rule
    }
}

/// What the mods have of a type.
fn new(main: Main) -> Same {
    Same {
        kind: Kind::of(main),
        now: None,
        owner: None,
        of_game: false,
    }
}

impl One<'_> {
    fn has(&self, kind: Kind) -> bool {
        match kind.style {
            None => kind == Kind::of(self.now),
            Some(_) => self.wears.is_some_and(|own| kind.takes(own)),
        }
    }
}

/// Which skimpy clothes are the closest to what somebody wears now.
fn nearest(now: Main) -> [Main; 6] {
    use Main::{Fine, Heavy, Light, Robes, Simple, Strong};
    match now {
        Heavy | Strong => [Heavy, Light, Simple, Fine, Robes, Strong],
        Robes => [Robes, Fine, Simple, Light, Heavy, Strong],
        Fine => [Fine, Simple, Robes, Light, Heavy, Strong],
        Simple => [Simple, Fine, Robes, Light, Heavy, Strong],
        _ => [Light, Heavy, Simple, Fine, Robes, Strong],
    }
}

/// How far a type is from what somebody wears now. Warriors are the first to get new armor, and
/// those who are well off fine clothes.
fn distance(kind: Kind, one: &One) -> usize {
    let armor = [Main::Heavy, Main::Light, Main::Strong];
    let place = kind.style.and_then(suits::place_of);
    let suits = place.is_some() && one.suits.rank(place) < Rank::Fine;
    let fits = match kind.main {
        Some(Main::Fine) => &["rich", "ruler", "noble", "merchant", "bard"][..],
        Some(Main::Robes) => &["mage", "priest", "warlock", "healer", "scholar"],
        _ => &[],
    };
    match kind.main {
        // Whoever wears it already comes first.
        _ if one.has(kind) => 0,
        _ if suits => 1,
        None => 1,
        Some(main) if main == one.now => 1,
        _ if fits.iter().any(|tag| one.tags.has(tag)) => 2,
        Some(Main::Fine) if one.tags.has("poor") || one.tags.has("prisoner") => 5,
        Some(main) if armor.contains(&main) == armor.contains(&one.now) => 3,
        Some(_) => 4,
    }
}

/// If people of a race and sex can wear anything of this.
#[derive(Default)]
struct Able {
    bodies: HashMap<Same, Vec<Id>>,
    known: HashMap<(Same, Vec<Id>, Fits, Suits), Option<Rank>>,
}

impl Able {
    /// `Some(false)` if none of what they can wear suits them.
    fn is_able(&mut self, all: &Everybody, same: Same, one: &One) -> Option<bool> {
        self.rank(all, same, one).map(|rank| rank < Rank::Not)
    }

    /// How well the best of it suits them.
    fn rank(&mut self, all: &Everybody, same: Same, one: &One) -> Option<Rank> {
        let person = &one.seen.person;
        let races = person.races(all.game).iter().map(|race| race.id).collect();
        let key = (same, races, person.is_female(), one.suits);
        if let Some(known) = self.known.get(&key) {
            return *known;
        }
        let rule = all.rule(same);
        let bodies = self.bodies.entry(same).or_insert_with(|| {
            let mut found = rule
                .kinds
                .iter()
                .map(|kind| bodies(all.game, &rule, all.kinds, *kind));
            found.find(|all| !all.is_empty()).unwrap_or_default()
        });
        let looks: Vec<_> = rules::looks(all.game, person).collect();
        let can = |id: &Id| looks.iter().all(|look| wearable(all.game, *look, *id));
        let can = bodies.iter().filter(|id| !looks.is_empty() && can(id));
        let about = (all.game, &rule, all.kinds);
        let best = can.map(|id| suits::rank(about, one.suits, *id)).min();
        self.known.insert(key, best);
        best
    }
}
