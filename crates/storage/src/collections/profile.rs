//! Puts the mods of a collection into a profile, and compares two revisions of a collection.
//!
//! A profile keeps what a collection put into it. An update compares that with what the new
//! revision wants and with what the profile has now. Where the last two differ from the first,
//! the user changed something. That stays, and all else follows the new revision.
use super::{
    manifest::{Entry, Manifest},
    related,
};
use crate::{
    check, library, mutate, plugins,
    plugins::{with_rest, Line},
    preview::data_path,
    priority, profile_data,
    rows::read_rows,
    snapshot, Action, Failure, Policy, Result, Row, Rule, Store, Target, Workspace,
};
use rusqlite::{params, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The profile that `use_collection` puts the mods into.
#[derive(Debug, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Place {
    New {
        name: String,
    },
    /// A copy of a profile, which itself stays as it is.
    Copy {
        name: String,
        source: Target,
    },
    Profile {
        target: Target,
    },
}

#[derive(Debug, Serialize)]
pub struct Used {
    pub workspace: Workspace,
    /// Where the profile differs from the collection.
    pub notes: Vec<Note>,
}
#[derive(Debug, PartialEq, Serialize)]
pub struct Note {
    pub message: String,
    /// The mods or files that it is about.
    pub names: Vec<String>,
}
impl Note {
    pub(super) fn add(notes: &mut Vec<Self>, message: &str, names: Vec<String>) {
        if !names.is_empty() {
            let message = message.to_owned();
            notes.push(Self { message, names });
        }
    }
}

/// What differs between two revisions of a collection.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    /// Only the mods that differ: those of the new revision in its order, then those that are gone.
    pub mods: Vec<Change>,
    /// Whether plugins load in another order, or others of them.
    pub load_order: bool,
    /// Whether the rules for LOOT differ.
    pub plugin_rules: bool,
}
#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub name: String,
    /// Its position in each revision, or None if that one does not have it.
    pub old: Option<usize>,
    pub new: Option<usize>,
    pub old_version: Option<String>,
    pub new_version: Option<String>,
    /// What differs if both have it: the file, what is installed from it, which mods it wins
    /// against, and whether it is optional.
    pub file: bool,
    pub choices: bool,
    pub rules: bool,
    pub optional: bool,
}

/// What a collection wants in a profile. The order of its mods is in `parts`.
#[cfg_attr(test, derive(Clone))]
#[derive(Default, Deserialize, Serialize)]
struct Setup {
    parts: Vec<Part>,
    /// Pairs of mod families, the first of which comes before the second.
    rules: Vec<(String, String)>,
    /// The version that wins a file, by comparison key.
    winners: BTreeMap<String, String>,
    lines: Vec<Line>,
}
/// A version in the library that stands for a mod, or for the files that the collection changes in
/// one.
#[derive(Clone, Deserialize, Serialize)]
struct Part {
    /// The position of the mod, and whether this has its changed files.
    at: (usize, bool),
    version: String,
    family: String,
}
/// What an earlier revision, or the same one, put into a profile.
struct Before {
    id: String,
    /// Its position for each mod of the new revision.
    pairs: Vec<Option<usize>>,
    setup: Setup,
}

/// A profile as an update finds or leaves it.
#[cfg_attr(test, derive(Clone, Debug, PartialEq))]
#[derive(Default)]
struct State {
    /// Each with the family of its version.
    rows: Vec<(String, Row)>,
    policy: Policy,
    lines: Vec<Line>,
}

/// Finds the mods of an old revision in a new one, by the surest sign that fits.
pub(super) fn pair(old: &[Entry], new: &[Entry]) -> Vec<Option<usize>> {
    let page = |entry: &Entry| entry.page();
    let signs: [&dyn Fn(&Entry) -> Option<String>; 7] = [
        &|entry| Some(format!("{} {}", entry.archive()?, entry.name)),
        &|entry| entry.archive(),
        &|entry| entry.source.tag.clone(),
        &|entry| Some(format!("{} {}", page(entry)?, entry.name)),
        &|entry| {
            let name = entry.source.logical_filename.as_ref()?;
            Some(format!("{} {name}", page(entry)?))
        },
        &page,
        &|entry| Some(entry.name.clone()),
    ];
    let mut pairs = vec![None; new.len()];
    let mut taken = vec![false; old.len()];
    for (number, sign) in signs.iter().enumerate() {
        let mut found: HashMap<String, [Vec<usize>; 2]> = HashMap::new();
        for (at, entry) in old.iter().enumerate().filter(|(at, _)| !taken[*at]) {
            if let Some(sign) = sign(entry) {
                found.entry(sign).or_default()[0].push(at);
            }
        }
        for (at, entry) in new
            .iter()
            .enumerate()
            .filter(|(at, _)| pairs[*at].is_none())
        {
            if let Some(sign) = sign(entry) {
                found.entry(sign).or_default()[1].push(at);
            }
        }
        for [old, new] in found.into_values() {
            // Two files of one page can be anything, such as a main file and a patch.
            if number == 5 && (old.len(), new.len()) != (1, 1) {
                continue;
            }
            for (old, new) in old.into_iter().zip(new) {
                pairs[new] = Some(old);
                taken[old] = true;
            }
        }
    }
    pairs
}

