//! What each profile was set to after every change, so that two moments can be compared and an
//! older one restored. The record of events keeps it, so no profile depends on it.
#[cfg(test)]
mod tests;

use crate::{
    events::{self, Events},
    library,
    logs::{self, Level, Source},
    mutate,
    path_key::fold,
    plugins::{self, Line},
    priority::{self, Hidden},
    profile_data, read_rows,
    runs::MADE,
    snapshot, Action, Failure, Policy, Profile, Result, Row, Rule, Store, Target, Workspace,
};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    io::{Read, Write},
    path::Path,
};

#[derive(Clone, Debug, PartialEq)]
struct Version {
    variant_id: String,
    mod_id: String,
    name: String,
    version: String,
}
impl Version {
    fn label(&self) -> String {
        format!("{} {}", self.name, self.version)
    }
}

/// What a profile is set to.
#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    /// From the lowest to the highest priority, and whether each one is on.
    mods: Vec<(Version, bool)>,
    rules: Vec<Rule>,
    /// The version that was chosen for a file.
    winners: BTreeMap<String, String>,
    hidden: Hidden,
    plugins: Vec<(String, bool)>,
}
/// How a state is saved. Versions have numbers there, which take little space.
#[derive(Deserialize, Serialize)]
struct Saved {
    mods: Vec<(i64, bool)>,
    rules: Vec<Rule>,
    winners: BTreeMap<String, i64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    hidden: Hidden,
    plugins: Vec<(String, bool)>,
}

/// A profile right after an event, or as it is now if there is none.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Moment {
    pub profile_id: String,
    pub event: Option<i64>,
}

/// How two lists differ that have each name at most once.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Changes {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// Turned on and off, among those that both lists have.
    pub on: Vec<String>,
    pub off: Vec<String>,
    /// The fewest that have to move to get from one order to the other.
    pub moved: Vec<String>,
}
#[derive(Debug, PartialEq, Serialize)]
pub struct Updated {
    pub name: String,
    pub from: String,
    pub to: String,
}
/// The mod that wins a file, where the user chose one.
#[derive(Debug, PartialEq, Serialize)]
pub struct Winner {
    pub path: String,
    pub from: Option<String>,
    pub to: Option<String>,
}
#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Difference {
    pub mods: Changes,
    /// Mods with another version than before.
    pub updated: Vec<Updated>,
    /// The first mod of a rule loads before the second.
    pub rules_added: Vec<(String, String)>,
    pub rules_removed: Vec<(String, String)>,
    pub winners: Vec<Winner>,
    /// A mod and a path. These files are left out now, and those take part again.
    pub hidden: Vec<(String, String)>,
    pub shown: Vec<(String, String)>,
    pub plugins: Changes,
}
impl Difference {
    /// Without what is zero.
    fn counts(&self) -> Map<String, Value> {
        let (mods, plugins) = (&self.mods, &self.plugins);
        [
            ("added", mods.added.len()),
            ("removed", mods.removed.len()),
            ("on", mods.on.len()),
            ("off", mods.off.len()),
            ("updated", self.updated.len()),
            ("moved", mods.moved.len()),
            ("rules", self.rules_added.len() + self.rules_removed.len()),
            ("winners", self.winners.len()),
            ("hidden", self.hidden.len()),
            ("shown", self.shown.len()),
            ("pluginsAdded", plugins.added.len()),
            ("pluginsRemoved", plugins.removed.len()),
            ("pluginsOn", plugins.on.len()),
            ("pluginsOff", plugins.off.len()),
            ("pluginsMoved", plugins.moved.len()),
        ]
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(name, count)| (name.to_owned(), count.into()))
        .collect()
    }
}

#[derive(Debug, Serialize)]
pub struct Restored {
    pub workspace: Workspace,
    /// What the profile had then and the library no longer has.
    pub missing: Vec<String>,
    /// Mods with the output of a tool where only a newer version is left, which is in the profile.
    pub newer: Vec<String>,
}

