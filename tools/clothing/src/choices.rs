//! What the user can choose from: people, and what they can wear.
use crate::combine::{BODY, PLUGIN, is_ours, to_combine};
use crate::everyone::everyone;
use crate::groups::GROUPS;
use crate::kinds::{self, Kind, Kinds};
use crate::person::{Adults, Person, same};
use crate::rules::{
    Groups, Named, Others, can_give, given, in_parallel, is_no_piece, is_somebody, is_unfit, named,
};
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
}

impl From<Named> for Choice {
    fn from(named: Named) -> Self {
        Self {
            named,
            editor_id: None,
            npcs: None,
            pieces: None,
            place: None,
        }
    }
}

/// People that everybody knows by a name, in the order in which their rules should stand.
#[derive(Serialize)]
struct Group {
    name: &'static str,
    npcs: usize,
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
    /// How many clothes it has of each kind.
    kinds: BTreeMap<Kind, usize>,
    /// Why other clothes have no kind, and how many. A rule for all mods does not give them.
    unsure: BTreeMap<&'static str, usize>,
    /// The same, one by one. `picture` draws them.
    clothes: BTreeMap<Kind, Vec<Named>>,
    unsorted: BTreeMap<&'static str, Vec<Named>>,
    /// What a rule can name beside clothes, to go over them. Nobody gets one by itself.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cloaks: Vec<Named>,
}

#[derive(Serialize)]
pub struct Choices {
    /// Rules that dress everybody in a group with what the mods have.
    everyone: Vec<Value>,
    groups: Vec<Group>,
    mods: Vec<Mod>,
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
    /// The plugins that its clothes come from.
    wears: BTreeSet<&'a str>,
}

/// The plugins that a thing and all that is in it come from.
fn homes(game: &Game, thing: Id) -> BTreeSet<&str> {
    let items = game.outfit(thing).map_or(vec![thing], |o| o.items.clone());
    let things = items.iter().flat_map(|id| game.things(*id));
    let homes = things.chain([thing]).filter_map(|id| game.home(id));
    homes.map(|home| &*home.name).collect()
}

/// The same of all outfits.
fn homes_of(game: &Game) -> HashMap<Id, BTreeSet<&str>> {
    let outfits = game.outfits().map(|outfit| outfit.id);
    outfits.map(|id| (id, homes(game, id))).collect()
}

/// The plugins that the clothes of this person come from, or may come from.
fn wears<'a>(
    game: &'a Game,
    others: &Others,
    adults: &Adults,
    homes_of: &HashMap<Id, BTreeSet<&'a str>>,
    person: &Person,
) -> BTreeSet<&'a str> {
    let own = person.inventory.iter().filter_map(|npc| npc.outfit);
    let given = given(game, others, adults, person.npc);
    let given = given.iter().map(|given| given.thing);
    let homes = own.chain(given).map(|id| match homes_of.get(&id) {
        Some(homes) => homes.clone(),
        None => homes(game, id),
    });
    // Many followers carry their clothes and have no outfit.
    let carried = person.inventory.iter().flat_map(|npc| &npc.carries);
    let carried = carried.filter(|id| game.armor(**id).is_some());
    let carried = carried.filter_map(|id| Some(&*game.home(*id)?.name));
    homes.flatten().chain(carried).collect()
}

/// The plugins with something that somebody wears.
pub fn worn<'a>(game: &'a Game, others: &Others, adults: &Adults) -> HashSet<&'a str> {
    let homes_of = homes_of(game);
    let all: Vec<_> = adults.values().copied().collect();
    let worn = in_parallel(&all, |npc| {
        let person = Person::new(game, adults, npc, None);
        match is_somebody(&person) {
            true => wears(game, others, adults, &homes_of, &person),
            false => BTreeSet::new(),
        }
    });
    worn.into_iter().flatten().collect()
}

