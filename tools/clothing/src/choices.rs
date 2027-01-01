//! What the user can choose from: people, and what they can wear.
use crate::combine::{BODY, PLUGIN, is_ours, to_combine};
use crate::everyone::{everyone, for_town, not_for_adults};
use crate::groups::{GROUPS, SELLERS, TOWNS, factions};
use crate::kinds::{For, Kind, Kinds, OF_THE_GAME, is_clothes, is_for_people, name_of};
use crate::person::{Adults, Person, can_follow, same, several_records};
use crate::rules::{
    Given, Groups, Named, Others, can_give, given, in_parallel, is_no_piece, is_placeholder,
    is_somebody, is_unfit, named,
};
use crate::suits;
use crate::tags::{self, Said};
use crate::types::{MAINS, ON_TOP, OWNERS, STYLES, part_of};
use atrium_plugins::{Armor, Game, Id, Race};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Serialize)]
struct Choice {
    #[serde(flatten)]
    named: Named,
    /// Of an NPC, because many have the same name.
    #[serde(skip_serializing_if = "Option::is_none")]
    editor_id: Option<String>,
    /// NPCs in it, or the pieces of an outfit.
    #[serde(skip_serializing_if = "Option::is_none")]
    npcs: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pieces: Option<Vec<String>>,
    /// Where a piece is worn.
    #[serde(skip_serializing_if = "Option::is_none")]
    place: Option<&'static str>,
    #[serde(flatten)]
    somebody: Option<Somebody>,
}

/// One adult, as in the plan.
#[derive(Serialize)]
struct Somebody {
    /// Of the same person, for a battle and so on.
    other_records: Vec<String>,
    /// Nothing if the game decides it.
    woman: Option<bool>,
    /// The first group that they are in.
    group: Option<&'static str>,
    /// Where they live, if a rule for that is about them.
    #[serde(skip_serializing_if = "Option::is_none")]
    town: Option<&'static str>,
    /// The outfit that they wear now.
    wears: Option<String>,
    /// What they are, like `cook` and `nord`, the main work first. `why` has the reasons.
    tags: Vec<&'static str>,
    /// The game makes others from this one, and nobody meets it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    placeholder: bool,
}

impl From<Named> for Choice {
    fn from(named: Named) -> Self {
        Self {
            named,
            editor_id: None,
            npcs: None,
            pieces: None,
            place: None,
            somebody: None,
        }
    }
}

/// People that everybody knows by a name, in the order in which their rules should stand.
#[derive(Serialize)]
struct Group {
    name: &'static str,
    npcs: usize,
    /// As `Thing::owner`: those of whom most are in this group.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    own: BTreeSet<&'static str>,
    /// What most of them wear now.
    #[serde(skip_serializing_if = "Option::is_none")]
    wears: Option<Kind>,
}

/// Those who live in a town and its hold, with the rule for them.
#[derive(Serialize)]
struct Town {
    npcs: usize,
    rule: Value,
}

/// Something that a mod brings, in the list of its type.
#[derive(Serialize)]
struct Thing {
    #[serde(flatten)]
    named: Named,
    /// Where a piece is worn. Nothing for an outfit.
    #[serde(skip_serializing_if = "Option::is_none")]
    place: Option<&'static str>,
    /// Whom it is made for, if nobody else gets it by itself.
    #[serde(rename = "for", skip_serializing_if = "Option::is_none")]
    owner: Option<String>,
}

/// All types that there are, with their names.
#[derive(Serialize)]
struct Types {
    mains: Vec<Type>,
    styles: Vec<Type>,
    tags: tags::Names,
}

#[derive(Serialize)]
struct Type {
    id: &'static str,
    name: &'static str,
    /// It goes on top of the clothes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    top: bool,
    /// The categories that have this style.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    of: Vec<String>,
    /// The older style that it is a part of. Whoever chose that one gets this too.
    #[serde(rename = "in", skip_serializing_if = "Option::is_none")]
    part_of: Option<&'static str>,
    /// Who gets it by itself, such as "Only for cooks". Nothing if everybody does.
    #[serde(rename = "for", skip_serializing_if = "Option::is_none")]
    for_whom: Option<String>,
}