/// An order in which the first of each pair comes first. The numbers decide what the pairs leave
/// open. Where pairs contradict each other, `firm` ones win.
fn arrange(count: usize, firm: &[(usize, usize)], soft: &[(usize, usize)]) -> Vec<usize> {
    let mut later = vec![Vec::new(); count];
    let mut open = vec![0; count];
    let mut needs = vec![[Vec::new(), Vec::new()]; count];
    for (kind, pairs) in [firm, soft].into_iter().enumerate() {
        for &(first, second) in pairs {
            later[first].push(second);
            open[second] += 1;
            needs[second][kind].push(first);
        }
    }
    let mut ready: BTreeSet<_> = (0..count).filter(|&at| open[at] == 0).collect();
    let mut placed = vec![false; count];
    let mut order = Vec::with_capacity(count);
    while order.len() < count {
        let next = ready.pop_first().unwrap_or_else(|| {
            // Going back from pair to pair must come to a loop. Its first one that only waits for
            // soft pairs goes next. There is one unless the firm pairs are a loop of their own.
            let mut waits = |at: usize, kind: usize| {
                let needs: &mut Vec<usize> = &mut needs[at][kind];
                while needs.pop_if(|need| placed[*need]).is_some() {}
                needs.last().copied()
            };
            let mut path = Vec::new();
            let mut seen = HashMap::new();
            let mut at = placed.iter().position(|placed| !placed).unwrap_or(0);
            loop {
                if let Some(start) = seen.insert(at, path.len()) {
                    let round: &[(bool, usize)] = &path[start..];
                    break round.iter().min().map_or(at, |(_, at)| *at);
                }
                let before = waits(at, 0);
                path.push((before.is_some(), at));
                at = before.or_else(|| waits(at, 1)).unwrap_or(at);
            }
        });
        placed[next] = true;
        order.push(next);
        for &second in &later[next] {
            open[second] -= 1;
            if open[second] == 0 && !placed[second] {
                ready.insert(second);
            }
        }
    }
    order
}
/// The place of each number in an order.
fn ranks(order: &[usize]) -> Vec<usize> {
    let mut ranks = vec![0; order.len()];
    for (rank, &at) in order.iter().enumerate() {
        ranks[at] = rank;
    }
    ranks
}

/// Vortex writes where a file was for the author, such as `D:\Skyrim\Data\a.nif`. Returns the
/// keys that this can mean within Data, or for a mod that goes beside the game program.
fn keys(entry: &Entry, path: &str) -> Vec<String> {
    if entry.beside_game() {
        let path = path.replace('\\', "/");
        let ends = path.match_indices('/').map(|(at, _)| at + 1);
        let ends = [0].into_iter().chain(ends);
        let found = ends.filter_map(|at| Some(data_path(&entry.own_path(&path[at..]))?.1));
        return found.collect();
    }
    let path = path.replace('\\', "/");
    let lower = path.to_ascii_lowercase();
    let folders = lower.match_indices("/data/").map(|(at, _)| at + 6);
    let ends = [0].into_iter().chain(folders).map(|at| &path[at..]);
    ends.filter_map(|end| Some(data_path(end)?.1)).collect()
}