/// Only what fits an adult: no outfits for children, and no factions with nobody to dress.
pub fn choices(game: &Game, others: &Others) -> Choices {
    let adults: Adults = game.adults().map(|npc| (npc.id, npc)).collect();
    let groups = Groups::new(game);
    let homes_of = homes_of(game);
    let all: Vec<_> = game.adults().collect();
    let known = in_parallel(&all, |npc| {
        let person = Person::new(game, &adults, npc, None);
        if !is_somebody(&person) {
            return None;
        }
        Some(Known {
            wears: wears(game, others, &adults, &homes_of, &person),
            home: game.home(npc.id).map(|home| &*home.name),
            factions: person.factions(),
            races: person.races(game).iter().map(|race| race.id).collect(),
            group: groups.first(&person),
            npc: Choice {
                editor_id: Some(npc.editor_id.clone()),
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
    for known in known.into_iter().flatten() {
        for faction in known.factions {
            *factions.entry(faction).or_default() += 1;
        }
        for race in known.races {
            *races.entry(race).or_default() += 1;
        }
        if let Some(group) = known.group {
            *in_group.entry(group).or_default() += 1;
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
        Some(Group { name, npcs })
    });
    let groups = groups.collect();
    let mods = mods(game, &races, &worn);
    let outfits = game
        .outfits()
        .filter(|outfit| is_unfit(game, outfit).is_none() && !is_ours(game, outfit.id));
    let mut outfits: Vec<_> = outfits
        .map(|outfit| Choice {
            pieces: Some(outfit.items.iter().map(|id| piece(game, *id)).collect()),
            ..named(game, outfit.id).into()
        })
        .collect();
    let armors = game.armors().map(|armor| (armor.id, place(armor.slots)));
    let weapons = game.weapons().map(|weapon| (weapon.id, "weapon"));
    let pieces = armors.chain(weapons);
    let mut pieces: Vec<_> = pieces
        .filter(|(id, _)| is_no_piece(game, *id).is_none())
        .map(|(id, place)| Choice {
            place: Some(place),
            ..named(game, id).into()
        })
        .collect();
    pieces.sort_by_key(|choice| (choice.place, choice.named.name.to_lowercase()));
    outfits.sort_by_key(|choice| choice.named.name.to_lowercase());
    npcs.sort_by_key(|choice| choice.named.name.to_lowercase());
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
        all.sort_by_key(|choice| choice.named.name.to_lowercase());
        all
    };
    Choices {
        everyone: everyone(),
        groups,
        mods,
        outfits,
        pieces,
        factions: counted(factions, &|id| Some(game.other(id)?.editor_id.clone())),
        races: counted(races, &|id| Some(game.race(id)?.editor_id.clone())),
        npcs,
        plugins,
    }
}

/// The mods with clothes that people can wear, in load order.
fn mods(game: &Game, races: &BTreeMap<Id, usize>, worn: &HashMap<&str, usize>) -> Vec<Mod> {
    let kinds = Kinds::read(game, &BTreeMap::new());
    let races: Vec<_> = races.keys().filter_map(|id| game.race(*id)).collect();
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
        let is_whole = |id: &&Id| game.armor(**id).is_none_or(|armor| armor.slots & BODY != 0);
        let names = |ids: &mut dyn Iterator<Item = &Id>| {
            let mut names: Vec<_> = ids.map(|id| named(game, *id)).collect();
            names.sort_by_cached_key(|thing| (thing.name.to_lowercase(), thing.id.clone()));
            names
        };
        let of_kind = |kind: &Kind| {
            let stock = kinds.stock(name, *kind)?;
            let all = stock.outfits.iter().chain(&stock.pieces);
            Some((*kind, names(&mut all.filter(is_whole))))
        };
        let clothes = kinds::ALL.iter().filter_map(of_kind);
        let clothes: BTreeMap<_, _> = clothes.filter(|(_, all)| !all.is_empty()).collect();
        let unsorted = kinds.unsure.get(name).into_iter().flatten();
        let unsorted = unsorted.map(|(why, ids)| (*why, names(&mut ids.iter())));
        let unsorted: BTreeMap<_, _> = unsorted.collect();
        let cloaks = pieces.iter().filter(|armor| kinds.is_cloak(game, armor));
        let cloaks = names(&mut cloaks.map(|armor| &armor.id));
        Mod {
            name: name.into(),
            game: kinds::OF_THE_GAME.iter().any(|own| same(own, name)),
            outfits: outfits.get(name).copied().unwrap_or(0),
            pieces: pieces.len(),
            has_body,
            only_women: !pieces.is_empty() && decide.all(|armor| only_women(armor)),
            worn: worn.get(name).copied().unwrap_or(0),
            kinds: clothes
                .iter()
                .map(|(kind, all)| (*kind, all.len()))
                .collect(),
            unsure: unsorted
                .iter()
                .map(|(why, all)| (*why, all.len()))
                .collect(),
            clothes,
            unsorted,
            cloaks,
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
fn place(slots: u32) -> &'static str {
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