impl State {
    fn now(db: &Connection, library: &Path, id: &str) -> Result<Self> {
        let mut find = db.prepare("SELECT mod_id,name,version FROM variants WHERE id=?1")?;
        let mods = read_rows(db, id)?.into_iter().map(|row| {
            find.query_row([&row.variant_id], |r| {
                let version = Version {
                    variant_id: row.variant_id.clone(),
                    mod_id: r.get(0)?,
                    name: r.get(1)?,
                    version: r.get(2)?,
                };
                Ok((version, row.enabled))
            })
        });
        let mods = mods.collect::<rusqlite::Result<_>>()?;
        let policy = priority::read(db, id)?;
        // Looking for the list would create the folder of the profile.
        let list = match library.join("profiles").join(id).is_dir() {
            true => profile_data::plugin_list(library, id)?,
            false => None,
        };
        let lines = plugins::parse(&list.unwrap_or_default()).into_iter();
        Ok(Self {
            mods,
            rules: policy.rules,
            winners: policy.overrides,
            hidden: policy.hidden.unwrap_or_default(),
            plugins: lines.map(|line| (line.name, line.enabled)).collect(),
        })
    }

    /// What the profile was set to right after this event. Nothing if nobody knows.
    fn at(db: &Connection, id: &str, event: i64) -> rusqlite::Result<Option<Self>> {
        let blob: Option<Vec<u8>> = db
            .query_row(
                "SELECT state FROM states WHERE profile_id=?1 AND event_id<=?2
                 ORDER BY event_id DESC LIMIT 1",
                params![id, event],
                |r| r.get(0),
            )
            .optional()?;
        let Some(blob) = blob else { return Ok(None) };
        let mut text = Vec::new();
        let read = ZlibDecoder::new(&blob[..]).read_to_end(&mut text);
        let saved = read.ok().and_then(|_| serde_json::from_slice(&text).ok());
        let Some(Saved {
            mods,
            rules,
            winners,
            hidden,
            plugins,
        }) = saved
        else {
            logs::error(format!("Record of events: a damaged state of {id}"));
            return Ok(None);
        };
        let sql = "SELECT variant_id,mod_id,name,version FROM versions WHERE id=?1";
        let mut find = db.prepare_cached(sql)?;
        let mods: Vec<(i64, Version, bool)> = mods
            .into_iter()
            .map(|(number, on)| {
                find.query_row([number], |r| {
                    let version = Version {
                        variant_id: r.get(0)?,
                        mod_id: r.get(1)?,
                        name: r.get(2)?,
                        version: r.get(3)?,
                    };
                    Ok((number, version, on))
                })
            })
            .collect::<rusqlite::Result<_>>()?;
        let ids: HashMap<i64, &str> = mods
            .iter()
            .map(|(n, v, _)| (*n, v.variant_id.as_str()))
            .collect();
        let winners = winners.into_iter();
        Ok(Some(Self {
            winners: winners
                .filter_map(|(path, number)| Some((path, (*ids.get(&number)?).to_owned())))
                .collect(),
            mods: mods.into_iter().map(|(_, v, on)| (v, on)).collect(),
            rules,
            hidden,
            plugins,
        }))
    }

    fn save(&self, db: &Connection, id: &str, event: i64) -> rusqlite::Result<()> {
        let sql = "SELECT id,name=?2 AND version=?3 FROM versions WHERE variant_id=?1";
        let mut find = db.prepare_cached(sql)?;
        let mut add = db.prepare_cached(
            "INSERT INTO versions(variant_id,mod_id,name,version) VALUES(?1,?2,?3,?4)
             ON CONFLICT(variant_id) DO UPDATE SET name=excluded.name,version=excluded.version
             RETURNING id",
        )?;
        let mut numbers = HashMap::new();
        let mut mods = Vec::new();
        for (v, on) in &self.mods {
            let known = find.query_row(params![v.variant_id, v.name, v.version], |r| {
                Ok((r.get(0)?, r.get(1)?))
            });
            let number: i64 = match known.optional()? {
                Some((number, true)) => number,
                _ => add.query_row(params![v.variant_id, v.mod_id, v.name, v.version], |r| {
                    r.get(0)
                })?,
            };
            numbers.insert(v.variant_id.as_str(), number);
            mods.push((number, *on));
        }
        let winners = self.winners.iter();
        let saved = Saved {
            mods,
            rules: self.rules.clone(),
            winners: winners
                .filter_map(|(path, id)| Some((path.clone(), *numbers.get(id.as_str())?)))
                .collect(),
            hidden: self.hidden.clone(),
            plugins: self.plugins.clone(),
        };
        let mut blob = ZlibEncoder::new(Vec::new(), Compression::default());
        let written = blob.write_all(json!(saved).to_string().as_bytes());
        let blob = written.and_then(|()| blob.finish());
        db.prepare_cached("INSERT INTO states(event_id,profile_id,state) VALUES(?1,?2,?3)")?
            .execute(params![event, id, blob.unwrap_or_default()])?;
        Ok(())
    }