/// A mod with something to wear.
#[derive(Serialize)]
struct Mod {
    name: String,
    /// It is one of the files of the game itself.
    game: bool,
    /// What a rule with its name in `outfits` gives, and what it combines.
    outfits: usize,
    pieces: usize,
    /// Else its pieces go with the clothes that people have on.
    has_body: bool,
    /// Men get nothing of it.
    only_women: bool,
    /// How many wear something of it already, or may, also because of the rules of other mods.
    worn: usize,
    /// All that it has of each type, also gloves and shoes. `picture` draws them.
    clothes: BTreeMap<Kind, Vec<Thing>>,
    /// Why others have no type. A rule for all mods does not give them.
    unsorted: BTreeMap<&'static str, Vec<Thing>>,
    /// What is not made for people. Nobody gets it by itself.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    creatures: Vec<Thing>,
    /// How many of each type the sliders can give, of the game itself.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    common: BTreeMap<Kind, usize>,
    /// How many things are no clothes, such as bodies, hair and what mods need for their work.
    left_out: usize,
    /// Somebody who may be a child, or is very small, wears something of it. Nobody else gets it by
    /// itself.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    not_for_adults: bool,
    /// Nobody can get its clothes, because neither SPID nor our plugin can name it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    unreadable: bool,
}

/// A file for SPID of another mod that dresses nobody, because all its clothes are not there.
#[derive(Serialize)]
struct Idle {
    name: String,
    /// The plugins with these clothes, if it says which ones.
    needs: BTreeSet<String>,
}

#[derive(Serialize)]
pub struct Choices {
    /// Rules that dress everybody in a group with what the mods have.
    everyone: Vec<Value>,
    types: Types,
    groups: Vec<Group>,
    towns: Vec<Town>,
    mods: Vec<Mod>,
    idle: Vec<Idle>,
    outfits: Vec<Choice>,
    pieces: Vec<Choice>,
    factions: Vec<Choice>,
    races: Vec<Choice>,
    npcs: Vec<Choice>,
    plugins: BTreeMap<String, usize>,
}

/// What is known about one NPC.
struct Known<'a> {
    npc: Choice,
    home: Option<&'a str>,
    factions: HashSet<Id>,
    races: Vec<Id>,
    group: Option<&'static str>,
    town: Option<&'static str>,
    /// Who of `OWNERS` this is, by their places. People of one race are in all groups.
    own: Vec<usize>,
    now: Option<Kind>,
    /// The plugins that its clothes come from.
    wears: BTreeSet<&'a str>,
}

/// What is there most often.
fn most<T: Copy>(all: &BTreeMap<Option<T>, usize>) -> Option<T> {
    *all.iter().max_by_key(|(_, npcs)| **npcs)?.0
}

/// The plugins that a thing and all that is in it come from.
pub fn homes(game: &Game, thing: Id) -> BTreeSet<&str> {
    let items = game.outfit(thing).map_or(vec![thing], |o| o.items.clone());
    let things = items.iter().flat_map(|id| game.things(*id));
    let homes = things.chain([thing]).filter_map(|id| game.home(id));
    homes.map(|home| &*home.name).collect()
}

/// The same of all outfits.
pub fn homes_of(game: &Game) -> HashMap<Id, BTreeSet<&str>> {
    let outfits = game.outfits().map(|outfit| outfit.id);
    outfits.map(|id| (id, homes(game, id))).collect()
}

