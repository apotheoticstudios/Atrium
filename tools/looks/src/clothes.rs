//! Which clothing cannot follow another shape of the body, because its mesh has no morphs.
use crate::files::{Files, Place, below};
use crate::nif;
use crate::rules::in_parallel;
use atrium_plugins::{Armor, Game, Id, Npc, Part};
use shared::person::{Adults, Person, all, any, each};
use shared::skypatcher;
use shared::spid::{self, Line, What};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io;

/// Clothing with this slot, 32, takes the place of the body.
const BODY: u32 = 1 << 2;

/// The bodies of all who have none of their own.
const OF_ALL: &str = "meshes\\actors\\character\\character assets";
const NAMES: [&str; 4] = [
    "femalebody_0.nif",
    "femalebody_1.nif",
    "malebody_0.nif",
    "malebody_1.nif",
];

#[derive(Default)]
pub struct Clothes {
    /// Those with a shape who can wear clothing that has no morphs.
    pub people: usize,
    /// These pieces, and how many of them can wear each. The most come first.
    pub stiff: Vec<(String, usize)>,
    /// Lines of our own tool for clothing that do not fit the mods any more.
    pub old: usize,
}

/// The rules of all mods for clothing, and our own.
struct Rules {
    spid: Vec<Line>,
    skypatcher: Vec<skypatcher::Line>,
}

/// The outfits that somebody has or may have before SPID gives any: those of SkyPatcher by the
/// rules of all mods, else their own.
fn before_spid(
    game: &Game,
    adults: &Adults,
    lines: &[skypatcher::Line],
    person: &Person,
) -> BTreeSet<(What, Id)> {
    let mut outfits = BTreeSet::new();
    let own = person.inventory.iter().filter_map(|from| from.outfit);
    let own = own.map(|outfit| (What::Outfit, outfit));
    // Those who bring the outfit. The game may pick another one, so what they get is not sure.
    let others = person.inventory.iter();
    let others = others.map(|from| Person::new(game, adults, from, None));
    let others: Vec<_> = others.collect();
    let mut decided = [false; 2];
    // Each line changes the NPC again, so the last one counts.
    for line in lines.iter().rev() {
        let of_others = others.iter().map(|person| line.fits(game, person));
        let of_others = of_others.map(|fits| fits.filter(|fits| !fits));
        let fits = any(of_others.chain([line.fits(game, person)]));
        for (what, outfit) in line.gives.iter().filter(|_| fits != Some(false)) {
            if !decided[*what as usize] {
                outfits.insert((*what, *outfit));
                decided[*what as usize] = fits == Some(true);
            }
        }
    }
    if !decided[What::Outfit as usize] {
        outfits.extend(own);
    }
    outfits
}

/// The outfits and single things that somebody wears or may wear: what SPID gives by the rules of
/// all mods and our own, else what they have without it.
fn things(game: &Game, adults: &Adults, rules: &Rules, npc: &Npc) -> BTreeSet<Id> {
    let mut person = Person::new(game, adults, npc, None);
    let before = before_spid(game, adults, &rules.skypatcher, &person);
    let has_outfit = before.iter().any(|(what, _)| *what == What::Outfit);
    let lines = &rules.spid;
    spid::give_keywords(lines, game, &mut person);
    let races = person.races(game);
    let fits_race = |armor: &Armor| each(&races, |race| game.can_wear(race, armor));
    // SPID refuses an outfit if the race has no mesh for one of its pieces.
    let can_wear = |thing| match game.outfit(thing) {
        Some(outfit) => {
            let armors = outfit.items.iter().filter_map(|id| game.armor(*id));
            all(armors.map(fits_race))
        }
        None => Some(true),
    };
    let mut things = BTreeSet::new();
    // By day, by night and single pieces. It also gives no outfit to somebody without one.
    let mut decided = [!has_outfit, false, false];
    for line in lines {
        let Some((what, thing)) = line.gives.filter(|(what, _)| !decided[*what as usize]) else {
            continue;
        };
        let fits = match line.fits(game, &person).0 {
            Some(false) => continue,
            fits => all([fits, can_wear(thing)]),
        };
        if fits != Some(false) {
            things.insert(thing);
            // Of outfits the first line that fits counts, and all of pieces.
            decided[what as usize] = fits == Some(true) && what != What::Piece;
        }
    }
    let before = before.iter().filter(|(what, _)| !decided[*what as usize]);
    things.extend(before.map(|(_, outfit)| *outfit));
    things
}

/// The pieces of an outfit for the body, each with its meshes.
type Worn = BTreeMap<Id, BTreeSet<String>>;