/// The three-way comparison. Returns the new state of a profile and what an update after this one
/// has to compare it with. `there` has the positions of all mods that are in the library.
fn merge(
    own: State,
    before: Option<Before>,
    mut new: Setup,
    mods: &[Entry],
    there: &HashSet<usize>,
    notes: &mut Vec<Note>,
) -> (State, Setup, HashSet<String>) {
    let State {
        rows,
        policy,
        lines,
    } = own;
    let (pairs, old) = match before {
        Some(before) => (before.pairs, Some(before.setup)),
        None => (vec![None; mods.len()], None),
    };
    let first_time = old.is_none();
    let old = old.unwrap_or_default();

    // The rows that an old revision made, and all the others by their family.
    let mut free: HashMap<_, _> = rows
        .iter()
        .map(|(family, _)| family.clone())
        .zip(0..)
        .collect();
    let made = old
        .parts
        .iter()
        .map(|part| (part, free.remove(&part.family)));
    let made: Vec<(&Part, Option<usize>)> = made.collect();
    // Whether the user left the mods where the old revision put them.
    let follows = match first_time {
        true => !new.parts.iter().any(|part| free.contains_key(&part.family)),
        false => made.iter().filter_map(|(_, row)| *row).is_sorted(),
    };
    let made: HashMap<_, _> = made
        .into_iter()
        .map(|(part, row)| (part.at, (part, row)))
        .collect();
    let wanted: HashMap<_, _> = new
        .parts
        .iter()
        .map(|part| (part.at, part.clone()))
        .collect();

    let mut fate: Vec<Option<Option<Part>>> = vec![None; rows.len()];
    let mut added = Vec::new();
    let mut stayed = Vec::new();
    let mut stay = |was: Option<&Part>, at, changes| {
        let part = was.cloned().map(|part| Part {
            at: (at, changes),
            ..part
        });
        stayed.extend(part);
    };
    let [mut missing, mut older, mut others, mut removed, mut dropped] = [const { Vec::new() }; 5];
    for (at, entry) in mods.iter().enumerate() {
        let title = || entry.title.clone();
        // The changed files only fit the version that they were made for.
        let mut enabled = None;
        for changes in [false, true] {
            let want = wanted.get(&(at, changes));
            let known = pairs[at].and_then(|before| made.get(&(before, changes)));
            let (was, row) = match (known, want) {
                (Some((was, row)), _) => (Some(*was), *row),
                (None, Some(want)) => (None, free.get(&want.family).copied()),
                (None, None) => (None, None),
            };
            let fits = !changes || enabled.is_some();
            let news = want.is_some_and(|want| was.is_none_or(|was| was.version != want.version));
            let Some(row) = row else {
                match want {
                    Some(_) if was.is_some() => {
                        if news && !changes {
                            removed.push(title());
                        }
                    }
                    None if was.is_some() => stay(was, at, changes),
                    Some(want) if fits => {
                        let on = enabled.unwrap_or(true);
                        added.push((want.clone(), on));
                        enabled = Some(on);
                    }
                    _ if !changes && !entry.optional && !there.contains(&at) => {
                        missing.push(title());
                    }
                    _ => (),
                }
                continue;
            };
            let current = &rows[row].1;
            let untouched = was.is_some_and(|was| was.version == current.variant_id);
            match want {
                Some(want) if want.version == current.variant_id => {
                    enabled = Some(current.enabled);
                }
                Some(want) if untouched && fits => {
                    fate[row] = Some(Some(want.clone()));
                    enabled = Some(current.enabled);
                }
                Some(_) if news && !changes => others.push(title()),
                Some(_) => (),
                // The new revision changes no files of this mod.
                None if untouched && changes && there.contains(&at) => {
                    if fits {
                        fate[row] = Some(None);
                    }
                }
                None if untouched && !there.contains(&at) => {
                    if !changes {
                        older.push(title());
                    }
                    stay(was, at, changes);
                }
                None => (),
            }
        }
    }
    let kept: HashSet<_> = pairs.iter().flatten().collect();
    for ((at, changes), (was, row)) in &made {
        let row = row.filter(|&row| rows[row].1.variant_id == was.version);
        if let Some(row) = row.filter(|_| !kept.contains(at)) {
            fate[row] = Some(None);
            if !changes {
                dropped.push(was.version.clone());
            }
        }
    }

    // What became of families and versions.
    let mut families = HashMap::new();
    let mut versions = HashMap::new();
    let mut all: Vec<(String, Row)> = Vec::new();
    let mut taken = HashSet::new();
    let touched = fate.iter().map(|fate| fate.is_some()).collect::<Vec<_>>();
    // A new version can have the name of a mod that the user added. His own one stays.
    let own = rows.iter().zip(&touched).filter(|(_, touched)| !**touched);
    taken.extend(own.map(|((family, _), _)| family.clone()));
    for ((family, mut row), fate) in rows.into_iter().zip(fate) {
        match fate {
            None => all.push((family, row)),
            Some(None) => (),
            Some(Some(part)) => {
                families.insert(family, part.family.clone());
                versions.insert(row.variant_id, part.version.clone());
                row.variant_id = part.version;
                match taken.insert(part.family.clone()) {
                    true => all.push((part.family, row)),
                    false => others.push(mods[part.at.0].title.clone()),
                }
            }
        }
    }
    let mut fresh = Vec::new();
    for (part, enabled) in added {
        let variant_id = part.version;
        let row = Row {
            variant_id,
            enabled,
        };
        match taken.insert(part.family.clone()) {
            true => fresh.push((part.family, row)),
            false => others.push(mods[part.at.0].title.clone()),
        }
    }
    let now: HashMap<_, _> = all.iter().chain(&fresh).cloned().collect();
    let ordered = new.parts.iter().filter_map(|part| {
        let row = now.get(&part.family)?.clone();
        Some((part.family.clone(), row))
    });
    let ordered = ordered.collect();
    let family = |(family, _): &(String, Row)| family.clone();
    let rows = match follows {
        true => with_rest(ordered, all, family),
        false => with_rest(all, ordered, family),
    };

    // The same for the rules. The ones that the user made win over those of the collection.
    let current = |family: &String| families.get(family).unwrap_or(family).clone();
    let renew = |(first, second): &(String, String)| (current(first), current(second));
    let was: HashSet<_> = old.rules.iter().map(renew).collect();
    let wanted: HashSet<_> = new.rules.iter().cloned().collect();
    let known: HashSet<_> = new.parts.iter().map(|part| part.family.as_str()).collect();
    let places: HashMap<_, _> = rows
        .iter()
        .map(|(family, _)| family.as_str())
        .zip(0..)
        .collect();
    let place = |(first, second): &(String, String)| {
        let [first, second] = [first, second].map(|end| places.get(end.as_str()).copied());
        first.zip(second).filter(|(first, second)| first != second)
    };
    let mut rules = Vec::new();
    let mut waiting = Vec::new();
    let own = policy
        .rules
        .into_iter()
        .map(|rule| (rule.before, rule.after));
    for rule in own.map(|rule| renew(&rule)) {
        let Some(ends) = place(&rule) else { continue };
        let firm = !was.contains(&rule);
        if !firm && !wanted.contains(&rule) {
            if [&rule.0, &rule.1]
                .into_iter()
                .all(|end| known.contains(end.as_str()))
            {
                continue;
            }
            // The new revision may still have it for a mod that is not in the library yet.
            waiting.push(rule);
        }
        rules.push((firm, ends));
    }
    let fresh = new.rules.iter().filter(|rule| !was.contains(rule));
    rules.extend(fresh.filter_map(place).map(|ends| (false, ends)));
    let mut seen = HashSet::new();
    rules.retain(|(_, ends)| seen.insert(*ends));
    let of_kind = |kind| -> Vec<_> {
        let rules = rules.iter().filter(|(firm, _)| *firm == kind);
        rules.map(|(_, ends)| *ends).collect()
    };
    let ranks = ranks(&arrange(rows.len(), &of_kind(true), &of_kind(false)));
    let mut refused = BTreeSet::new();
    rules.retain(|&(firm, (first, second))| {
        let fits = firm || ranks[first] < ranks[second];
        if !fits {
            refused.extend([first, second].map(|at| rows[at].1.variant_id.clone()));
        }
        fits
    });
    let refused = refused.into_iter().collect();
    // A mod that is not in this profile can come back, and then its rules do as well.
    new.rules.retain(|rule| place(rule).is_some());
    let rules = rules.into_iter().map(|(_, (first, second))| Rule {
        before: rows[first].0.clone(),
        after: rows[second].0.clone(),
    });
    let rules = rules.collect();

    // And for the files that a mod wins against the order.
    let mut overrides = BTreeMap::new();
    let mut chosen = HashSet::new();
    let renewed = |winners: &BTreeMap<String, String>, key: &String| {
        let version = winners.get(key)?;
        Some(versions.get(version).unwrap_or(version).clone())
    };
    let on = rows.iter().filter(|(_, row)| row.enabled);
    let on: HashMap<_, _> = on
        .map(|(family, row)| (family.clone(), &row.variant_id))
        .collect();
    // The user can have another version of the mod that wins.
    let present = new.parts.iter();
    let present = present.filter_map(|part| Some((&part.version, *on.get(&part.family)?)));
    let present: HashMap<_, _> = present.collect();
    let owners = old.parts.iter();
    let owners = owners.map(|part| (&part.version, current(&part.family)));
    let owners: HashMap<_, _> = owners.collect();
    let keys: BTreeSet<_> = policy.overrides.keys().chain(new.winners.keys()).collect();
    for key in keys {
        let own = renewed(&policy.overrides, key);
        // Turning a mod off clears the choices for it, which says nothing about its files.
        let owner = old.winners.get(key).and_then(|was| owners.get(was));
        let lost = own.is_none() && owner.is_some_and(|owner| !on.contains_key(owner));
        let winner = if lost || own == renewed(&old.winners, key) {
            let winner = new.winners.get(key);
            winner.and_then(|winner| Some((*present.get(winner)?).clone()))
        } else {
            chosen.insert(key.clone());
            own
        };
        overrides.extend(winner.map(|winner| (key.clone(), winner)));
    }

    // And for the plugins that are on.
    let state = |lines: &[Line]| -> HashMap<String, (usize, bool)> {
        let lines = lines.iter().enumerate();
        lines
            .map(|(at, line)| (line.key(), (at, line.enabled)))
            .collect()
    };
    let (now, was) = (state(&lines), state(&old.lines));
    let mut ordered = new.lines.clone();
    for line in &mut ordered {
        let key = line.key();
        if let Some((_, own)) = now.get(&key) {
            // A plugin that the old revision did not mention was on.
            let before = was.get(&key).map_or(true, |(_, was)| *was);
            if first_time || before != *own {
                line.enabled = *own;
            }
        }
    }
    let places = |lines: &[Line]| -> Vec<usize> {
        let places = lines.iter().filter_map(|line| now.get(&line.key()));
        places.map(|(at, _)| *at).collect()
    };
    let in_order = match first_time {
        true => places(&new.lines).is_empty(),
        false => places(&old.lines).is_sorted(),
    };
    let lines = if in_order {
        with_rest(ordered, lines, Line::key)
    } else {
        let mut lines = lines;
        let ordered_state = state(&ordered);
        for line in &mut lines {
            if let Some((_, enabled)) = ordered_state.get(&line.key()) {
                line.enabled = *enabled;
            }
        }
        with_rest(lines, ordered, Line::key)
    };

    Note::add(
        notes,
        "The library does not have these mods yet. Install them, then use the collection again.",
        missing,
    );
    Note::add(notes, "The library does not have the new version of these mods. The old one stays in this profile until you install the new one and use the collection again.", older);
    Note::add(
        notes,
        "This profile has another version of these mods than the collection asks for. Yours stays.",
        others,
    );
    Note::add(notes, "You took these mods out of this profile. They stay out, although the collection has a new version.", removed);
    Note::add(notes, "The collection does not have these mods any more, so they left this profile. They still are in the library.", dropped);
    Note::add(notes, "Some rules for these mods contradict each other or your own ones, so Atrium left them out. Check who wins in Conflicts.", refused);

    // An update after this one has to know what still is from the old revision.
    if !stayed.is_empty() {
        new.parts.extend(stayed);
        new.rules.extend(waiting);
        if follows {
            let places: HashMap<_, _> = rows.iter().map(|(family, _)| family).zip(0..).collect();
            new.parts
                .sort_by_key(|part| places.get(&part.family).copied().unwrap_or(0));
        }
    }
    let policy = Policy {
        rules,
        overrides,
        hidden: None,
    };
    let state = State {
        rows,
        policy,
        lines,
    };
    (state, new, chosen)
}