/// The mods whose own people wear some of its clothes only because they sell them. Such a mod does
/// not dress the world by itself. Not if one of them can follow the player, or if they wear most
/// of it.
pub fn with_sellers(game: &Game) -> HashSet<&str> {
    let sellers = factions(game, SELLERS).unwrap_or_default();
    let home = |id| game.home(id).map(|home| &*home.name);
    let mut shown: HashMap<&str, Option<HashSet<Id>>> = HashMap::new();
    for npc in game.adults() {
        let Some(name) = home(npc.id).filter(|name| !OF_THE_GAME.iter().any(|own| same(own, name)))
        else {
            continue;
        };
        let has = npc.outfit.iter().chain(&npc.carries);
        let things = has.flat_map(|id| match game.outfit(*id) {
            Some(outfit) => outfit
                .items
                .iter()
                .flat_map(|id| game.things(*id))
                .collect(),
            None => game.things(*id),
        });
        let own = things.filter(|id| game.armor(*id).is_some() && home(*id) == Some(name));
        let own: Vec<_> = own.collect();
        if own.is_empty() {
            continue;
        }
        let mut factions = npc.factions.iter().chain(&npc.later_factions);
        let sells = factions.any(|id| sellers.contains(id)) && can_follow(&[npc]) == Some(false);
        let all = shown.entry(name).or_insert_with(|| Some(HashSet::new()));
        match all {
            Some(all) if sells => all.extend(own),
            _ => *all = None,
        }
    }
    let most_is_free = |name: &str, worn: &HashSet<Id>| {
        let own = game.armors().filter(|armor| home(armor.id) == Some(name));
        worn.len() * 2 < own.filter(|armor| is_clothes(game, armor)).count()
    };
    shown.retain(|name, worn| worn.as_ref().is_some_and(|worn| most_is_free(name, worn)));
    shown.into_keys().collect()
}

/// The plugins that the clothes of this person come from, or may come from. Not the one that
/// brings this person only to sell its clothes.
pub fn wears<'a>(
    game: &'a Game,
    (homes_of, with_sellers): (&HashMap<Id, BTreeSet<&'a str>>, &HashSet<&str>),
    person: &Person,
    given: &[Given],
) -> BTreeSet<&'a str> {
    let own = person.inventory.iter().filter_map(|npc| npc.outfit);
    let given = given.iter().map(|given| given.thing);
    let homes = own.chain(given).map(|id| match homes_of.get(&id) {
        Some(homes) => homes.clone(),
        None => homes(game, id),
    });
    // Many followers carry their clothes and have no outfit.
    let carried = person.inventory.iter().flat_map(|npc| &npc.carries);
    let carried = carried.filter(|id| game.armor(**id).is_some());
    let carried = carried.filter_map(|id| Some(&*game.home(*id)?.name));
    let home = game.home(person.npc.id).map(|home| &*home.name);
    let sells = home.filter(|home| with_sellers.contains(home));
    let all = homes.flatten().chain(carried);
    all.filter(|home| Some(*home) != sells).collect()
}

