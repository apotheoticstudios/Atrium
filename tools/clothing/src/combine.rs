//! Outfits made of single pieces, for mods that only bring those. SPID can only give a whole
//! outfit, so these go into a small plugin of ours.
use crate::colours::{self, clash};
use crate::fit::Fit;
use crate::kinds::{Kinds, is_clothes, words};
use crate::leaders;
use crate::person::{Adults, Person};
use crate::picture;
use crate::rules::{
    self, Found, Rules, absent, by_chance, in_parallel, is_no_piece, is_somebody, not_there,
};
use crate::suits::{self, Rank, Suits};
use crate::warm::Warm;
use atrium_plugins::{Armor, Data, Game, Id, ROOM, Race};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;
use std::path::Path;

pub const PLUGIN: &str = "Atrium clothing.esp";

/// How many different outfits the NPCs of a rule can have, for each sex and race that needs
/// its own.
const LOOKS: u64 = 100;
/// The same for those who keep their own clothes, for each of these.
const FEW: u64 = 10;
/// If there is no room for all of them, both are divided by the first of these that is enough.
const FEWER: [u64; 4] = [1, 2, 5, 10];

/// One bit for each slot of the body, from 30 on.
pub const fn slots(all: &[u32]) -> u32 {
    let (mut bits, mut at) = (0, 0);
    while at < all.len() {
        bits |= 1 << (all[at] - 30);
        at += 1;
    }
    bits
}

pub const BODY: u32 = slots(&[32]);
pub const SHIELD: u32 = slots(&[39]);
/// Rings, amulets and circlets.
pub const JEWELLERY: u32 = slots(&[35, 36, 42]);
pub const FEET: u32 = slots(&[37, 38]);
pub const HEAD: u32 = slots(&[30, 31]);
pub const HANDS_AND_FEET: u32 = slots(&[33, 34, 37, 38]);
/// Shoes, and where mods put tops, skirts, trousers and what is under them. Nobody should be
/// without these if there are some. Of all else, such as hats, half of the people have nothing.
const NEEDED: u32 = BODY | slots(&[37, 49, 52, 53, 54, 56]);

/// Race and sex. Several if the game picks one of them.
type Wearers = BTreeSet<(Id, bool)>;
type Shared = HashMap<(usize, String), Wearers>;

/// What an outfit is made for: the rule, which of its looks, which choice for the body that is,
/// who can wear it, what this one wears now if that is sure, what suits this one, and what it
/// should rather be.
type Key = (usize, u64, usize, Wearers, Option<Id>, Suits, Wish);
/// All who can have the same pieces of a rule.
type Alike<'a> = (usize, &'a Wearers, Suits);
/// If something warm is better, and if it is for a leader.
type Wish = (bool, bool);

/// So far from each other are two of one mod whose names have nothing in common.
const ALIKE: usize = 20;

/// How many a uniform can choose from, because somebody else may have the first one.
const CHOICES: usize = 4;

#[derive(Default)]
pub struct Made {
    outfits: HashMap<Key, Id>,
    /// All who have one uniform, by the rule and what `chooses_for` says.
    pub shared: Shared,
    /// Those of them who can wear the same single piece for the body.
    combined: Shared,
    pub warm: Warm,
    /// How many outfits had no room in the plugin.
    pub left_out: usize,
}

impl Made {
    /// The outfit of this rule that this person gets. Several if it is a uniform.
    pub fn of(&self, game: &Game, rule: (usize, &Found), person: &Person) -> Vec<Id> {
        let keys = keys(game, rule, person, (&self.combined, &self.warm));
        let ids = keys.iter().filter_map(|key| self.outfits.get(key));
        ids.copied().collect()
    }
}