impl Store {
    /// Works out what a collection wants with the mods that the library has of it.
    fn setup(
        &self,
        manifest: &Manifest,
        versions: &HashMap<usize, Vec<String>>,
        notes: &mut Vec<Note>,
    ) -> Result<Setup> {
        let mods = &manifest.mods;
        let pairs = manifest.order();
        let order = arrange(mods.len(), &[], &pairs);
        let mut family = self.0.prepare("SELECT mod_id FROM variants WHERE id=?1")?;
        let mut parts = Vec::new();
        for &at in &order {
            let versions = versions.get(&at).into_iter().flatten();
            for (version, changes) in versions.zip([false, true]) {
                parts.push(Part {
                    at: (at, changes),
                    family: family.query_row([version], |r| r.get(0))?,
                    version: version.clone(),
                });
            }
        }
        // The user can choose one mod for several of a collection.
        let last: HashMap<_, _> = parts
            .iter()
            .map(|part| part.family.clone())
            .zip(0..)
            .collect();
        let mut twice = Vec::new();
        let mut at = 0;
        parts.retain(|part| {
            let stays = last[&part.family] == at;
            at += 1;
            if !stays {
                twice.push(mods[part.at.0].title.clone());
            }
            stays
        });
        Note::add(notes, "The library has one mod for these and for others of the collection, so it is only once in this profile.", twice);

        let ranks = ranks(&order);
        let mut own: HashMap<usize, Vec<&str>> = HashMap::new();
        for part in &parts {
            own.entry(part.at.0).or_default().push(&part.family);
        }
        let mut rules = Vec::new();
        let mut seen = HashSet::new();
        let mut refused = Vec::new();
        for (first, second) in pairs {
            let (Some(before), Some(after)) = (own.get(&first), own.get(&second)) else {
                continue;
            };
            if ranks[first] > ranks[second] {
                refused.extend([first, second]);
                continue;
            }
            for before in before {
                rules.extend(after.iter().map(|after| (*before, *after)));
            }
        }
        // The files that it changes stay above the mod.
        rules.extend(own.values().filter_map(|own| match own[..] {
            [first, second] => Some((first, second)),
            _ => None,
        }));
        rules.retain(|rule| seen.insert(*rule));
        let rules = rules
            .into_iter()
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
            .collect();
        refused.sort_unstable();
        refused.dedup();
        let refused = refused
            .into_iter()
            .map(|at| mods[at].title.clone())
            .collect();
        Note::add(notes, "The rules of the collection for these mods contradict each other, so Atrium left some out. Check who wins in Conflicts.", refused);

        Ok(Setup {
            winners: self.winners(&parts, mods)?,
            parts,
            rules,
            lines: manifest.lines(),
        })
    }

