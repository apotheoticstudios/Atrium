//! An NPC as it stands in the game, after it has taken parts from its template.
use atrium_plugins::{Game, Id, Npc, Part, Race};
use std::collections::{HashMap, HashSet};

/// Who can follow the player, and who does now. Their factions in the game itself.
const FOLLOWERS: [Id; 2] = [Id(0x5C84D), Id(0x5C84E)];
/// More with the same name are different people, such as bandits.
const RECORDS_OF_ONE: usize = 5;

/// If somebody with the factions of one of these can follow the player, now or later: the game has
/// those who only become one in the same factions, with a rank below zero. A mod can make a
/// follower of anybody else, and nobody sees that before.
pub fn can_follow(npcs: &[&Npc]) -> Fits {
    each(npcs, |npc| {
        let mut factions = npc.factions.iter().chain(&npc.later_factions);
        factions.any(|id| FOLLOWERS.contains(id))
    })
}

/// For each record of a person who has several, all of them. Ulfric has one for the city, one
/// for the battle and one for Sovngarde.
// shortcut: goes by the name, so two people of the same name can be taken for one. They then only
// share a look, and what the user says about one of them.
pub fn several_records<'a>(
    game: &'a Game,
    npcs: impl Iterator<Item = &'a Npc>,
) -> HashMap<Id, Vec<Id>> {
    let mut by_name: HashMap<_, Vec<_>> = HashMap::new();
    for npc in npcs {
        let is_female = each(&game.sources(npc, Part::Traits), |npc| npc.female);
        if let ([base], Some(is_female)) = (&*game.sources(npc, Part::Base), is_female)
            && !base.name.is_empty()
        {
            let records = by_name.entry((base.name.to_lowercase(), is_female));
            records.or_default().push((npc.id, base.unique));
        }
    }
    let mut all_of = HashMap::new();
    for records in by_name.values() {
        let is_one = records.iter().any(|(_, unique)| *unique);
        if is_one && (2..=RECORDS_OF_ONE).contains(&records.len()) {
            let ids: Vec<_> = records.iter().map(|(id, _)| *id).collect();
            all_of.extend(ids.iter().map(|id| (*id, ids.clone())));
        }
    }
    all_of
}

/// `None` is "maybe": it depends on chance, or on something that is only known in the game.
pub type Fits = Option<bool>;

pub fn all(parts: impl IntoIterator<Item = Fits>) -> Fits {
    let mut result = Some(true);
    for part in parts {
        match part {
            Some(true) => (),
            Some(false) => return part,
            None => result = None,
        }
    }
    result
}

pub fn any(parts: impl IntoIterator<Item = Fits>) -> Fits {
    let not = |fits: Fits| fits.map(|fits| !fits);
    not(all(parts.into_iter().map(not)))
}

pub fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
        || !(a.is_ascii() && b.is_ascii()) && a.to_lowercase() == b.to_lowercase()
}

/// All NPCs that rules can be about.
pub type Adults<'a> = HashMap<Id, &'a Npc>;

pub struct Person<'a> {
    pub npc: &'a Npc,
    /// Who it is for our rules: itself and the one that is picked, or may be picked.
    pub who: Vec<(Id, Fits)>,
    /// How SPID knows it: itself, what it was picked from, and its template.
    pub ids: Vec<Id>,
    /// What SPID can find with an ID, and is on this one: itself, its race, factions and so on.
    is: HashMap<Id, Fits>,
    /// The name, EditorIDs and keywords, in lower case.
    called: HashMap<String, Fits>,
    /// The keywords that SPID gives, in lower case.
    pub given: HashMap<String, Fits>,
    // Several if the game picks one by chance.
    pub traits: Vec<&'a Npc>,
    pub base: Vec<&'a Npc>,
    pub stats: Vec<&'a Npc>,
    pub factions: Vec<&'a Npc>,
    pub inventory: Vec<&'a Npc>,
    /// For each of `factions`, those with a rank below zero that count.
    later: Vec<Vec<Id>>,
}