/// The same person always has the same number, also with other rules and other pieces.
fn keys(
    game: &Game,
    (number, rule): (usize, &Found),
    person: &Person,
    (combined, warm): (&Shared, &Warm),
) -> Vec<Key> {
    let name = rule.chooses_for(game, person);
    let turn = rule.turn(person);
    let look = by_chance(&name, "look").wrapping_add(turn as u64) % LOOKS;
    let luck = (by_chance(&name, "under") >> 32) as usize + turn;
    let own = person.outfit();
    let own = own.filter(|own| person.wears(*own) == Some(true));
    let mut groups: Vec<Wearers> = vec![rules::looks(game, person).map(of_race).collect()];
    let all = combined.get(&(number, name));
    groups.extend(all.filter(|all| groups[0].is_subset(all)).cloned());
    let choices = if rule.rule.uniform { CHOICES } else { 1 };
    let wish = (
        warm.is_for(game, (number, rule), person),
        leaders::is_one(game, rule, person),
    );
    let suited = rule.suits(game, person);
    let under = rule.under(game);
    let is_body = |id: &&Id| {
        let armor = game.armor(**id);
        !under.is_empty() && armor.is_some_and(|armor| armor.slots & BODY != 0)
    };
    // Below a cloak, one of the outfits or of the pieces.
    let options = under.iter().chain(rule.combine.iter().filter(is_body));
    let options: Vec<_> = options.copied().collect();
    let keys = groups.iter().flat_map(|wearers| {
        let suits = |id: &&Id| {
            let mut wearers = wearers.iter();
            wearers.all(|(race, female)| {
                let race = game.race(*race);
                race.is_some_and(|race| rules::suits(game, rule, (race, *female), **id))
            })
        };
        let key = |choice| {
            let (first, last) = options.split_at((luck + choice) % options.len().max(1));
            let one = last.iter().chain(first).find(suits).copied();
            let own = one.filter(|id| game.outfit(*id).is_some()).or(own);
            (number, look, choice, wearers.clone(), own, suited, wish)
        };
        (0..choices).map(key).collect::<Vec<_>>()
    });
    keys.collect()
}

fn of_race((race, female): (&Race, bool)) -> (Id, bool) {
    (race.id, female)
}

