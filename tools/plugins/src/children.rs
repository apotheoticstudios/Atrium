//! The rule about children. Nothing here can be set, on purpose.
//!
//! It is wide: an adult who is left out by mistake does no harm. The flag of the race alone is not
//! enough, because some mods remove it. The other signs are the names, the voice, the size,
//! the skeleton, and the race whose armour or face is used.
use crate::record::{Npc, Race, Record};
use crate::{Game, Id, Part};
use std::collections::{HashMap, HashSet};

/// Children and very small NPCs are not taller than this. Adults of the game start at 0.95.
const SMALL: f32 = 0.86;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Child,
    /// Something about it could not be read, or it is as small as a child.
    Unknown,
}

/// An NPC that no rule may reach.
#[derive(Clone, Debug, PartialEq)]
pub struct LeftOut {
    pub id: Id,
    pub editor_id: String,
    pub why: Why,
    /// Its outfit and what it carries, so that nobody else gets what was made for it.
    pub things: Vec<Id>,
}

/// See `Game::users`.
#[derive(Debug, Default)]
pub struct Users {
    of: HashMap<Id, Vec<Id>>,
    /// Nobody knows what these are made from.
    unread: Vec<Id>,
}

impl Users {
    /// All NPCs that may be made from this one, and those that nobody could read.
    pub fn of(&self, id: Id) -> impl Iterator<Item = Id> {
        let users = self.of.get(&id).into_iter().flatten();
        users.chain(&self.unread).copied()
    }
}

/// If a name says that somebody or something is a child, or for children.
pub fn childish(text: &str) -> bool {
    const ANYWHERE: &[&str] = &[
        "child",
        "toddler",
        "preteen",
        "teenage",
        "underage",
        "schoolgirl",
        "schoolboy",
        "adoptable",
        "enfant",
        "shota",
        "monli",
    ];
    const ALONE: &[&str] = &[
        "kid", "kids", "kiddo", "teen", "teens", "baby", "infant", "little", "girl", "girls",
        "boy", "boys", "loli", "lolis", "urchin", "urchins",
    ];
    let lower = text.to_lowercase();
    ANYWHERE.iter().any(|word| lower.contains(word))
        || words(text).iter().any(|word| ALONE.contains(&&**word))
}

/// "RSKid01Race" gives "rs", "kid" and "race".
pub fn words(text: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut before = ' ';
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        let starts = before.is_lowercase() || rest.peek().is_some_and(|next| next.is_lowercase());
        if !c.is_alphabetic() || c.is_uppercase() && starts {
            all.push(String::new());
        }
        if c.is_alphabetic() {
            all.last_mut().unwrap().extend(c.to_lowercase());
        }
        before = c;
    }
    all.retain(|word| !word.is_empty());
    all
}

impl Game {
    /// The NPCs that are surely adults, by ID. The only ones that a rule can be about.
    pub fn adults(&self) -> impl Iterator<Item = &Npc> {
        let adult = |id: &Id| self.why_not(*id).is_none();
        let find = || self.npcs.iter().copied().filter(adult).collect();
        let ids = self.adults.get_or_init(find).iter();
        ids.filter_map(|id| self.npc(*id))
    }

    /// The NPC with this ID, if it is surely an adult.
    pub(crate) fn adult(&self, id: Id) -> Option<&Npc> {
        self.npc(id).filter(|_| self.why_not(id).is_none())
    }

    /// All other NPCs.
    pub fn left_out(&self) -> impl Iterator<Item = LeftOut> {
        self.npcs.iter().filter_map(|id| {
            let why = self.why_not(*id)?;
            let npc = self.npc(*id);
            let things = npc.map(|npc| npc.outfit.iter().chain(&npc.carries).copied());
            Some(LeftOut {
                id: *id,
                editor_id: npc.map(|npc| npc.editor_id.clone()).unwrap_or_default(),
                why,
                things: things.into_iter().flatten().collect(),
            })
        })
    }