    fn compare(&self, new: &Self) -> Difference {
        let mods = |state: &Self| -> Vec<_> {
            let item = |(v, on): &(Version, bool)| (v.mod_id.clone(), v.label(), *on);
            state.mods.iter().map(item).collect()
        };
        let plugins = |state: &Self| -> Vec<_> {
            let item = |(name, on): &(String, bool)| (fold(name), name.clone(), *on);
            state.plugins.iter().map(item).collect()
        };
        let versions = |state: &Self| -> HashMap<String, Version> {
            let each = state.mods.iter();
            each.map(|(v, _)| (v.mod_id.clone(), v.clone())).collect()
        };
        let (old_versions, new_versions) = (versions(self), versions(new));
        let updated = new.mods.iter().filter_map(|(v, _)| {
            let old = old_versions.get(&v.mod_id)?;
            (old.variant_id != v.variant_id).then(|| Updated {
                name: v.name.clone(),
                from: old.version.clone(),
                to: v.version.clone(),
            })
        });

        let name = |id: &String| {
            let version = new_versions.get(id).or(old_versions.get(id));
            version.map_or_else(|| id.clone(), |v| v.name.clone())
        };
        let hidden = |a: &Self, b: &Self| -> Vec<_> {
            let all = a.hidden.iter();
            let all = all.flat_map(|(id, keys)| keys.iter().map(move |key| (id, key)));
            let only = all.filter(|(id, key)| !b.hidden.get(*id).is_some_and(|k| k.contains(*key)));
            only.map(|(id, key)| (name(id), key.clone())).collect()
        };
        let rules = |a: &Self, b: &Self| -> Vec<_> {
            let only = a.rules.iter().filter(|rule| !b.rules.contains(rule));
            only.map(|r| (name(&r.before), name(&r.after))).collect()
        };
        let winner = |state: &Self, path: &String| {
            let id = state.winners.get(path)?;
            let version = state.mods.iter().find(|(v, _)| v.variant_id == *id);
            Some(version.map_or_else(|| id.clone(), |(v, _)| v.label()))
        };
        let paths: BTreeSet<_> = self.winners.keys().chain(new.winners.keys()).collect();
        let winners = paths.into_iter().filter_map(|path| {
            let (from, to) = (winner(self, path), winner(new, path));
            (from != to).then(|| Winner {
                path: path.clone(),
                from,
                to,
            })
        });
        Difference {
            mods: changes(&mods(self), &mods(new)),
            updated: updated.collect(),
            rules_added: rules(new, self),
            rules_removed: rules(self, new),
            winners: winners.collect(),
            hidden: hidden(new, self),
            shown: hidden(self, new),
            plugins: changes(&plugins(self), &plugins(new)),
        }
    }
}

/// A key, a name to show and whether it is on.
type Item = (String, String, bool);
fn changes(old: &[Item], new: &[Item]) -> Changes {
    let before: HashMap<&str, (usize, bool)> = old
        .iter()
        .zip(0..)
        .map(|((key, _, on), at)| (key.as_str(), (at, *on)))
        .collect();
    let after: HashSet<&str> = new.iter().map(|(key, ..)| key.as_str()).collect();
    let mut changes = Changes::default();
    let removed = old.iter().filter(|(key, ..)| !after.contains(key.as_str()));
    changes.removed = removed.map(|(_, name, _)| name.clone()).collect();
    let mut common = Vec::new();
    for (key, name, on) in new {
        let Some(&(at, was_on)) = before.get(key.as_str()) else {
            changes.added.push(name.clone());
            continue;
        };
        common.push((at, name));
        match (was_on, on) {
            (false, true) => changes.on.push(name.clone()),
            (true, false) => changes.off.push(name.clone()),
            _ => (),
        }
    }
    let places: Vec<usize> = common.iter().map(|(at, _)| *at).collect();
    let moved = common.iter().zip(in_place(&places));
    let moved = moved.filter(|(_, stays)| !stays);
    changes.moved = moved.map(|((_, name), _)| (*name).clone()).collect();
    changes
}
/// Marks the items of a longest rising series. All others have to move to get in order.
pub(crate) fn in_place(places: &[usize]) -> Vec<bool> {
    // The item that ends the lowest series of each length, and what comes before each item.
    let mut ends: Vec<usize> = Vec::new();
    let mut before = Vec::with_capacity(places.len());
    for (at, place) in places.iter().enumerate() {
        let length = ends.partition_point(|&end| places[end] < *place);
        before.push(length.checked_sub(1).map(|last| ends[last]));
        match ends.get_mut(length) {
            Some(end) => *end = at,
            None => ends.push(at),
        }
    }
    let mut stays = vec![false; places.len()];
    let mut next = ends.last().copied();
    while let Some(at) = next {
        stays[at] = true;
        next = before[at];
    }
    stays
}

