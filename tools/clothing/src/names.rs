//! What the things of each mesh are in the game, and who has them on. The files of the outfit builder
//! only have the names that their makers gave them.
use crate::fit::key;
use crate::kinds::{For, Kinds, is_clothes, name_of};
use crate::person::{Adults, Person, several_records};
use crate::rules::{Others, in_parallel, is_no_piece, is_placeholder, is_somebody};
use crate::suits;
use crate::types::OWNERS;
use crate::why::gets;
use atrium_plugins::{Game, Id};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Serialize)]
pub struct Thing<'a> {
    name: &'a str,
    /// Like `Heavy armor` and `Bandit`. Empty if nothing says it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    kind: Vec<&'static str>,
    /// Who gets it by itself, such as "Only for cooks". Nothing if everybody does.
    #[serde(rename = "for", skip_serializing_if = "Option::is_none")]
    for_whom: Option<String>,
    /// How many have it on, or may by chance.
    people: usize,
}

/// By the mesh, which is named as the outfit builder does. Of several things with the same one, the
/// first one without magic.
pub fn names<'a>(game: &'a Game, others: &Others) -> BTreeMap<String, Thing<'a>> {
    let kinds = Kinds::read(game, &BTreeMap::new());
    let worn = worn(game, others);
    let is_one = |id| is_no_piece(game, id).is_none();
    let all = game.armors().filter(|armor| !armor.name.is_empty());
    let all = all.filter(|armor| is_one(armor.id) && is_clothes(game, armor));
    let mut all: Vec<_> = all.collect();
    all.sort_by_key(|armor| (armor.enchanted, armor.id));
    let mut names = BTreeMap::new();
    for armor in all {
        for mesh in game.all_meshes(armor) {
            let mesh = key(mesh);
            let people = worn.get(&mesh).copied().unwrap_or(0);
            names.entry(mesh).or_insert_with(|| Thing {
                name: &armor.name,
                kind: kinds.kind(armor.id).map_or(Vec::new(), |kind| kind.names()),
                for_whom: for_whom(game, &kinds, armor.id),
                people,
            });
        }
    }
    names
}

fn for_whom(game: &Game, kinds: &Kinds, thing: Id) -> Option<String> {
    let tag = kinds.tag(thing)?;
    let owner = match tag.owner {
        Some(For::Some(at)) => Some(OWNERS[at].name),
        Some(For::One(id)) => game.adults().find(|npc| npc.id == id).map(name_of),
        _ => None,
    };
    let style = || suits::for_whom(tag.kind.ok()?.style?);
    owner
        .map(|owner| format!("Made for {owner}"))
        .or_else(style)
}

/// How many people have each mesh on. Somebody with several records is one of them.
fn worn(game: &Game, others: &Others) -> HashMap<String, usize> {
    let adults: Adults = game.adults().map(|npc| (npc.id, npc)).collect();
    let all: Vec<_> = game.adults().collect();
    let records = several_records(game, all.iter().copied());
    let worn = in_parallel(&all, |npc| {
        let mut person = Person::new(game, &adults, npc, None);
        if is_placeholder(game, npc) || !is_somebody(game, &person) {
            return HashSet::new();
        }
        let [day, _, pieces] = gets(game, &adults, others, &mut person);
        let mut things: Vec<_> = day.iter().chain(&pieces).map(|given| given.thing).collect();
        // Many followers carry their clothes and have no outfit.
        if day.is_empty() {
            things.extend(person.carries().map(|(id, _)| id));
        }
        let (races, woman) = (person.races(game), person.is_female());
        let items = things.iter().flat_map(|id| match game.outfit(*id) {
            Some(outfit) => outfit.items.clone(),
            None => vec![*id],
        });
        let items = items.flat_map(|id| game.things(id));
        let armors = items.filter_map(|id| game.armor(id));
        let meshes = armors.flat_map(|armor| {
            let sexes = [false, true].into_iter();
            let sexes = sexes.filter(|sex| woman.is_none_or(|woman| woman == *sex));
            let meshes = sexes.flat_map(|sex| {
                let own = races
                    .iter()
                    .flat_map(move |race| game.meshes(race, armor, sex));
                own.map(key).collect::<Vec<_>>()
            });
            meshes.collect::<Vec<_>>()
        });
        meshes.collect()
    });
    let one = |id: Id| records.get(&id).and_then(|all| all.iter().min()).copied();
    let all = all.iter().zip(worn).flat_map(|(npc, worn)| {
        let who = one(npc.id).unwrap_or(npc.id);
        worn.into_iter().map(move |mesh| (mesh, who))
    });
    let mut count = HashMap::new();
    for (mesh, _) in all.collect::<HashSet<_>>() {
        *count.entry(mesh).or_default() += 1;
    }
    count
}