    /// Who is made from whom, for a program that names NPCs by ID. The game may then also reach
    /// those who only have this NPC as a template, at any depth, and among them may be children.
    pub fn users(&self) -> Users {
        let mut users = Users::default();
        for id in &self.npcs {
            if self.npc(*id).is_none() {
                users.unread.push(*id);
                continue;
            }
            for source in self.made_from(*id).into_iter().skip(1) {
                users.of.entry(source).or_default().push(*id);
            }
        }
        users
    }

    /// The NPC itself first, then all NPCs and lists that it may take something from.
    fn made_from(&self, npc: Id) -> Vec<Id> {
        let mut found = vec![npc];
        let mut seen = HashSet::from([npc]);
        let mut at = 0;
        while let Some(id) = found.get(at) {
            let next = match self.record(*id) {
                Some(Record::Npc(npc)) => npc.template.as_slice(),
                Some(Record::NpcList(list)) => &list.entries,
                _ => &[],
            };
            found.extend(next.iter().filter(|id| seen.insert(**id)));
            at += 1;
        }
        found
    }

    /// If this is an NPC, also one that is left out.
    pub fn is_npc(&self, id: Id) -> bool {
        self.npcs.binary_search(&id).is_ok()
    }

    fn npc(&self, id: Id) -> Option<&Npc> {
        match self.record(id)? {
            Record::Npc(npc) => Some(npc),
            _ => None,
        }
    }

    /// Looks at the NPC and at everything that it may be made from, whatever it takes from there.
    fn why_not(&self, npc: Id) -> Option<Why> {
        let mut unknown = false;
        for id in self.made_from(npc) {
            match self.record(id) {
                Some(Record::Npc(npc)) => {
                    let race = npc.race.and_then(|id| self.race(id));
                    if self.is_child(npc) || race.is_some_and(|race| self.is_child_race(race)) {
                        return Some(Why::Child);
                    }
                    let height = race.map(|r| r.heights[usize::from(npc.female)] * npc.height);
                    // Without a race, or with a number that is not one, it is not tall either.
                    let tall = height.is_some_and(|height| height > SMALL);
                    unknown |= !tall && !npc.takes(Part::Traits);
                }
                Some(Record::NpcList(list)) if !list.entries.is_empty() => (),
                _ => unknown = true,
            }
        }
        unknown.then_some(Why::Unknown)
    }

    fn is_child(&self, npc: &Npc) -> bool {
        let links = [npc.voice, npc.class, npc.skin, npc.outfit];
        let links = links.iter().flatten();
        let factions = npc.factions.iter().chain(&npc.later_factions);
        let mut links = links.chain(factions).chain(&npc.keywords);
        childish(&npc.editor_id) || childish(&npc.name) || links.any(|id| self.is_childish(*id))
    }

    pub(crate) fn is_child_race(&self, race: &Race) -> bool {
        let (mut open, mut seen) = (vec![race], HashSet::new());
        while let Some(race) = open.pop() {
            if !seen.insert(race.id) {
                continue;
            }
            let mut links = race.keywords.iter().chain(&race.voices).chain(&race.skin);
            if race.child
                || childish(&race.editor_id)
                || childish(&race.name)
                || words(&race.editor_id).iter().any(|word| word == "elin")
                || race.skeletons.iter().any(|path| childish(path))
                || links.any(|id| self.is_childish(*id))
            {
                return true;
            }
            let others = [race.armor_race, race.morph_race].into_iter().flatten();
            open.extend(others.filter_map(|id| self.race(id)));
        }
        false
    }

    fn is_childish(&self, id: Id) -> bool {
        self.record(id).is_some_and(|record| match record {
            Record::Armor(armor) => childish(&armor.editor_id),
            Record::Outfit(outfit) => childish(&outfit.editor_id),
            Record::Other(other) => childish(&other.editor_id),
            _ => false,
        })
    }
}