/// Adds what a profile is set to now to the record, unless nothing changed. Nothing depends on
/// that, so problems only go into the log.
pub(crate) fn remember(
    db: &Connection,
    library: &Path,
    events: &Events,
    profile: (&Target, &str),
    action: &str,
    mut details: Map<String, Value>,
) {
    let (target, name) = profile;
    let state = match State::now(db, library, &target.id) {
        Ok(state) => state,
        Err(failure) => {
            return logs::error(format!("Record of {name}: {}", failure.message));
        }
    };
    events.write(|db| {
        let tx = db.transaction()?;
        let old = State::at(&tx, &target.id, i64::MAX)?;
        let changed = old.as_ref() != Some(&state);
        if !changed && action != "renamed" {
            return Ok(());
        }
        details.insert("action".into(), action.into());
        let counts = old.unwrap_or_default().compare(&state).counts();
        let text: Vec<_> = counts
            .iter()
            .map(|(what, n)| format!("{n} {what}"))
            .collect();
        details.extend(counts);
        let event = events::insert(&tx, "profile", name, Some(target), &details.into())?;
        if changed {
            state.save(&tx, &target.id, event)?;
        }
        tx.commit()?;
        let _tag = logs::tag(event);
        let text = format!("Profile “{name}” {action}: {}", text.join(", "));
        logs::write(Level::Info, Source::Atrium, text);
        Ok(())
    });
}

/// Adds changes that nobody recorded, for example those of an older Atrium.
pub(crate) fn catch_up(db: &Connection, library: &Path, events: &Events) -> Result<()> {
    let mut profiles = db.prepare("SELECT id,revision,name FROM profiles")?;
    let mut rows = profiles.query([])?;
    while let Some(row) = rows.next()? {
        let target = Target {
            id: row.get(0)?,
            revision: row.get(1)?,
        };
        let name: String = row.get(2)?;
        remember(db, library, events, (&target, &name), "found", Map::new());
    }
    Ok(())
}

/// What an action does to a profile, for the record.
pub(crate) struct Note {
    action: &'static str,
    /// None for a new profile.
    id: Option<String>,
    old_name: String,
}
impl Note {
    pub(crate) fn before(db: &Connection, action: &Action) -> rusqlite::Result<Option<Self>> {
        let (action, target) = match action {
            Action::Create { .. } => ("created", None),
            Action::Save { target, .. } => ("changed", Some(target)),
            Action::Rename { target, .. } => ("renamed", Some(target)),
            Action::Delete { target } => ("deleted", Some(target)),
            _ => return Ok(None),
        };
        let id = target.map(|target| target.id.clone());
        let sql = "SELECT name FROM profiles WHERE id=?1";
        let old_name = db.query_row(sql, [&id], |r| r.get(0)).optional()?;
        Ok(Some(Self {
            action,
            id,
            old_name: old_name.unwrap_or_default(),
        }))
    }
}

impl Store {
    pub(crate) fn note(&self, note: Note, view: &Workspace) {
        let id = note.id.as_ref().or(view.selected_id.as_ref());
        let Some(profile) = view.profiles.iter().find(|p| Some(&p.id) == id) else {
            let details = json!({ "action": note.action });
            return self.2.add("profile", &note.old_name, None, details);
        };
        let mut details = Map::new();
        if note.action == "renamed" {
            details.insert("from".into(), note.old_name.into());
        }
        self.remember(profile, note.action, details);
    }
    fn remember(&self, profile: &Profile, action: &str, details: Map<String, Value>) {
        let target = Target {
            id: profile.id.clone(),
            revision: profile.revision,
        };
        let profile = (&target, profile.name.as_str());
        remember(&self.0, &self.1, &self.2, profile, action, details);
    }

    /// Notes a change of a profile that no action made.
    pub(crate) fn remember_now(&self, id: &str, action: &str) -> Result<()> {
        let view = snapshot(&self.0)?;
        if let Some(profile) = view.profiles.iter().find(|profile| profile.id == id) {
            self.remember(profile, action, Map::new());
        }
        Ok(())
    }