/// Makes the outfits that somebody may get, and puts them into the game in place of older ones.
/// `seen` is a file for the colours, so that the next plan is faster.
pub fn make(
    game: &mut Game,
    data: &Data,
    rules: &Rules,
    kinds: &Kinds,
    seen: Option<&Path>,
) -> io::Result<Made> {
    let adults: Adults = game.adults().map(|npc| (npc.id, npc)).collect();
    let found = rules.rules.iter();
    let found = found.map(|rule| rules::find(game, &adults, rule, kinds, &mut Vec::new()));
    let found: Vec<_> = found.collect();
    let is_needed = |rule: &Found| !rule.combine.is_empty() || rule.rule.uniform;
    let all: Vec<_> = match found.iter().any(is_needed) {
        true => adults.values().copied().collect(),
        false => Vec::new(),
    };
    let people = in_parallel(&all, |npc| {
        let person = Person::new(game, &adults, npc, None);
        let fits = |rule: &Found| rule.gives_outfits() && rule.fits(game, &person, npc.id);
        let rule = found.iter().position(fits)?;
        (is_needed(&found[rule]) && is_somebody(game, &person)).then_some((rule, person))
    });
    let people: Vec<_> = people.into_iter().flatten().collect();
    let mut shared = Shared::new();
    for (rule, person) in people.iter().filter(|(rule, _)| found[*rule].rule.uniform) {
        let all = shared.entry((*rule, found[*rule].chooses_for(game, person)));
        let wearers = rules::looks(game, person).map(of_race);
        all.or_default().extend(wearers);
    }
    let uniforms = people.iter().filter(|(rule, _)| found[*rule].rule.uniform);
    let uniforms =
        uniforms.map(|(rule, person)| ((*rule, found[*rule].chooses_for(game, person)), person));
    let warm = Warm::new(game, uniforms);
    // Whom nothing fits is no reason for all others to look different.
    let with_body = |groups: BTreeSet<(usize, Wearers)>| -> HashSet<(usize, Wearers)> {
        let groups: Vec<_> = groups.into_iter().collect();
        let fits = in_parallel(&groups, |(rule, all)| {
            // All with a uniform have the same there.
            let suits = found[*rule].rule.auto.suits.unwrap_or_default();
            has_body(&able(game, &found[*rule], all, suits))
        });
        let groups = groups.into_iter().zip(fits);
        groups
            .filter_map(|(group, fits)| fits.then_some(group))
            .collect()
    };
    let each = shared
        .iter()
        .flat_map(|((rule, _), all)| all.iter().map(|one| (*rule, Wearers::from([*one]))));
    let each = with_body(each.collect());
    let combined = shared.iter().map(|((rule, name), all)| {
        let fits = |one: &&(Id, bool)| each.contains(&(*rule, Wearers::from([**one])));
        (
            (*rule, name.clone()),
            all.iter().filter(fits).copied().collect(),
        )
    });
    let mut combined: Shared = combined.collect();
    let all = combined.iter().filter(|(_, all)| !all.is_empty());
    let all = with_body(all.map(|((rule, _), all)| (*rule, all.clone())).collect());
    combined.retain(|(rule, _), some| all.contains(&(*rule, some.clone())));
    let keys = in_parallel(&people, |(rule, person)| {
        match found[*rule].combine.is_empty() {
            true => Vec::new(),
            false => keys(game, (*rule, &found[*rule]), person, (&combined, &warm)),
        }
    });
    let keys: BTreeSet<_> = keys.into_iter().flatten().collect();
    let keys: Vec<_> = keys.into_iter().collect();

    // Many need the same, so each thing is only worked out once.
    let groups: BTreeSet<_> = keys.iter().map(alike).collect();
    let groups: Vec<_> = groups.into_iter().collect();
    let able = in_parallel(&groups, |(rule, wearers, suits)| {
        able(game, &found[*rule], wearers, *suits)
    });
    let able: HashMap<_, _> = groups.into_iter().zip(able).collect();
    let colours = strong_colours((game, &found), data, &able, &keys, seen)?;
    // A mod can have an outfit of the same pieces already. Then a second one would only look new.
    let mut there = HashMap::new();
    for rule in keys.iter().map(|key| key.0).collect::<BTreeSet<_>>() {
        for outfit in &found[rule].outfits {
            let items = game.outfit(*outfit).map(|outfit| &*outfit.items);
            there.extend(items.map(|items| ((rule, in_order(items)), *outfit)));
        }
    }
    let (mut looks, mut wanted) = (Vec::new(), BTreeSet::new());
    for fewer in FEWER {
        let task = |(rule, look, choice, wearers, own, suits, wish): &'_ Key| {
            let group = (*rule, wearers.clone(), *suits);
            match !found[*rule].is_under(game, *own) && has_body(&able[&(*rule, wearers, *suits)]) {
                true => (group, (look % (LOOKS / fewer), *choice), None, *wish),
                false => (
                    group,
                    (look % (FEW / fewer), *choice),
                    *own,
                    Wish::default(),
                ),
            }
        };
        let tasks: BTreeSet<_> = keys.iter().map(task).collect();
        let tasks: Vec<_> = tasks.into_iter().collect();
        let made = in_parallel(&tasks, |(group, look, own, (is_warm, leads))| {
            let (rule, wearers, suits) = group;
            let able = &able[&(*rule, wearers, *suits)];
            let rule = (&found[*rule], is_warm.then_some(&warm), *leads);
            combine(game, able, &colours, *look, wearers, *own, rule)
        });
        let made: HashMap<_, _> = tasks.into_iter().zip(made).collect();
        let look = |key| {
            let look = made[&task(key)].as_ref()?;
            let old = there.get(&(key.0, in_order(look)));
            Some(old.copied().ok_or_else(|| look.clone()))
        };
        looks = keys.iter().map(look).collect();
        let new = looks
            .iter()
            .flatten()
            .filter_map(|look| look.as_ref().err());
        wanted = new.cloned().collect();
        if wanted.len() <= ROOM {
            break;
        }
    }
    drop(able);
    drop((people, all, found, adults));

    let left_out = game.make_outfits(PLUGIN, &wanted);
    let made = game.outfits().filter(|outfit| is_ours(game, outfit.id));
    let made: HashMap<_, _> = made.map(|outfit| (&outfit.items, outfit.id)).collect();
    let ids = looks.iter().map(|look| match look.as_ref()? {
        Ok(old) => Some(*old),
        Err(new) => made.get(new).copied(),
    });
    let made = keys.into_iter().zip(ids);
    Ok(Made {
        outfits: made.filter_map(|(key, id)| Some((key, id?))).collect(),
        shared,
        combined,
        warm,
        left_out,
    })
}