/// Only what fits an adult: no outfits for children, and no factions with nobody to dress.
/// `said` is what the user has said about people.
pub fn choices(game: &Game, others: &Others, said: &HashMap<Id, Said>) -> Choices {
    let adults: Adults = game.adults().map(|npc| (npc.id, npc)).collect();
    let groups = Groups::new(game);
    let kinds = Kinds::read(game, &BTreeMap::new());
    let (homes_of, with_sellers) = (homes_of(game), with_sellers(game));
    let all: Vec<_> = game.adults().collect();
    let records = several_records(game, all.iter().copied());
    let known = in_parallel(&all, |npc| {
        let person = Person::new(game, &adults, npc, None);
        if !is_somebody(game, &person) {
            return None;
        }
        let (group, town) = (groups.first(&person), groups.town(&person));
        let also = records.get(&npc.id).into_iter().flatten();
        let also = also.filter(|id| **id != npc.id);
        let own = (0..OWNERS.len()).filter(|at| OWNERS[*at].races.is_empty());
        let own = own.filter(|at| kinds.is_for(game, For::Some(*at), &person));
        Some(Known {
            own: own.collect(),
            now: person
                .outfit()
                .and_then(|outfit| kinds.worn(outfit))
                .map(Kind::of),
            wears: wears(
                game,
                (&homes_of, &with_sellers),
                &person,
                &given(game, others, &adults, npc),
            ),
            home: game.home(npc.id).map(|home| &*home.name),
            factions: person.factions(),
            races: person.races(game).iter().map(|race| race.id).collect(),
            group,
            town,
            npc: Choice {
                editor_id: Some(npc.editor_id.clone()),
                somebody: Some(Somebody {
                    other_records: also.map(|id| game.text_id(*id)).collect(),
                    woman: person.is_female(),
                    group,
                    town,
                    wears: person.outfit().map(|outfit| named(game, outfit).name),
                    tags: tags::of(game, &person, said.get(&npc.id))
                        .all()
                        .map(|tag| tag.id)
                        .collect(),
                    placeholder: is_placeholder(game, npc),
                }),
                ..Named {
                    id: game.text_id(npc.id),
                    name: person.name().into(),
                }
                .into()
            },
        })
    });
    let (mut factions, mut races) = (BTreeMap::new(), BTreeMap::new());
    let (mut plugins, mut npcs) = (BTreeMap::new(), Vec::new());
    let (mut in_group, mut worn) = (HashMap::new(), HashMap::new());
    let mut owners: BTreeMap<_, BTreeMap<_, usize>> = BTreeMap::new();
    let mut now: BTreeMap<_, BTreeMap<_, usize>> = BTreeMap::new();
    for known in known.into_iter().flatten() {
        for faction in known.factions {
            *factions.entry(faction).or_default() += 1;
        }
        for race in known.races {
            *races.entry(race).or_default() += 1;
        }
        for name in known.group.into_iter().chain(known.town) {
            *in_group.entry(name).or_default() += 1;
        }
        let all = now.entry(known.group).or_default();
        *all.entry(known.now).or_default() += 1;
        for at in known.own {
            let groups = owners.entry(at).or_default();
            *groups.entry(known.group).or_default() += 1;
        }
        for home in known.wears {
            *worn.entry(home).or_default() += 1;
        }
        if let Some(home) = known.home {
            *plugins.entry(home.to_string()).or_default() += 1;
        }
        npcs.push(known.npc);
    }
    let groups = GROUPS.iter().filter_map(|(name, _)| {
        let npcs = *in_group.get(name)?;
        let own = owners.iter().filter(|(_, all)| most(all) == Some(*name));
        let own = own.map(|(at, _)| OWNERS[*at].name).collect();
        let wears = now.get(&Some(*name)).and_then(most);
        Some(Group {
            name,
            npcs,
            own,
            wears,
        })
    });
    let groups = groups.collect();
    let towns = TOWNS.iter().filter_map(|(name, _)| {
        let (npcs, rule) = (*in_group.get(name)?, for_town(name));
        Some(Town { npcs, rule })
    });
    let towns = towns.collect();
    let mods = mods(game, &kinds, &races, &worn);
    let outfits = game
        .outfits()
        .filter(|outfit| is_unfit(game, outfit).is_none() && !is_ours(game, outfit.id))
        .filter(|outfit| is_for_people(game, outfit));
    let mut outfits: Vec<_> = outfits
        .map(|outfit| Choice {
            pieces: Some(outfit.items.iter().map(|id| piece(game, *id)).collect()),
            ..named(game, outfit.id).into()
        })
        .collect();
    let armors = game.armors().filter(|armor| is_clothes(game, armor));
    let armors = armors.map(|armor| (armor.id, place(armor.slots)));
    let weapons = game.weapons().map(|weapon| (weapon.id, "weapon"));
    let pieces = armors.chain(weapons);
    let mut pieces: Vec<_> = pieces
        .filter(|(id, _)| is_no_piece(game, *id).is_none())
        .map(|(id, place)| Choice {
            place: Some(place),
            ..named(game, id).into()
        })
        .collect();
    let order = |choice: &Choice| (choice.named.name.to_lowercase(), choice.named.id.clone());
    pieces.sort_by_cached_key(|choice| (choice.place, order(choice)));
    outfits.sort_by_cached_key(order);
    npcs.sort_by_cached_key(order);
    let counted = |ids: BTreeMap<Id, usize>, name: &dyn Fn(Id) -> Option<String>| {
        let choice = |(id, npcs): (Id, usize)| Choice {
            npcs: Some(npcs),
            ..Named {
                id: game.text_id(id),
                name: name(id).unwrap_or_else(|| game.text_id(id)),
            }
            .into()
        };
        let mut all: Vec<_> = ids.into_iter().map(choice).collect();
        all.sort_by_cached_key(order);
        all
    };
    Choices {
        everyone: everyone(),
        types: types(),
        groups,
        towns,
        mods,
        idle: idle(others),
        outfits,
        pieces,
        factions: counted(factions, &|id| Some(game.other(id)?.editor_id.clone())),
        races: counted(races, &|id| Some(game.race(id)?.editor_id.clone())),
        npcs,
        plugins,
    }
}