    /// The files that a mod leaves to another one below it.
    fn winners(&self, parts: &[Part], mods: &[Entry]) -> Result<BTreeMap<String, String>> {
        // Older imports kept a Data folder in front of the path.
        let mut providers = self.0.prepare(
            "SELECT variant_id,count(*) FROM variant_files
             WHERE path_key IN (?1,'data/'||?1) GROUP BY variant_id",
        )?;
        let places: HashMap<_, _> = parts.iter().map(|part| &part.version).zip(0..).collect();
        let mut left: BTreeMap<String, HashSet<usize>> = BTreeMap::new();
        for (at, part) in parts.iter().enumerate() {
            let entry = &mods[part.at.0];
            let paths = &entry.file_overrides;
            if !paths.is_empty() {
                let files = self.data_files(&part.version)?;
                let own = |path| {
                    let mut keys = keys(entry, path).into_iter();
                    keys.find(|key| files.contains_key(key))
                };
                for key in paths.iter().filter_map(|path| own(path)) {
                    left.entry(key).or_default().insert(at);
                }
            }
        }
        let mut winners = BTreeMap::new();
        for (key, leavers) in left {
            let mut found = Vec::new();
            let mut rows = providers.query([&key])?;
            while let Some(r) = rows.next()? {
                if let Some(&place) = places.get(&r.get::<_, String>(0)?) {
                    found.push((place, r.get::<_, i64>(1)?));
                }
            }
            found.sort_unstable();
            let stays = |(at, _): &&(usize, i64)| !leavers.contains(at);
            // No choice can name one of two files with the same path.
            if let Some((at, 1)) = found.iter().rev().find(stays) {
                if found.last().is_some_and(|(last, _)| last != at) {
                    winners.insert(key, parts[*at].version.clone());
                }
            }
        }
        Ok(winners)
    }

    /// What this collection put into a profile, or another revision of it.
    fn before(&self, profile: &str, id: &str, new: &Manifest) -> Result<Option<Before>> {
        let slug = "SELECT slug FROM collections WHERE id=?1";
        let slug: Option<String> = self.0.query_row(slug, [id], |r| r.get(0))?;
        let mut query = self.0.prepare(
            "SELECT id,slug,content,setup FROM collections JOIN profile_collections
             ON collection_id=id WHERE profile_id=?1 ORDER BY id<>?2,collections.rowid DESC",
        )?;
        let mut rows = query.query([profile, id])?;
        while let Some(r) = rows.next()? {
            let old = Manifest::read(r.get::<_, String>(2)?.as_bytes())?;
            let known: String = r.get(0)?;
            let page: Option<String> = r.get(1)?;
            if known == id || related((page.as_deref(), &old.info), (slug.as_deref(), &new.info)) {
                let setup = serde_json::from_str(&r.get::<_, String>(3)?);
                return Ok(Some(Before {
                    id: known,
                    pairs: pair(&old.mods, &new.mods),
                    setup: setup.map_err(|_| super::BAD)?,
                }));
            }
        }
        Ok(None)
    }