/// Those with a strong colour, of all that is combined and of the clothes below it.
fn strong_colours(
    (game, found): (&Game, &[Found]),
    data: &Data,
    able: &HashMap<Alike, Able>,
    keys: &[Key],
    seen: Option<&Path>,
) -> io::Result<HashMap<Id, f32>> {
    if able.is_empty() {
        return Ok(HashMap::new());
    }
    let is_kept = |key: &&Key| found[key.0].is_under(game, key.4) || !has_body(&able[&alike(key)]);
    let keeps = keys.iter().filter(is_kept);
    let keeps: BTreeSet<_> = keeps.filter_map(|key| key.4).collect();
    let keeps = keeps.iter().filter_map(|own| game.outfit(*own));
    let things = keeps.flat_map(|own| own.items.iter().flat_map(|id| game.things(*id)));
    let on_body = |armor: &&Armor| armor.slots & BODY != 0;
    let pieces = things.filter_map(|id| game.armor(id)).filter(on_body);
    let pieces = pieces.chain(able.values().flatten().map(|(_, armor)| *armor));
    let pieces: HashMap<_, _> = pieces.map(|armor| (armor.id, armor)).collect();
    let pieces: Vec<_> = pieces.into_iter().collect();
    let meshes = picture::Meshes::read(game, data)?;
    let mut known = colours::known(seen);
    let mut strong = HashMap::new();
    // On a slow disk, somebody can give up on the first plan. The next one goes on from there.
    for some in pieces.chunks(256) {
        let found = in_parallel(some, |(id, armor)| {
            Some((*id, meshes.strong_colour(armor, &known)?))
        });
        let mut is_new = false;
        for (id, (name, now)) in found.into_iter().flatten() {
            strong.extend(now.found.map(|colour| (id, colour)));
            is_new |= known
                .strong
                .get(&name)
                .is_none_or(|seen| seen.from != now.from);
            known.strong.insert(name, now);
        }
        if let Some(file) = seen.filter(|_| is_new) {
            colours::keep(&known, file);
        }
    }
    Ok(strong)
}

fn in_order(items: &[Id]) -> Vec<Id> {
    let mut items = items.to_vec();
    items.sort();
    items
}

pub fn is_ours(game: &Game, outfit: Id) -> bool {
    let home = game.home(outfit);
    home.is_some_and(|home| home.name.eq_ignore_ascii_case(PLUGIN))
}

/// The pieces that these can wear, those for the body first, with the name of each.
type Able<'a> = Vec<((Fit, String), &'a Armor)>;

fn is_body(armor: &Armor) -> bool {
    armor.slots & BODY != 0
}

fn has_body(able: &Able) -> bool {
    able.first().is_some_and(|(_, armor)| is_body(armor))
}

fn alike(key: &Key) -> Alike<'_> {
    (key.0, &key.3, key.5)
}