    fn state(&self, moment: &Moment) -> Result<State> {
        let Some(event) = moment.event else {
            return State::now(&self.0, &self.1, &moment.profile_id);
        };
        let state = State::at(&self.2.db(), &moment.profile_id, event)?;
        state.ok_or(Failure::new(
            "NO_STATE",
            "Atrium has no record of this profile from that time.",
        ))
    }

    /// What has to change to get from one to the other. They can be of different profiles.
    pub fn compare_profiles(&self, from: &Moment, to: &Moment) -> Result<Difference> {
        Ok(self.state(from)?.compare(&self.state(to)?))
    }

    /// Sets a profile to what it was, or to what another one was. This is a change like any other,
    /// so it can be taken back in the same way.
    pub fn restore_profile(&mut self, target: Target, moment: &Moment) -> Result<Restored> {
        let state = self.state(moment)?;
        let _guard = library::lock(&self.1)?;
        crate::check(&self.0, &target)?;
        let mut again = HashMap::new();
        for (version, _) in &state.mods {
            let (sql, id) = ("SELECT 1 FROM variants WHERE id=?1", &version.variant_id);
            if !self.0.prepare_cached(sql)?.exists([id])? {
                let own = self.again(id, &version.mod_id)?;
                again.extend(own.map(|own| (id, own)));
            }
        }
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (mut rows, mut missing, mut newer) = (Vec::new(), Vec::new(), Vec::new());
        let (mut families, mut on) = (HashSet::new(), HashSet::new());
        {
            let mut find = tx.prepare("SELECT 1 FROM variants WHERE id=?1")?;
            // Atrium deletes the old output of a tool. What the profile has now of it, or else the
            // newest, is better than none.
            let mut other = tx.prepare(
                "SELECT v.id FROM variants v JOIN archives a ON a.variant_id=v.id
                 LEFT JOIN profile_mods p ON p.variant_id=v.id AND p.profile_id=?3
                 WHERE v.mod_id=?1 AND ?2 LIKE ?4||'%' AND v.id LIKE ?4||'%'
                 ORDER BY p.profile_id IS NULL,a.added DESC LIMIT 1",
            )?;
            for (version, enabled) in &state.mods {
                let mut id = version.variant_id.clone();
                if find.exists([&id])? {
                    if *enabled {
                        on.insert(version.variant_id.as_str());
                    }
                } else if let Some(own) = again.remove(&id) {
                    id = own;
                } else {
                    let args = [&version.mod_id, &id, &target.id, MADE];
                    let Some(output) = other.query_row(args, |r| r.get(0)).optional()? else {
                        missing.push(version.label());
                        continue;
                    };
                    newer.push(version.name.clone());
                    id = output;
                }
                families.insert(version.mod_id.as_str());
                rows.push(Row {
                    variant_id: id,
                    enabled: *enabled,
                });
            }
        }
        let rules = state.rules.iter().filter(|rule| {
            [&rule.before, &rule.after]
                .iter()
                .all(|id| families.contains(id.as_str()))
        });
        let winners = state.winners.iter();
        let policy = Policy {
            rules: rules.cloned().collect(),
            overrides: winners
                .filter(|(_, id)| on.contains(id.as_str()))
                .map(|(path, id)| (path.clone(), id.clone()))
                .collect(),
            hidden: Some(state.hidden.clone()),
        };
        let id = target.id.clone();
        let policy = Some(policy);
        mutate(
            &tx,
            Action::Save {
                target,
                rows,
                policy,
            },
        )?;
        let lines = state.plugins.iter().map(|(name, enabled)| Line {
            name: name.clone(),
            enabled: *enabled,
        });
        let lines: Vec<_> = lines.collect();
        if !lines.is_empty() || profile_data::plugin_list(&self.1, &id)?.is_some() {
            profile_data::save_plugin_list(&self.1, &id, &plugins::write(&lines))?;
        }
        let workspace = snapshot(&tx)?;
        tx.commit()?;
        if let Some(profile) = workspace.profiles.iter().find(|p| p.id == id) {
            let details = json!({ "event": moment.event, "missing": missing, "newer": newer });
            let details = details.as_object().cloned().unwrap_or_default();
            self.remember(profile, "restored", details);
        }
        Ok(Restored {
            workspace,
            missing,
            newer,
        })
    }
}