/// shortcut: only for SPID, since the reader for SkyPatcher skips such lines.
fn idle(others: &Others) -> Vec<Idle> {
    let mut files: BTreeMap<&str, (bool, BTreeSet<String>)> = BTreeMap::new();
    for line in &others.spid {
        let file = line
            .place
            .rsplit_once(", line ")
            .map_or("", |(file, _)| file);
        match (&line.lacks, line.gives) {
            (Some(plugin), _) => {
                let (_, needs) = files.entry(file).or_default();
                needs.extend(Some(plugin.clone()).filter(|name| !name.is_empty()));
            }
            (None, Some(_)) => files.entry(file).or_default().0 = true,
            _ => (),
        }
    }
    let files = files.into_iter().filter(|(_, (works, _))| !works);
    files
        .map(|(name, (_, needs))| Idle {
            name: name.into(),
            needs,
        })
        .collect()
}

fn types() -> Types {
    let name = |main| {
        let mut all = MAINS.iter();
        all.find(|(one, ..)| *one == main)
            .map(|(_, id, _)| id.to_string())
    };
    Types {
        mains: MAINS
            .iter()
            .map(|(main, id, name)| Type {
                id,
                name,
                top: ON_TOP.contains(main),
                of: Vec::new(),
                part_of: None,
                for_whom: None,
            })
            .collect(),
        styles: STYLES
            .iter()
            .map(|style| Type {
                id: style.id,
                name: style.name,
                top: false,
                of: style.of.iter().filter_map(|main| name(*main)).collect(),
                part_of: part_of(style.id),
                for_whom: suits::for_whom(style.id),
            })
            .collect(),
        tags: tags::names(),
    }
}