    /// Puts what the library has of a collection into a profile, with its order, rules, chosen
    /// files and load order. If the profile already has it, or another revision of it, what the
    /// user changed since stays as it is.
    pub fn use_collection(&mut self, id: &str, place: Place) -> Result<Used> {
        let manifest = self.manifest(id)?;
        let _guard = library::lock(&self.1)?;
        let versions = self.collected(id)?;
        if versions.is_empty() {
            return Err(Failure::new(
                "NOTHING_INSTALLED",
                "The library does not have any mod of this collection yet. Install its mods first.",
            ));
        }
        let mut notes = Vec::new();
        let setup = self.setup(&manifest, &versions, &mut notes)?;
        let (name, source) = match place {
            Place::New { name } => (Some(name), None),
            Place::Copy { name, source } => (Some(name), Some(source)),
            Place::Profile { target } => (None, Some(target)),
        };
        let (mut own, mut before) = (State::default(), None);
        if let Some(source) = &source {
            check(&self.0, source)?;
            let mut family = self.0.prepare("SELECT mod_id FROM variants WHERE id=?1")?;
            let rows = read_rows(&self.0, &source.id)?.into_iter().map(|row| {
                let family = family.query_row([&row.variant_id], |r| r.get(0))?;
                Ok((family, row))
            });
            own = State {
                rows: rows.collect::<Result<_>>()?,
                policy: priority::read(&self.0, &source.id)?,
                lines: self.saved_lines(&source.id)?,
            };
            before = self.before(&source.id, id, &manifest)?;
        }
        let old = before.as_ref().map(|before| before.id.clone());
        let there = versions.keys().copied().collect();
        let mods = &manifest.mods;
        let (mut state, mut base, chosen) = merge(own, before, setup, mods, &there, &mut notes);
        self.check_winners(&mut state, &chosen, &mut notes)?;
        let files = &state.policy.overrides;
        base.winners
            .retain(|key, _| files.contains_key(key) || chosen.contains(key));
        self.name_versions(&mut notes)?;

        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let target = match name {
            Some(name) => {
                mutate(&tx, Action::Create { name, source })?;
                let selected = "SELECT id,revision FROM profiles JOIN settings ON selected_id=id";
                tx.query_row(selected, [], |r| {
                    let (id, revision) = (r.get(0)?, r.get(1)?);
                    Ok(Target { id, revision })
                })?
            }
            None => source.ok_or(super::GONE)?,
        };
        let profile = target.id.clone();
        let rows = state.rows.into_iter().map(|(_, row)| row).collect();
        let policy = Some(state.policy);
        mutate(
            &tx,
            Action::Save {
                target,
                rows,
                policy,
            },
        )?;
        let gone =
            "DELETE FROM profile_collections WHERE profile_id=?1 AND collection_id IN (?2,?3)";
        tx.execute(gone, params![profile, id, old])?;
        let setup = serde_json::to_string(&base).expect("plain data");
        tx.execute(
            "INSERT INTO profile_collections(profile_id,collection_id,setup) VALUES(?1,?2,?3)",
            [&profile, id, &setup],
        )?;
        let workspace = snapshot(&tx)?;
        // If the commit fails after this, the same update puts everything right.
        profile_data::save_plugin_list(&self.1, &profile, &plugins::write(&state.lines))?;
        tx.commit()?;
        Ok(Used { workspace, notes })
    }

    /// Clears the choices for files that the chosen version does not have, or not while it is off.
    fn check_winners(
        &self,
        state: &mut State,
        chosen: &HashSet<String>,
        notes: &mut Vec<Note>,
    ) -> Result<()> {
        let mut count = self.0.prepare(
            "SELECT count(*) FROM variant_files WHERE variant_id=?1 AND path_key IN (?2,'data/'||?2)",
        )?;
        let on = state.rows.iter().filter(|(_, row)| row.enabled);
        let on: HashSet<_> = on.map(|(_, row)| row.variant_id.as_str()).collect();
        let mut gone = Vec::new();
        for (key, version) in &state.policy.overrides {
            let found: i64 = count.query_row([version, key], |r| r.get(0))?;
            if found != 1 || !on.contains(version.as_str()) {
                gone.push(key.clone());
            }
        }
        for key in &gone {
            state.policy.overrides.remove(key);
        }
        gone.retain(|key| chosen.contains(key));
        Note::add(notes, "The mods that you chose for these files do not have them any more. Check who wins in Conflicts.", gone);
        Ok(())
    }

    /// Some notes have the IDs of versions, since these can be mods that no collection names.
    fn name_versions(&self, notes: &mut [Note]) -> Result<()> {
        let mut query = self.0.prepare("SELECT name FROM variants WHERE id=?1")?;
        for name in notes.iter_mut().flat_map(|note| &mut note.names) {
            let mut rows = query.query([&*name])?;
            if let Some(r) = rows.next()? {
                *name = r.get(0)?;
            }
        }
        Ok(())
    }

