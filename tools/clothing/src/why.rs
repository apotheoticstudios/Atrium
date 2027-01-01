//! Why an NPC wears what it wears, from the rules of all mods and our own.
use crate::person::{Adults, Fits, Person, same};
use crate::rules::{Given, Named, Others, by_skypatcher, by_spid, named, sources};
use crate::spid::What;
use crate::tags::{self, Names, Said, Tags};
use atrium_plugins::{Game, Id};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};

#[derive(Serialize)]
pub struct Why {
    #[serde(flatten)]
    npc: Named,
    editor_id: String,
    /// What they are, and what says so.
    tags: Tags,
    /// All that there are, to choose others.
    all_tags: Names,
    /// The first one that is sure counts. Those before it win in some games or places.
    day: Vec<Reason>,
    /// The same for the night. Empty if no mod gives something for it.
    night: Vec<Reason>,
    /// All of these add up.
    pieces: Vec<Reason>,
}

#[derive(Serialize)]
struct Reason {
    gives: Named,
    place: String,
    sure: bool,
    /// Of 100, if only the dice of SPID decide.
    #[serde(skip_serializing_if = "Option::is_none")]
    chance: Option<f32>,
}

/// `name` is an ID, an EditorID, or the name that the game shows. Many can have the same one.
/// `said` is what the user has said about people.
pub fn why(
    game: &Game,
    others: &Others,
    name: &str,
    said: &HashMap<Id, Said>,
) -> Result<Vec<Why>, String> {
    let adults: Adults = game.adults().map(|npc| (npc.id, npc)).collect();
    let person = |npc| Person::new(game, &adults, npc, None);
    let mut found: Vec<_> = match game.find(name).and_then(|id| adults.get(&id)) {
        Some(npc) => vec![person(npc)],
        None => {
            let all = adults.values().map(|npc| person(npc));
            all.filter(|person| same(person.name(), name)).collect()
        }
    };
    if found.is_empty() {
        return Err(format!(
            "Nobody who is surely an adult has the name {name}."
        ));
    }
    found.sort_by_key(|person| person.npc.id);
    let all = found.into_iter();
    Ok(all
        .map(|person| of(game, &adults, others, person, said))
        .collect())
}

/// What somebody has on by day and by night, and the pieces that add up to it. Of the first two, the
/// first one that is sure counts, and it is the last one here. Those before it may win.
pub fn gets<'a>(
    game: &Game,
    adults: &Adults,
    others: &'a Others,
    person: &mut Person,
) -> [Vec<Given<'a>>; 3] {
    let sources = sources(game, adults, person);
    // Of SkyPatcher the last line counts, because each one changes the NPC again.
    let mut skypatcher = by_skypatcher(game, others, person, &sources);
    skypatcher.reverse();
    let spid = by_spid(game, others, person);
    let own: BTreeSet<Id> = person
        .inventory
        .iter()
        .filter_map(|npc| npc.outfit)
        .collect();
    let own = own.iter().map(|id| Given {
        what: What::Outfit,
        thing: *id,
        fits: person.wears(*id),
        chance: None,
        place: "the NPC itself",
    });
    let before: Vec<Given> = skypatcher.into_iter().chain(own).collect();

    let first = |what: What| -> Vec<Given> {
        let is = |given: &&Given| given.what == what;
        // SPID gives an outfit only in place of another.
        if what == What::Outfit && !before.iter().any(|given| is(&given)) {
            return Vec::new();
        }
        let all = spid.iter().chain(&before).filter(is);
        let mut decided: Fits = None;
        let until_sure = all.take_while(|given| {
            let go_on = decided.is_none();
            decided = given.fits;
            go_on
        });
        until_sure.copied().collect()
    };
    let pieces = spid.iter().filter(|given| given.what == What::Piece);
    [
        first(What::Outfit),
        first(What::Sleep),
        pieces.copied().collect(),
    ]
}

fn of(
    game: &Game,
    adults: &Adults,
    others: &Others,
    mut person: Person,
    said: &HashMap<Id, Said>,
) -> Why {
    let [day, night, pieces] = gets(game, adults, others, &mut person).map(|all| {
        let reasons = all.iter().map(|given| Reason {
            gives: named(game, given.thing),
            place: given.place.to_string(),
            sure: given.fits == Some(true),
            chance: given.chance,
        });
        reasons.collect()
    });
    Why {
        npc: Named {
            id: game.text_id(person.npc.id),
            name: person.name().into(),
        },
        editor_id: person.npc.editor_id.clone(),
        tags: tags::of(game, &person, said.get(&person.npc.id)),
        all_tags: tags::names(),
        day,
        night,
        pieces,
    }
}