fn able<'a>(game: &'a Game, rule: &Found, wearers: &Wearers, suits: Suits) -> Able<'a> {
    let wearable = |armor: &&Armor| {
        let mut wearers = wearers.iter();
        wearers.all(|(race, female)| {
            let race = game.race(*race);
            race.is_some_and(|race| {
                !game.meshes(race, armor, *female).is_empty()
                    && (*female || !game.only_for_women(race, armor))
                    && !game.lacks_mesh(race, armor, *female)
            })
        })
    };
    let fit = |armor: &Armor| {
        let wearers = wearers.iter();
        let wearers = wearers.filter_map(|(race, female)| Some((game.race(*race)?, *female)));
        rule.fit(game, wearers, armor.id)
    };
    let pieces = rule.combine.iter().filter_map(|id| game.armor(*id));
    let pieces = pieces
        .filter(wearable)
        .map(|armor| ((fit(armor), game.text_id(armor.id)), armor));
    let is_bare = |((fit, _), _): &((Fit, String), &Armor)| *fit == Fit::Bare;
    let (bare, pieces): (Vec<_>, Vec<_>) = pieces.partition(is_bare);
    let (body, parts): (Vec<_>, Vec<_>) = pieces.into_iter().partition(|(_, armor)| is_body(armor));
    // The same if a type only has clothes that these cannot wear.
    let mut all = rule.combine.iter().filter_map(|id| game.armor(*id));
    let is_made = !bare.is_empty() || !body.is_empty() || rule.rule.by_kind && all.any(is_body);
    let best = |things| rule.best_for(game, suits, things, |(_, armor): &(_, &Armor)| armor.id);
    let mut pieces = best(body);
    let about = (game, rule.rule, rule.kinds);
    let for_others = |armor: &Armor| {
        suits::rank(about, suits, armor.id) == Rank::Not
            && !suits::is_named(game, rule.rule, armor.id)
    };
    pieces.extend(parts.into_iter().filter(|(_, armor)| !for_others(armor)));
    // The shoes of clothes that nobody wants are no reason to change somebody.
    match !is_made || has_body(&pieces) {
        true => pieces,
        false => Vec::new(),
    }
}

