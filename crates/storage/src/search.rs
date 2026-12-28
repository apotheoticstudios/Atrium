//! Finds the mod that causes a problem, by leaving out half of the suspects each time.
//!
//! This happens in a copy of the profile, so that the user's own one stays as it is. Mods come
//! after those that they need, and each trial has the first ones of that order. So no trial lacks
//! anything that its mods need. With 1,000 suspects it takes about ten starts of Skyrim.
//!
//! It finds a single mod. If a problem needs two of them, it ends at one of the two.
use crate::{
    check, path_key::fold, priority, read_rows, Action, Failure, Inspect, Policy, Result, Row,
    Store, Target, Workspace,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    /// The problem did not come up.
    Good,
    Bad,
    /// Nobody can tell. The next trial has other mods.
    Unclear,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct State {
    /// The profile that has the problem, as it was at the start.
    profile: String,
    rows: Vec<Row>,
    policy: Policy,
    /// Those that each mod needs, by version.
    needs: BTreeMap<String, BTreeSet<String>>,
    /// Mods after those that they need.
    suspects: Vec<String>,
    /// How many of them the current trial has.
    on: usize,
    trials: Vec<(usize, Answer)>,
}

/// A search as it stands.
#[derive(Debug, Serialize)]
pub struct Search {
    pub profile: String,
    /// The profile to deploy and start.
    pub trial: String,
    /// Versions of mods.
    pub suspects: Vec<String>,
    /// Those that are on in this trial. The problem comes from one of them if it comes up again.
    pub on: Vec<String>,
    /// How many trials there were, and how many more it takes at least.
    pub trials: usize,
    pub left: u32,
    /// Only one is left, or those left need each other.
    pub done: bool,
}

const NONE: Failure = Failure::new("NO_SEARCH", "This search is over. Start a new one.");

impl State {
    fn view(&self, trial: &str) -> Search {
        let count = self.suspects.len();
        Search {
            profile: self.profile.clone(),
            trial: trial.into(),
            suspects: self.suspects.clone(),
            on: self.suspects[..self.on].to_vec(),
            trials: self.trials.len(),
            left: count.next_power_of_two().trailing_zeros(),
            done: count <= 1,
        }
    }
    fn answer(&mut self, answer: Answer) {
        self.trials.push((self.on, answer));
        match answer {
            Answer::Bad => self.suspects.truncate(self.on),
            Answer::Good => drop(self.suspects.drain(..self.on)),
            Answer::Unclear => {
                // Two thirds, then one third, and so on.
                let unclear = self
                    .trials
                    .iter()
                    .rev()
                    .take_while(|(_, a)| *a == Answer::Unclear);
                let part = if unclear.count() % 2 == 1 { 2 } else { 1 };
                self.on = (self.suspects.len() * part / 3).max(1);
                return;
            }
        }
        self.on = self.suspects.len() / 2;
    }
    /// The rows of the trial. What needs a mod that is off is off too.
    fn trial(&self) -> (Vec<Row>, Policy) {
        let mut off: HashSet<&String> = self.suspects[self.on..].iter().collect();
        loop {
            let before = off.len();
            let lacks = |needs: &BTreeSet<String>| needs.iter().any(|id| off.contains(id));
            let more: Vec<_> = self
                .needs
                .iter()
                .filter(|(_, needs)| lacks(needs))
                .collect();
            off.extend(more.into_iter().map(|(id, _)| id));
            if off.len() == before {
                break;
            }
        }
        let mut rows = self.rows.clone();
        for row in &mut rows {
            row.enabled &= !off.contains(&row.variant_id);
        }
        let on: HashSet<_> = rows
            .iter()
            .filter(|r| r.enabled)
            .map(|r| &r.variant_id)
            .collect();
        let mut policy = self.policy.clone();
        policy.overrides.retain(|_, id| on.contains(id));
        (rows, policy)
    }
}

impl Store {
    /// Starts a search in a copy of the profile. The suspects are versions of mods, for example
    /// those that changed since the last run that went well. None means every mod that is on.
    pub fn begin_search(
        &mut self,
        target: &Target,
        suspects: Option<Vec<String>>,
    ) -> Result<Search> {
        let request = Inspect {
            target: target.clone(),
            draft: None,
        };
        let analysis = self.inspect(request, None)?.analysis;
        let analysis = analysis.ok_or(Failure::new(
            "RULE_CYCLE",
            "Resolve priority cycles in Conflicts.",
        ))?;
        let plugins = self.load_order(&target.id, &analysis)?;
        let owner: HashMap<_, _> = plugins
            .iter()
            .filter_map(|plugin| Some((fold(&plugin.name), plugin.variant_id.clone()?)))
            .collect();
        let mut needs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for plugin in &plugins {
            let Some(id) = &plugin.variant_id else {
                continue;
            };
            let masters = plugin
                .masters
                .iter()
                .filter_map(|name| owner.get(&fold(name)));
            needs
                .entry(id.clone())
                .or_default()
                .extend(masters.filter(|m| *m != id).cloned());
        }
        // SKSE does not load most DLLs without the Address Library.
        let is_library =
            |key: &str| key.starts_with("skse/plugins/version") && key.ends_with(".bin");
        let library = analysis.files.iter().find(|file| is_library(&file.key));
        if let Some(library) = library.map(|file| &file.winner_id) {
            for file in &analysis.files {
                let dll = file.key.starts_with("skse/plugins/") && file.key.ends_with(".dll");
                if dll && file.winner_id != *library {
                    needs
                        .entry(file.winner_id.clone())
                        .or_default()
                        .insert(library.clone());
                }
            }
        }

        let rows = read_rows(&self.0, &target.id)?;
        let wanted = suspects.map(|ids| ids.into_iter().collect::<HashSet<_>>());
        let is_suspect = |id: &String| wanted.as_ref().is_none_or(|ids| ids.contains(id));
        let mut suspects = Vec::new();
        let mut waiting: Vec<_> = rows
            .iter()
            .filter(|row| row.enabled)
            .map(|r| r.variant_id.clone())
            .collect();
        let mut placed = HashSet::new();
        while !waiting.is_empty() {
            let ready = |id: &String| {
                let needed = needs.get(id).into_iter().flatten();
                needed
                    .filter(|id| waiting.contains(id))
                    .all(|id| placed.contains(id))
            };
            let (mut next, rest): (Vec<_>, Vec<_>) = waiting.iter().cloned().partition(ready);
            if next.is_empty() {
                // They need each other.
                next = rest.clone();
            }
            placed.extend(next.iter().cloned());
            suspects.extend(next.into_iter().filter(&is_suspect));
            waiting.retain(|id| !placed.contains(id));
        }
        if suspects.len() < 2 {
            return Err(Failure::new(
                "NO_SUSPECTS",
                "A search needs at least two mods that are on in this profile.",
            ));
        }
        let state = State {
            profile: target.id.clone(),
            on: suspects.len() / 2,
            policy: priority::read(&self.0, &target.id)?,
            rows,
            needs,
            suspects,
            trials: Vec::new(),
        };
        let name = self.free_name("Search")?;
        let source = Some(target.clone());
        let view = self.execute(Action::Create { name, source })?;
        let trial = view.selected_id.unwrap_or_default();
        self.note_search(&state, "begun");
        self.try_out(&trial, &state)
    }
    pub(crate) fn free_name(&self, name: &str) -> Result<String> {
        let mut find = self
            .0
            .prepare("SELECT 1 FROM profiles WHERE name=?1 COLLATE NOCASE")?;
        let mut free = name.to_owned();
        let mut n = 1;
        while find.exists([&free])? {
            n += 1;
            free = format!("{name} {n}");
        }
        Ok(free)
    }
    fn note_search(&self, state: &State, what: &str) {
        let details = json!({
            "action": what,
            "suspects": state.suspects.len(),
            "trials": state.trials.len(),
        });
        self.2.add("search", "Search for a mod", None, details);
    }
    /// Sets the copy to the current trial.
    fn try_out(&mut self, trial: &str, state: &State) -> Result<Search> {
        let sql = "SELECT revision FROM profiles WHERE id=?1";
        let revision = self.0.query_row(sql, [trial], |r| r.get(0)).optional()?;
        let target = Target {
            id: trial.into(),
            revision: revision.ok_or(NONE)?,
        };
        let (rows, policy) = state.trial();
        let policy = Some(policy);
        self.execute(Action::Save {
            target,
            rows,
            policy,
        })?;
        self.0.execute(
            "INSERT OR REPLACE INTO searches VALUES(?1,?2)",
            params![trial, json!(state).to_string()],
        )?;
        Ok(state.view(trial))
    }
    fn search_state(&self, trial: &str) -> Result<State> {
        let sql = "SELECT state FROM searches WHERE trial=?1";
        let state: Option<String> = self.0.query_row(sql, [trial], |r| r.get(0)).optional()?;
        state
            .and_then(|state| serde_json::from_str(&state).ok())
            .ok_or(NONE)
    }

    /// Searches that are not over.
    pub fn searches(&self) -> Result<Vec<Search>> {
        let mut find = self
            .0
            .prepare("SELECT trial FROM searches ORDER BY rowid")?;
        let trials = find.query_map([], |r| r.get::<_, String>(0))?;
        let trials = trials.collect::<rusqlite::Result<Vec<_>>>()?;
        trials
            .iter()
            .map(|trial| Ok(self.search_state(trial)?.view(trial)))
            .collect()
    }

    /// Says how the current trial went, and sets the copy to the next one.
    pub fn answer_search(&mut self, trial: &str, answer: Answer) -> Result<Search> {
        let mut state = self.search_state(trial)?;
        if state.suspects.len() > 1 {
            state.answer(answer);
        }
        self.note_search(&state, "answered");
        self.try_out(trial, &state)
    }

    /// Ends a search and deletes the copy. It must not be in the game any more.
    pub fn end_search(&mut self, trial: &str) -> Result<Workspace> {
        let state = self.search_state(trial)?;
        let sql = "SELECT revision FROM profiles WHERE id=?1";
        let revision = self.0.query_row(sql, [trial], |r| r.get(0))?;
        let target = Target {
            id: trial.into(),
            revision,
        };
        check(&self.0, &target)?;
        let view = self.execute(Action::Delete { target })?;
        self.note_search(&state, "ended");
        let id = state.profile;
        match view.profiles.iter().any(|profile| profile.id == id) {
            true => self.execute(Action::Select { id }),
            false => Ok(view),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::tests::{plugin, World};

    #[test]
    fn a_search_finds_the_mod_and_never_lacks_a_master() {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
        let mut ids = Vec::new();
        // The first ones need the last one.
        for n in 0..9 {
            let name = format!("Mod{n}.esp");
            let files = plugin(0, if n < 3 { &["Base.esp"] } else { &[] });
            ids.push(world.add(&format!("Mod {n}"), &[(&name, &files)]));
        }
        ids.push(world.add("Base", &[("Base.esp", &plugin(0, &[]))]));
        let own = world.store.execute(Action::Load).unwrap().profiles[0]
            .rows
            .clone();

        for culprit in &ids {
            let target = world.target();
            let mut search = world.store.begin_search(&target, None).unwrap();
            assert_eq!((search.suspects.len(), search.left), (10, 4));
            let mut unclear = true;
            while !search.done {
                let view = world.store.execute(Action::Load).unwrap();
                let trial = view.profiles.iter().find(|p| p.id == search.trial).unwrap();
                let on: HashSet<_> = trial
                    .rows
                    .iter()
                    .filter(|r| r.enabled)
                    .map(|r| &r.variant_id)
                    .collect();
                assert!(search.on.iter().all(|id| on.contains(id)));
                assert!(on.contains(&ids[9]) || ids[..3].iter().all(|id| !on.contains(id)));
                let answer = match on.contains(culprit) {
                    _ if unclear => Answer::Unclear,
                    true => Answer::Bad,
                    false => Answer::Good,
                };
                unclear = false;
                search = world.store.answer_search(&search.trial, answer).unwrap();
                assert!(search.trials < 7, "{search:?}");
            }
            assert_eq!(search.suspects, [culprit.clone()]);
            assert_eq!(world.store.searches().unwrap().len(), 1);
            let view = world.store.end_search(&search.trial).unwrap();
            assert_eq!(view.selected_id.as_deref(), Some("default"));
            assert_eq!(view.profiles.len(), 1);
            assert_eq!(view.profiles[0].rows, own);
            assert!(world.store.searches().unwrap().is_empty());
        }
        let target = world.target();
        let one = world
            .store
            .begin_search(&target, Some(vec![ids[0].clone()]));
        assert_eq!(one.unwrap_err().code, "NO_SUSPECTS");
        assert_eq!(
            world
                .store
                .answer_search("gone", Answer::Bad)
                .unwrap_err()
                .code,
            "NO_SEARCH"
        );
    }
}