/// The mods with clothes that people can wear, in load order.
fn mods(
    game: &Game,
    kinds: &Kinds,
    races: &BTreeMap<Id, usize>,
    worn: &HashMap<&str, usize>,
) -> Vec<Mod> {
    let races: Vec<_> = races.keys().filter_map(|id| game.race(*id)).collect();
    let not_for_adults = not_for_adults(game);
    // Not for horses and dogs.
    let mut pieces: HashMap<&str, Vec<&Armor>> = HashMap::new();
    for armor in game.armors() {
        let mut races = races.iter();
        let home = game.home(armor.id);
        let home = home.filter(|_| races.any(|race| game.can_wear(race, armor)));
        if let Some(home) = home {
            pieces.entry(&home.name).or_default().push(armor);
        }
    }
    let mut outfits: HashMap<&str, usize> = HashMap::new();
    for outfit in game.outfits().filter(|outfit| can_give(game, outfit)) {
        let armors = outfit.items.iter().filter_map(|id| game.armor(*id));
        let armors: Vec<_> = armors.collect();
        let fits = |race: &&Race| armors.iter().all(|armor| game.can_wear(race, armor));
        let home = game.home(outfit.id);
        if let Some(home) = home.filter(|_| races.iter().any(fits)) {
            *outfits.entry(&home.name).or_default() += 1;
        }
    }
    let thing = |id: Id, owner: Option<String>| Thing {
        named: named(game, id),
        place: game.armor(id).map(|armor| place(armor.slots)),
        owner,
    };
    let only_women = |armor: &Armor| {
        let mut races = races.iter();
        races.any(|race| game.only_for_women(race, armor))
    };
    let plugins = game.plugins.iter().map(|plugin| &*plugin.name);
    let all = plugins.filter(|name| !same(name, PLUGIN)).map(|name| {
        let pieces = pieces.remove(name).unwrap_or_default();
        let pieces = to_combine(game, pieces);
        let is_body = |armor: &&&Armor| armor.slots & BODY != 0;
        let has_body = pieces.iter().any(|armor| is_body(&armor));
        // With shoes for all but no clothes, it still has nothing for men.
        let mut decide = pieces.iter().filter(|armor| !has_body || is_body(armor));
        let mut clothes: BTreeMap<Kind, Vec<Thing>> = BTreeMap::new();
        let stock = kinds.stock(name).cloned().unwrap_or_default();
        for id in stock
            .outfits
            .iter()
            .chain(&stock.bodies)
            .chain(&stock.parts)
        {
            let Some(kind) = kinds.kind(*id) else {
                continue;
            };
            let owner = match kinds.tag(*id).and_then(|tag| tag.owner) {
                Some(For::Some(at)) => Some(OWNERS[at].name.into()),
                Some(For::One(id)) => {
                    let one = game.adults().find(|npc| npc.id == id);
                    one.map(|npc| name_of(npc).into())
                }
                Some(For::Nobody) => Some("nobody by itself".into()),
                Some(For::Creatures) | None => None,
            };
            clothes.entry(kind).or_default().push(thing(*id, owner));
        }
        let is_own = OF_THE_GAME.iter().any(|own| same(own, name));
        let mut common = BTreeMap::new();
        let own = stock.bodies.iter().chain(&stock.parts);
        for id in own.filter(|id| is_own && kinds.is_common(game, **id)) {
            if let Some(kind) = kinds.kind(*id) {
                *common.entry(kind).or_default() += 1;
            }
        }
        for all in clothes.values_mut() {
            all.sort_by_cached_key(|one| {
                (
                    one.place.is_some_and(|place| place != "body"),
                    one.named.name.to_lowercase(),
                    one.named.id.clone(),
                )
            });
        }
        let names = |ids: &mut dyn Iterator<Item = &Id>| {
            let mut names: Vec<_> = ids.map(|id| thing(*id, None)).collect();
            names.sort_by_cached_key(|one| (one.named.name.to_lowercase(), one.named.id.clone()));
            names
        };
        let unsorted = kinds.unsure.get(name).into_iter().flatten();
        let unsorted = unsorted.map(|(why, ids)| (*why, names(&mut ids.iter())));
        let unsorted: BTreeMap<_, _> = unsorted.collect();
        Mod {
            name: name.into(),
            game: is_own,
            common,
            outfits: outfits.get(name).copied().unwrap_or(0),
            pieces: pieces.len(),
            has_body,
            only_women: !pieces.is_empty() && decide.all(|armor| only_women(armor)),
            worn: worn.get(name).copied().unwrap_or(0),
            not_for_adults: !is_own && not_for_adults.contains(name),
            clothes,
            unsorted,
            creatures: names(&mut stock.creatures.iter()),
            left_out: stock.left_out,
            unreadable: !name.is_ascii(),
        }
    });
    all.filter(|one| one.outfits + one.pieces > 0).collect()
}

/// The name of a piece, or of the first ones if the game picks one from a list.
pub fn piece(game: &Game, id: Id) -> String {
    const SHOWN: usize = 3;
    let things = game.things(id);
    let names = things.iter().take(SHOWN).map(|id| named(game, *id).name);
    let mut names: Vec<_> = names.collect();
    if things.len() > SHOWN {
        names.push(format!("{} more", things.len() - SHOWN));
    }
    if names.is_empty() {
        "nothing".into()
    } else {
        names.join(" or ")
    }
}

/// The most important place that a piece covers. The game has a bit for each, from 30 on.
pub fn place(slots: u32) -> &'static str {
    let places: [(&str, &[u32]); 8] = [
        ("body", &[32]),
        ("head", &[30, 31, 41, 42, 43, 44]),
        ("hands", &[33, 34]),
        ("feet", &[37, 38]),
        ("shield", &[39]),
        ("neck", &[35, 45]),
        ("ring", &[36]),
        // Mods use these two for cloaks and bags.
        ("back", &[46, 47]),
    ];
    let has = |(_, own): &&(&str, &[u32])| own.iter().any(|slot| slots & 1 << (slot - 30) != 0);
    places.iter().find(has).map_or("other", |(name, _)| name)
}