/// One piece for the body, and then for each place that is still free another one, if there is
/// any. What somebody picked by hand always comes, and most of all else for half of the people.
/// Without one for the body, the NPC keeps what it wears there, and the pieces replace what it has
/// in the same places. With a new piece in the list, most looks stay as they are.
fn combine(
    game: &Game,
    able: &Able,
    colours: &HashMap<Id, f32>,
    (look, choice): (u64, usize),
    wearers: &Wearers,
    own: Option<Id>,
    (rule, warm, leads): (&Found, Option<&Warm>, bool),
) -> Option<Vec<Id>> {
    let is_under = rule.is_under(game, own);
    let own = match has_body(able) && !is_under {
        true => &[][..],
        false => &*game.outfit(own?)?.items,
    };
    // The name of each plugin has to stand in ours.
    let can_name = |id: &Id| game.home(*id).is_some_and(|home| home.name.is_ascii());
    if !own.iter().all(can_name) {
        return None;
    }
    // Also what the game may pick for it.
    let covers = |id: &Id| {
        let things = game.things(*id);
        let armors = things.iter().filter_map(|id| game.armor(*id));
        armors.fold(0, |all, armor| all | armor.slots)
    };
    // SPID refuses all of it for one piece that is not made for the race.
    let is_worn = |id: &&Id| {
        let mut races = wearers.iter().filter_map(|(race, _)| game.race(*race));
        let fits = |armor| races.all(|race| game.can_wear(race, armor));
        game.armor(**id).is_none_or(fits)
    };
    let own: Vec<_> = own
        .iter()
        .filter(is_worn)
        .map(|id| (*id, covers(id)))
        .collect();
    let mut on_body = own.iter().filter(|(_, slots)| slots & BODY != 0);
    let kept = on_body.clone().fold(0, |all, (_, slots)| all | slots);

    let (number, look) = (look, look.to_string());
    // Not if a picked outfit has something there already.
    let first = able.iter().filter(|(_, armor)| armor.slots & BODY != 0);
    let mut first: Vec<_> = first.filter(|_| kept == 0).collect();
    let best = first.iter().map(|((fit, _), _)| *fit).min();
    let fits = first.iter().filter(|((fit, _), _)| Some(*fit) == best);
    let mut wanted: Vec<_> = fits.map(|(_, armor)| armor.id).collect();
    if let Some(warm) = warm {
        wanted = warm.choose(game, rule, wanted);
    }
    if leads {
        wanted = leaders::best_of(game, wanted);
    }
    first.sort_by_cached_key(|((fit, name), armor)| {
        (*fit, !wanted.contains(&armor.id), by_chance(&look, name))
    });
    let first = first.get(choice).map(|(_, armor)| *armor);
    if choice > 0 && first.is_none() && !is_under {
        return None;
    }
    let body = first.or_else(|| on_body.find_map(|(id, _)| game.armor(*id)));
    let home = |armor: &Armor| game.home(armor.id).map(|home| &home.name);
    // Of mods that the tool chose, the pieces that were made for each other.
    let of_one_mod = rule.rule.by_kind;
    let is_foreign =
        |armor: &Armor| first.is_some_and(|body| of_one_mod && home(body) != home(armor));
    // And of one mod, those of one set. `None` is for what does not go with it at all.
    let far = |armor: &Armor| match first.filter(|_| of_one_mod) {
        Some(body) => rule.kinds.together(body.id, armor, is_foreign(armor)),
        None => Some(0),
    };
    let mut pieces: Vec<_> = able.iter().collect();
    pieces.retain(|(_, armor)| far(armor).is_some());
    // An outfit has its own shoes.
    pieces.retain(|(_, armor)| !is_under || rule.named.contains(&armor.id));
    let is_ugly = |a: Id, b: Id| clash(colours.get(&a), colours.get(&b));
    // Heavy shoes go with heavy armour, if there are some.
    pieces.sort_by_cached_key(|((fit, name), armor)| {
        let is_other = body.is_some_and(|body| body.weight != armor.weight);
        let is_ugly = body.is_some_and(|body| is_ugly(body.id, armor.id));
        let is_far = (is_foreign(armor), is_other, far(armor), is_ugly);
        (
            !rule.named.contains(&armor.id),
            *fit,
            is_far,
            by_chance(&look, name),
        )
    });
    let pieces = first
        .into_iter()
        .chain(pieces.into_iter().map(|(_, armor)| *armor));
    let pieces: Vec<_> = pieces.collect();

    // Of a mod that nobody chose for these people, and part of no set. If there are only few of
    // these for a place, few wear them.
    let is_found =
        |armor: &Armor| home(armor).is_some_and(|name| rule.rule.auto.all.contains(name));
    let is_loose = |armor: &Armor| {
        let in_common =
            |body: &Armor| body.id == armor.id || far(armor).is_some_and(|far| far < ALIKE);
        is_found(armor) && !first.is_some_and(in_common)
    };
    let mut loose: HashMap<u32, u64> = HashMap::new();
    for armor in pieces.iter().filter(|armor| is_loose(armor)) {
        *loose.entry(armor.slots.trailing_zeros()).or_default() += 1;
    }
    let has_shoes = own.iter().any(|(_, slots)| slots & FEET != 0);
    let is_needed = |armor: &Armor| {
        let has_own = first.is_none() && has_shoes && armor.slots & FEET != 0;
        armor.slots & NEEDED != 0 && !(has_own && is_found(armor))
    };

    let is_new = |id: &Id| own.iter().all(|(own, _)| own != id);
    let (mut worn, mut taken) = (Vec::new(), 0);
    // Somebody who would have nothing new after the first round gets all of what the user chose.
    for only_some in [true, false] {
        for armor in &pieces {
            let place = armor.slots.trailing_zeros();
            let few = loose.get(&place).filter(|few| **few < 4 && is_loose(armor));
            let place = place.to_string();
            // Evenly, since there are only ten looks for those who keep their clothes.
            let is_lucky = || match few {
                Some(few) => by_chance(&place, "few").wrapping_add(number) % 8 < *few,
                None => by_chance(&look, &place).is_multiple_of(2),
            };
            let mut worn_with = body.iter().map(|body| body.id).chain(worn.iter().copied());
            let wants = !only_some && !is_found(armor)
                || is_needed(armor)
                || rule.named.contains(&armor.id)
                || is_lucky() && !worn_with.any(|other| is_ugly(other, armor.id));
            if armor.slots & (kept | taken) == 0 && wants {
                worn.push(armor.id);
                taken |= armor.slots;
            }
        }
        if worn.iter().any(is_new) {
            break;
        }
    }
    if !worn.iter().any(is_new) {
        return None;
    }
    let own = own.iter().filter(|(_, slots)| slots & taken == 0);
    worn.extend(own.map(|(id, _)| id));
    worn.sort();
    Some(worn)
}