    /// What differs between two revisions of a collection.
    pub fn compare_collections(&self, old: &str, new: &str) -> Result<Comparison> {
        let (old, new) = (self.manifest(old)?, self.manifest(new)?);
        let pairs = pair(&old.mods, &new.mods);
        let mut now = vec![None; old.mods.len()];
        for (at, before) in pairs.iter().enumerate() {
            if let Some(before) = before {
                now[*before] = Some(at);
            }
        }
        // Rules only count between mods that both revisions have.
        let was = old.order().into_iter();
        let was: HashSet<_> = was.filter_map(|(a, b)| now[a].zip(now[b])).collect();
        let is = new.order().into_iter();
        let is: HashSet<_> = is
            .filter(|(a, b)| pairs[*a].is_some() && pairs[*b].is_some())
            .collect();
        let other = was.symmetric_difference(&is).flat_map(|(a, b)| [*a, *b]);
        let other: HashSet<_> = other.collect();

        let mut mods = Vec::new();
        for (at, entry) in new.mods.iter().enumerate() {
            let mut change = Change {
                name: entry.title.clone(),
                old: pairs[at],
                new: Some(at),
                new_version: Some(entry.version.clone()),
                ..Change::default()
            };
            if let Some(before) = pairs[at].map(|before| &old.mods[before]) {
                change.old_version = Some(before.version.clone());
                change.file =
                    entry.archive() != before.archive() || entry.version != before.version;
                change.choices = !entry.same_choices(before);
                change.rules = other.contains(&at) || entry.file_overrides != before.file_overrides;
                change.optional = entry.optional != before.optional;
                if !(change.file || change.choices || change.rules || change.optional) {
                    continue;
                }
            }
            mods.push(change);
        }
        for (at, entry) in old
            .mods
            .iter()
            .enumerate()
            .filter(|(at, _)| now[*at].is_none())
        {
            mods.push(Change {
                name: entry.title.clone(),
                old: Some(at),
                old_version: Some(entry.version.clone()),
                ..Change::default()
            });
        }
        Ok(Comparison {
            mods,
            load_order: old.lines() != new.lines(),
            plugin_rules: old.plugin_rules != new.plugin_rules,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_keeps_firm_pairs_and_breaks_only_loops() {
        assert_eq!(arrange(4, &[], &[(3, 0), (2, 1)]), [2, 1, 3, 0]);
        // 1 and 2 contradict each other. 0 only follows them, so its pair stays.
        assert_eq!(arrange(3, &[], &[(1, 2), (2, 1), (2, 0)]), [1, 2, 0]);
        // The same with a firm pair, whichever way round it is.
        for (firm, order) in [((1, 2), [1, 2, 0]), ((2, 1), [2, 0, 1])] {
            assert_eq!(arrange(3, &[firm], &[(1, 2), (2, 1), (2, 0)]), order);
        }
        // Firm pairs can only be a loop while one of the mods is off.
        assert_eq!(arrange(3, &[(0, 1), (1, 0)], &[(1, 2)]), [0, 1, 2]);
        // A firm pair in the middle of a long loop.
        let around: Vec<_> = (0..1000).map(|at| (at, (at + 1) % 1000)).collect();
        let order = arrange(1000, &around[499..500], &around);
        let ranks = ranks(&order);
        let broken = around.iter().filter(|(a, b)| ranks[*a] > ranks[*b]);
        assert_eq!(broken.count(), 1);
        assert!(ranks[499] < ranks[500]);
    }

    /// Random numbers below a limit, the same ones for each seed.
    fn dice(seed: u64) -> impl FnMut(usize) -> usize {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        move |limit| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 8) as usize % limit
        }
    }
    /// What some collection wants. Version 1 of the mod `m3` is `m3v1`, and `c3` has its changes.
    fn wish(roll: &mut impl FnMut(usize) -> usize) -> (Vec<Entry>, HashSet<usize>, Setup) {
        let (mut mods, mut there, mut setup) = (Vec::new(), HashSet::new(), Setup::default());
        let mut numbers: Vec<_> = (0..8).collect();
        while !numbers.is_empty() {
            let number = numbers.remove(roll(numbers.len()));
            if roll(5) == 0 {
                continue;
            }
            let (at, version) = (mods.len(), roll(2));
            let name = format!("Mod {number}");
            mods.push(Entry {
                title: name.clone(),
                name,
                ..Entry::default()
            });
            if roll(6) == 0 {
                continue;
            }
            there.insert(at);
            let kinds = [(false, 'm'), (true, 'c')].into_iter();
            for (changes, kind) in kinds.take(if roll(4) == 0 { 2 } else { 1 }) {
                let family = format!("{kind}{number}");
                setup.parts.push(Part {
                    at: (at, changes),
                    version: format!("{family}v{version}"),
                    family,
                });
            }
        }
        let parts = &setup.parts;
        for (at, second) in parts.iter().enumerate() {
            let before = parts[..at].iter().filter(|_| roll(4) == 0);
            let rules = before.map(|first| (first.family.clone(), second.family.clone()));
            setup.rules.extend(rules);
        }
        for file in 0..3 {
            if let Some(part) = parts.get(roll(12)) {
                setup
                    .winners
                    .insert(format!("f{file}"), part.version.clone());
            }
        }
        let mut plugins: Vec<_> = (0..5).collect();
        while !plugins.is_empty() {
            let name = format!("p{}.esp", plugins.remove(roll(plugins.len())));
            let enabled = roll(4) > 0;
            if roll(4) > 0 {
                setup.lines.push(Line { name, enabled });
            }
        }
        (mods, there, setup)
    }
    /// What a user can do with a profile. The app refuses loops and choices for mods that are off.
    fn touch(state: &mut State, roll: &mut impl FnMut(usize) -> usize) {
        let State {
            rows,
            policy,
            lines,
        } = state;
        let (count, plugins) = (rows.len(), lines.len());
        match roll(10) {
            0 if count > 0 => {
                let (gone, _) = rows.remove(roll(count));
                let stays = |rule: &Rule| rule.before != gone && rule.after != gone;
                policy.rules.retain(stays);
            }
            1 if count > 0 => rows[roll(count)].1.enabled ^= true,
            2 if count > 0 => {
                let row = rows.remove(roll(count));
                rows.insert(roll(count), row);
            }
            3 if count > 0 => {
                let (family, row) = &mut rows[roll(count)];
                row.variant_id = format!("{family}v9");
            }
            4 => {
                let family = format!("u{}", roll(3));
                if rows.iter().all(|(known, _)| *known != family) {
                    let variant_id = format!("{family}v9");
                    let enabled = roll(2) == 0;
                    let row = Row {
                        variant_id,
                        enabled,
                    };
                    rows.insert(roll(count + 1), (family, row));
                }
            }
            5 if count > 0 => {
                let [before, after] = [roll(count), roll(count)].map(|at| rows[at].0.clone());
                let mut behind = vec![after.clone()];
                let mut at = 0;
                while let Some(one) = behind.get(at).cloned() {
                    let next = policy.rules.iter().filter(|rule| rule.before == one);
                    let next: Vec<_> = next.map(|rule| rule.after.clone()).collect();
                    behind.extend(
                        next.into_iter()
                            .filter(|next| !behind.contains(next))
                            .collect::<Vec<_>>(),
                    );
                    at += 1;
                }
                let rule = Rule { before, after };
                if !behind.contains(&rule.before) && !policy.rules.contains(&rule) {
                    policy.rules.push(rule);
                }
            }
            6 if count > 0 => {
                let version = rows[roll(count)].1.variant_id.clone();
                policy.overrides.insert(format!("f{}", roll(4)), version);
            }
            7 => drop(policy.overrides.remove(&format!("f{}", roll(3)))),
            8 if plugins > 0 => lines[roll(plugins)].enabled ^= true,
            9 if plugins > 0 => {
                let line = lines.remove(roll(plugins));
                lines.insert(roll(plugins), line);
            }
            _ => (),
        }
        let on = rows.iter().filter(|(_, row)| row.enabled);
        let on: HashSet<_> = on.map(|(_, row)| &row.variant_id).collect();
        policy.overrides.retain(|_, version| on.contains(version));
    }

    #[test]
    fn any_update_keeps_what_the_user_did() {
        type Rows = HashMap<String, Row>;
        let rows = |state: &State| -> Rows { state.rows.iter().cloned().collect() };
        let rules = |state: &State| -> BTreeSet<_> {
            let rules = state.policy.rules.iter();
            rules
                .map(|rule| (rule.before.clone(), rule.after.clone()))
                .collect()
        };
        let family = |version: &String| version[..2].to_owned();
        for seed in 0..500 {
            let roll = &mut dice(seed);
            let run = |own: &State,
                       base: Option<(&Setup, &[Entry])>,
                       wish: &(Vec<Entry>, HashSet<usize>, Setup)| {
                let (mods, there, setup) = wish;
                let before = base.map(|(setup, old)| Before {
                    id: String::new(),
                    pairs: pair(old, mods),
                    setup: setup.clone(),
                });
                let own = own.clone();
                let (state, base, _) =
                    merge(own, before, setup.clone(), mods, there, &mut Vec::new());
                assert_eq!(
                    rows(&state).len(),
                    state.rows.len(),
                    "{seed}: a mod is there twice"
                );
                assert_eq!(
                    rules(&state).len(),
                    state.policy.rules.len(),
                    "{seed}: a rule twice"
                );
                (state, base)
            };
            let (old, new) = (wish(roll), wish(roll));
            let (made, base) = run(&State::default(), None, &old);
            assert_eq!(run(&made, Some((&base, &old.0)), &old).0, made, "{seed}");
            if new.0.len() == new.1.len() {
                let updated = run(&made, Some((&base, &old.0)), &new).0;
                let fresh = run(&State::default(), None, &new).0;
                assert_eq!(updated.rows, fresh.rows, "{seed}: like a new profile");
                assert_eq!(rules(&updated), rules(&fresh), "{seed}");
                assert_eq!(updated.policy.overrides, fresh.policy.overrides, "{seed}");
            }

            let mut own = made.clone();
            for _ in 0..roll(6) {
                touch(&mut own, roll);
            }
            let (updated, base) = run(&own, Some((&base, &old.0)), &new);
            let shown = format!("{seed}\n{made:?}\n{own:?}\n{updated:?}");
            let [was, mine, now] = [&made, &own, &updated].map(rows);
            for (family, row) in &mine {
                match now.get(family) {
                    Some(now) => {
                        assert_eq!(now.enabled, row.enabled, "{family} {shown}");
                        assert!(
                            now == row || !row.variant_id.ends_with("v9"),
                            "{family} {shown}"
                        );
                    }
                    None => assert!(was.contains_key(family), "{family} {shown}"),
                }
            }
            let mut gone = was.keys().filter(|family| !mine.contains_key(*family));
            assert!(gone.all(|family| !now.contains_key(family)), "{shown}");
            for rule in rules(&own).difference(&rules(&made)) {
                let there = now.contains_key(&rule.0) && now.contains_key(&rule.1);
                assert!(!there || rules(&updated).contains(rule), "{rule:?} {shown}");
            }
            let on = |family: &String| now.get(family).is_some_and(|row| row.enabled);
            for key in ["f0", "f1", "f2", "f3"] {
                let files = [&made, &own, &updated].map(|state| state.policy.overrides.get(key));
                let [old, mine, new] = files.map(|version| version.map(family));
                if files[0] != files[1] && mine.as_ref().or(old.as_ref()).is_some_and(on) {
                    assert_eq!(mine, new, "{key} {shown}");
                }
            }
            for line in &own.lines {
                let now = updated.lines.iter().find(|now| now.name == line.name);
                let was = made.lines.contains(line);
                assert!(was || now == Some(line), "{line:?} {shown}");
            }
            assert_eq!(
                run(&updated, Some((&base, &new.0)), &new).0,
                updated,
                "again {shown}"
            );
        }
    }

    #[test]
    fn a_path_from_another_pc_can_mean_several_files() {
        let mut any = Entry::default();
        assert_eq!(
            keys(&any, r"D:\Data\Skyrim\Data\Meshes\a.nif"),
            ["skyrim/data/meshes/a.nif", "meshes/a.nif"]
        );
        assert_eq!(keys(&any, r"meshes\a.nif"), ["meshes/a.nif"]);
        assert!(keys(&any, r"D:\Skyrim\a.nif").is_empty());
        any.details.kind = "enb".into();
        let found = keys(&any, r"D:\Skyrim\d3d11.dll");
        assert_eq!(found, ["root/skyrim/d3d11.dll", "root/d3d11.dll"]);
    }
}