/// The war can bring others to these jobs. Until then only those who rule have them, though the
/// game has all of them in the faction, with a rank below zero.
const AT_COURT: [&str; 3] = ["JobJarlFaction", "JobStewardFaction", "JobHousecarlFaction"];

/// The factions in which somebody has a rank below zero. All jarls and priests have their job like
/// that.
pub fn later_factions(game: &Game, npc: &Npc) -> Vec<Id> {
    let is = |id: &Id, name: &str| {
        game.other(*id)
            .is_some_and(|one| same(&one.editor_id, name))
    };
    let rules = npc.factions.iter().any(|id| is(id, "GovRuling"));
    let counts = |id: &&Id| rules || !AT_COURT.iter().any(|name| is(id, name));
    npc.later_factions.iter().filter(counts).copied().collect()
}

/// If something is true for all of them, for none, or it depends.
pub fn each<T>(parts: &[T], test: impl Fn(&T) -> bool) -> Fits {
    let count = parts.iter().filter(|part| test(part)).count();
    match count {
        0 => Some(false),
        _ if count == parts.len() => Some(true),
        _ => None,
    }
}

impl<'a> Person<'a> {
    /// `pick` is the one that the game has picked, if the NPC has a list behind its template.
    pub fn new(game: &'a Game, adults: &Adults<'a>, npc: &'a Npc, pick: Option<&'a Npc>) -> Self {
        let from = |part| game.sources_with(npc, part, pick);
        let ids: Vec<_> = [Some(npc.id), pick.map(|p| p.id), npc.template]
            .into_iter()
            .flatten()
            .collect();
        let picks = if pick.is_none() {
            game.picks(npc)
        } else {
            Vec::new()
        };
        let sure = [npc.id].into_iter().chain(pick.map(|pick| pick.id));
        let maybe = picks.iter().map(|pick| (pick.id, None));
        let mut person = Self {
            npc,
            who: sure.map(|id| (id, Some(true))).chain(maybe).collect(),
            is: picks.iter().map(|npc| (npc.id, None)).collect(),
            called: HashMap::new(),
            given: HashMap::new(),
            traits: from(Part::Traits),
            base: from(Part::Base),
            stats: from(Part::Stats),
            later: from(Part::Factions)
                .iter()
                .map(|npc| later_factions(game, npc))
                .collect(),
            factions: from(Part::Factions),
            inventory: from(Part::Inventory),
            ids: ids.clone(),
        };
        for (parts, has) in [
            (
                &person.traits,
                (|npc| vec![npc.race, npc.voice, npc.skin]) as fn(&Npc) -> _,
            ),
            (&person.stats, |npc| vec![npc.class]),
            (&person.inventory, |npc| vec![npc.outfit]),
            (&person.factions, |npc| {
                npc.factions.iter().copied().map(Some).collect()
            }),
        ] {
            let all: Vec<HashSet<_>> = parts
                .iter()
                .map(|npc| has(npc).into_iter().collect())
                .collect();
            for id in all.iter().flatten() {
                let has = each(&all, |all| all.contains(id));
                person.is.extend(id.map(|id| (id, has)));
            }
        }
        person.is.extend(ids.iter().map(|id| (*id, Some(true))));
        for id in ids.iter().filter_map(|id| adults.get(id)) {
            person.call(&id.editor_id, Some(true));
        }
        for npc in picks {
            person.call(&npc.editor_id, None);
        }
        for npc in &person.base.clone() {
            person.call(
                &npc.name,
                each(&person.base, |other| other.name == npc.name),
            );
        }
        let races = person.races(game);
        let races: Vec<HashSet<_>> = races.iter().map(|r| r.keywords.iter().collect()).collect();
        let own = from(Part::Keywords);
        let own: Vec<HashSet<_>> = own.iter().map(|n| n.keywords.iter().collect()).collect();
        for id in races.iter().chain(&own).flatten() {
            if let Some(keyword) = game.other(**id) {
                let has = any([
                    each(&races, |all| all.contains(id)),
                    each(&own, |all| all.contains(id)),
                ]);
                person.call(&keyword.editor_id, has);
            }
        }
        person
    }