/// `people` are those who get a shape.
pub fn check(game: &Game, files: &Files, people: &[&Npc]) -> io::Result<Clothes> {
    // Many have the same outfit, and it can have hundreds of pieces to pick from.
    let mut outfits: BTreeMap<_, (Worn, usize)> = BTreeMap::new();
    let rules = Rules {
        spid: spid::read(game, &files.data, true)?,
        skypatcher: skypatcher::read(game, &files.data)?,
    };
    let adults: Adults = game.adults().map(|npc| (npc.id, npc)).collect();
    let dressed = in_parallel(people, |npc| {
        let looks = game.sources(npc, Part::Traits).into_iter();
        let looks = looks.filter_map(|from| Some((from.race?, from.female)));
        let looks: BTreeSet<_> = looks.collect();
        (things(game, &adults, &rules, npc), looks)
    });
    for (worn, looks) in dressed {
        let new = || (worn_by(game, &worn, &looks), 0);
        let (_, count) = outfits
            .entry((worn.clone(), looks.clone()))
            .or_insert_with(new);
        *count += 1;
    }
    let meshes = outfits.values().flat_map(|(worn, _)| worn.values());
    let stiff = without_morphs(files, meshes.flatten().cloned().collect())?;
    let ours = |line: &&Line| {
        [spid::FIRST, spid::LAST]
            .iter()
            .any(|file| line.place.starts_with(file))
    };
    let mut clothes = Clothes {
        old: rules
            .spid
            .iter()
            .filter(ours)
            .filter(|line| line.gives.is_none())
            .count(),
        ..Clothes::default()
    };
    let mut wearers: HashMap<Id, usize> = HashMap::new();
    for (worn, count) in outfits.values() {
        let is_stiff = |meshes: &BTreeSet<String>| meshes.iter().any(|m| stiff.contains(m));
        let pieces = worn.iter().filter(|(_, meshes)| is_stiff(meshes));
        let pieces: Vec<_> = pieces.map(|(piece, _)| *piece).collect();
        if !pieces.is_empty() {
            clothes.people += count;
        }
        for piece in pieces {
            *wearers.entry(piece).or_default() += count;
        }
    }
    let name = |id| match game.armor(id) {
        Some(armor) if !armor.editor_id.is_empty() => armor.editor_id.clone(),
        _ => game.text_id(id),
    };
    let wearers = wearers.into_iter().map(|(id, count)| (name(id), count));
    clothes.stiff = wearers.collect();
    clothes
        .stiff
        .sort_by(|(a, more), (b, less)| less.cmp(more).then(a.cmp(b)));
    Ok(clothes)
}

/// Those of the meshes that cannot change their shape.
fn without_morphs(files: &Files, meshes: BTreeSet<String>) -> io::Result<HashSet<String>> {
    let mut stiff = HashSet::new();
    let mut of_mods = BTreeSet::new();
    for mesh in meshes {
        match files.place(&mesh) {
            // Those of the game have no morphs.
            Place::Game => _ = stiff.insert(mesh),
            Place::Loose | Place::Archive => _ = of_mods.insert(mesh),
            Place::Nowhere => (),
        }
    }
    files.read_all(&of_mods, |name, mesh| {
        let morphs = nif::read(mesh).map(|mesh| mesh.morphs);
        let follows = |file: String| !files.is_missing(&below("meshes", &file));
        // What cannot be read is not known.
        if morphs.is_some_and(|morphs| !morphs.is_some_and(follows)) {
            stiff.insert(name.to_owned());
        }
    })?;
    Ok(stiff)
}

/// Adults with a body of their own that cannot change its shape, as many followers from mods have.
/// Most bring a skin for it too.
pub fn own_bodies(game: &Game, files: &Files) -> io::Result<HashSet<Id>> {
    let mut bodies: BTreeMap<String, HashSet<Id>> = BTreeMap::new();
    for npc in game.adults() {
        for from in game.sources(npc, Part::Traits) {
            let (Some(skin), Some(race)) = (from.skin, from.race) else {
                continue;
            };
            let worn = worn_by(game, &[skin].into(), &[(race, from.female)].into());
            for mesh in worn.into_values().flatten() {
                let (folder, name) = mesh.rsplit_once('\\').unwrap_or_default();
                // The hands and feet of a skin have meshes too.
                let is_of_all = folder == OF_ALL && NAMES.contains(&name);
                let is_own = name.contains("body") && !is_of_all;
                if is_own {
                    bodies.entry(mesh).or_default().insert(npc.id);
                }
            }
        }
    }
    let stiff = without_morphs(files, bodies.keys().cloned().collect())?;
    let people = stiff.iter().flat_map(|mesh| &bodies[mesh]);
    Ok(people.copied().collect())
}

/// `things` are outfits and single pieces.
fn worn_by(game: &Game, things: &BTreeSet<Id>, looks: &BTreeSet<(Id, bool)>) -> Worn {
    let items = things.iter().flat_map(|id| match game.outfit(*id) {
        Some(outfit) => &outfit.items[..],
        None => std::slice::from_ref(id),
    });
    let mut worn = Worn::new();
    for id in items.flat_map(|item| game.things(*item)) {
        let Some(armor) = game.armor(id).filter(|armor| armor.slots & BODY != 0) else {
            continue;
        };
        for (race, female) in looks {
            if let Some(race) = game.race(*race) {
                let meshes = game.meshes(race, armor, *female).into_iter();
                let meshes = meshes.map(|mesh| below("meshes", mesh));
                worn.entry(id).or_default().extend(meshes);
            }
        }
    }
    worn
}