/// The pieces that a rule names, also all of a mod.
pub fn pieces(game: &Game, names: &[String], problem: &mut impl FnMut(String)) -> Vec<Id> {
    let mut pieces = BTreeSet::new();
    for name in names {
        if let Some(plugin) = game.plugin(name) {
            let own = game.armors().filter(|armor| {
                let home = game.home(armor.id);
                home.is_some_and(|home| home.name == plugin.name)
            });
            let of_plugin = to_combine(game, own.collect());
            if of_plugin.is_empty() {
                problem(format!("{name} brings no pieces to combine."));
            }
            pieces.extend(of_plugin.iter().map(|armor| armor.id));
            continue;
        }
        if absent(game, name).is_some() {
            continue;
        }
        let Some(id) = game.find(name) else {
            problem(not_there("piece", name));
            continue;
        };
        let why = match game.armor(id) {
            Some(armor) if armor.slots == 0 => Some("is for no place of the body"),
            None if game.weapon(id).is_some() => Some("is a weapon and no part of an outfit"),
            _ => is_no_piece(game, id),
        };
        match why {
            Some(why) => problem(format!("The piece {name} {why}.")),
            None => _ = pieces.insert(id),
        }
    }
    // The name of its plugin has to stand in ours, and the game reads other letters differently.
    let home = |id: &Id| game.home(*id).map_or("", |home| &home.name);
    let strange: BTreeSet<_> = pieces.iter().map(home).filter(|n| !n.is_ascii()).collect();
    for name in strange {
        problem(format!(
            "The pieces of {name} cannot be combined, because its name has special letters."
        ));
    }
    pieces.retain(|id| home(id).is_ascii());
    pieces.into_iter().collect()
}

/// Shoes of the same mod for clothes that are chosen one by one, or people would go barefoot. Those
/// with the most words of their names in common, such as "Red Dress" and "Red Shoes".
pub fn shoes(game: &Game, clothes: &Armor) -> Vec<Id> {
    let Some(home) = game
        .home(clothes.id)
        .filter(|home| home.name.is_ascii() && clothes.slots & (BODY | FEET) == BODY)
    else {
        return Vec::new();
    };
    let of_name = |armor: &Armor| words(&format!("{} {}", armor.editor_id, armor.name));
    let own = of_name(clothes);
    let of_mod = |armor: &&Armor| game.home(armor.id).is_some_and(|one| one.name == home.name);
    let shoes = to_combine(game, game.armors().filter(of_mod).collect()).into_iter();
    let shoes = shoes.filter(|armor| armor.slots & FEET != 0 && armor.slots & !HANDS_AND_FEET == 0);
    let alike = |armor: &Armor| {
        of_name(armor)
            .iter()
            .filter(|word| own.contains(word))
            .count()
    };
    let shoes: Vec<_> = shoes.map(|armor| (alike(armor), armor.id)).collect();
    let most = shoes.iter().map(|(alike, _)| *alike).max();
    let best = shoes.iter().filter(|(alike, _)| Some(*alike) == most);
    best.map(|(_, id)| *id).collect()
}

/// What people wear of all pieces of a mod. Of those that look the same only one, best without
/// magic.
pub fn to_combine<'a>(game: &Game, mut own: Vec<&'a Armor>) -> Vec<&'a Armor> {
    own.retain(|armor| {
        armor.slots != 0
            && armor.slots & SHIELD == 0
            && is_no_piece(game, armor.id).is_none()
            && is_clothes(game, armor)
    });
    own.sort_by_key(|armor| (&armor.addons, armor.enchanted, armor.id));
    own.dedup_by_key(|armor| &armor.addons);
    own
}