    fn call(&mut self, name: &str, fits: Fits) {
        if !name.is_empty() {
            let name = name.to_lowercase();
            let before = self.is_called(&name);
            self.called.insert(name, any([before, fits]));
        }
    }

    /// The name, an EditorID or a keyword, in lower case.
    pub fn is_called(&self, name: &str) -> Fits {
        let is = |names: &HashMap<_, _>| names.get(name).copied().unwrap_or(Some(false));
        any([is(&self.called), is(&self.given)])
    }

    /// Only a part of it, but not of the keywords that SPID gives.
    pub fn is_called_like(&self, part: &str) -> Fits {
        let names = self.called.iter().filter(|(name, _)| name.contains(part));
        any(names.map(|(_, fits)| *fits))
    }

    pub fn is_from(&self, game: &Game, plugin: &str) -> bool {
        let mut homes = self.ids.iter().filter_map(|id| game.home(*id));
        homes.any(|home| home.name == plugin)
    }

    pub fn is_female(&self) -> Fits {
        each(&self.traits, |npc| npc.female)
    }

    pub fn is_unique(&self) -> Fits {
        each(&self.base, |npc| npc.unique)
    }

    pub fn can_follow(&self) -> Fits {
        can_follow(&self.factions)
    }

    /// What the trait T of SPID asks for.
    pub fn is_teammate(&self) -> Fits {
        match self.has(FOLLOWERS[0], Some(false)) {
            Some(false) if self.can_follow() != Some(false) => None,
            sure => sure,
        }
    }

    pub fn factions(&self) -> HashSet<Id> {
        let all = self.factions.iter().flat_map(|npc| &npc.factions);
        all.copied().collect()
    }

    pub fn wears(&self, outfit: Id) -> Fits {
        each(&self.inventory, |npc| npc.outfit == Some(outfit))
    }

    /// The outfit that it has without any rule. SPID gives none to somebody without one.
    pub fn outfit(&self) -> Option<Id> {
        self.inventory.iter().find_map(|npc| npc.outfit)
    }

    /// What it has with it besides the outfit, also what the game may pick for that.
    pub fn carries(&self) -> impl Iterator<Item = (Id, Fits)> {
        let things: HashSet<_> = self.inventory.iter().flat_map(|npc| &npc.carries).collect();
        let has = |id: &Id| each(&self.inventory, |npc| npc.carries.contains(id));
        things.into_iter().map(move |id| (*id, has(id)))
    }

    pub fn races(&self, game: &'a Game) -> Vec<&'a Race> {
        let races = self.traits.iter().filter_map(|npc| game.race(npc.race?));
        races.collect()
    }

    /// The name in the game, or the EditorID if the name is not known.
    pub fn name(&self) -> &str {
        let name = self.base.first().map_or("", |npc| &npc.name);
        if name.is_empty() {
            &self.npc.editor_id
        } else {
            name
        }
    }

    /// Anything that SPID can look for with an ID. `unless` is what `without` says about it.
    pub fn has(&self, id: Id, unless: Fits) -> Fits {
        self.is.get(&id).copied().unwrap_or(unless)
    }

    /// If this one is of a race or in a faction, also when the game has them there with a rank
    /// below zero. SPID does not count that.
    pub fn belongs_to(&self, id: Id) -> Fits {
        let later = each(&self.later, |all| all.contains(&id));
        any([self.has(id, Some(false)), later])
    }
}

/// What it means if an ID is not in what is known about a person.
pub fn without(game: &Game, id: Id) -> Fits {
    let race_or_clothes =
        game.race(id).is_some() || game.outfit(id).is_some() || game.armor(id).is_some();
    // Else a place, a spell, a perk, a list, or nothing at all.
    let is_known = race_or_clothes || game.other(id).is_some() || game.is_npc(id);
    is_known.then_some(false)
}
