//! What the user wants of a collection: which of its mods, and in which profile. The library keeps
//! that from the first click on, so that an installation can stop at any moment and go on later.
use super::{
    left_to_user,
    manifest::{tidy, Entry, Manifest},
    related, Note, Place, State, Used, GONE,
};
use crate::{library, Action, Result, Store, Target};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// What the user chose in the dialog.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Plan {
    /// Its ID, if the library has it already.
    pub collection: Option<String>,
    /// Its name and number on Nexus Mods.
    pub slug: Option<String>,
    pub revision: Option<u32>,
    pub name: String,
    /// The profile that it goes into, or the name of a new one. Without either, it goes into those
    /// that have it or another revision of it.
    pub profile: Option<String>,
    pub new_profile: Option<String>,
    pub without: Vec<Left>,
}
/// A mod that the user leaves out.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Left {
    /// Its position.
    At(usize),
    /// What Nexus Mods says about it, as long as the collection itself is not here.
    Page { file: Option<u32>, name: String },
}
impl Left {
    fn is(&self, at: usize, entry: &Entry) -> bool {
        match self {
            Self::At(own) => *own == at,
            Self::Page {
                file: Some(file), ..
            } => entry.optional && entry.source.file_id == Some(*file),
            Self::Page { name, .. } => entry.optional && entry.name == *name,
        }
    }
}
fn positions(mods: &[Entry], without: &[Left]) -> BTreeSet<usize> {
    let mods = mods.iter().enumerate();
    let left = mods.filter(|(at, entry)| without.iter().any(|left| left.is(*at, entry)));
    left.map(|(at, _)| at).collect()
}

/// The plan for a collection, as the library keeps it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Install {
    pub id: i64,
    /// Nothing until its file is here.
    pub collection: Option<String>,
    pub name: String,
    pub slug: Option<String>,
    pub revision: Option<u32>,
    /// Whether its profiles have everything that is installed.
    pub over: bool,
    /// What to know about its mods and its profiles.
    pub notes: Vec<Note>,
}
const COLUMNS: &str = "id,collection_id,name,slug,revision,over,notes,used";
fn install(r: &Row<'_>) -> rusqlite::Result<Install> {
    let mut notes = read(&r.get::<_, String>(6)?);
    notes.extend(read(&r.get::<_, String>(7)?));
    Ok(Install {
        id: r.get(0)?,
        collection: r.get(1)?,
        name: r.get(2)?,
        slug: r.get(3)?,
        revision: r.get(4)?,
        over: r.get(5)?,
        notes,
    })
}
/// Only Atrium wrote these texts. One that is damaged is no reason to stop.
fn read<T: for<'a> Deserialize<'a>>(text: &str) -> Vec<T> {
    serde_json::from_str(text).unwrap_or_default()
}
fn write<T: Serialize>(list: &[T]) -> String {
    serde_json::to_string(list).expect("plain data")
}
/// Notes about the collection itself, as the library keeps them.
fn about_all(notes: &[String]) -> String {
    let notes = notes.iter().map(|message| Note {
        message: message.clone(),
        names: Vec::new(),
    });
    write(&notes.collect::<Vec<_>>())
}
/// Joins what is said about several mods or profiles.
fn join(notes: &mut Vec<Note>, more: Vec<Note>) {
    for note in more {
        match notes.iter_mut().find(|own| own.message == note.message) {
            Some(own) => {
                own.names.extend(note.names);
                own.names.sort();
                own.names.dedup();
            }
            None => notes.push(note),
        }
    }
}

/// Connects a plan with its collection, which just arrived.
pub(super) fn link(
    db: &Connection,
    id: &str,
    (slug, revision): (&str, u32),
    manifest: &Manifest,
    notes: &[String],
) -> Result<()> {
    // The library can have this very file already, with a plan of its own.
    let waiting = "SELECT id,without FROM collection_installs
                   WHERE collection_id IS NULL AND lower(slug)=lower(?1) AND revision=?2";
    let waiting = db.query_row(waiting, params![slug, revision], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    });
    let Some((plan, without)) = waiting.optional()? else {
        return Ok(());
    };
    let left = positions(&manifest.mods, &read(&without));
    let left: Vec<_> = left.into_iter().map(Left::At).collect();
    db.execute(
        "DELETE FROM collection_installs WHERE collection_id=?1",
        [id],
    )?;
    db.execute(
        "UPDATE collection_installs SET collection_id=?2,without=?3,notes=?4 WHERE id=?1",
        params![plan, id, write(&left), about_all(notes)],
    )?;
    Ok(())
}

impl Store {
    pub fn installs(&self) -> Result<Vec<Install>> {
        let query = format!("SELECT {COLUMNS} FROM collection_installs ORDER BY id DESC");
        let mut query = self.0.prepare(&query)?;
        let all = query.query_map([], install)?;
        Ok(all.collect::<rusqlite::Result<_>>()?)
    }
    pub fn install_plan(&self, id: i64) -> Result<Install> {
        let query = format!("SELECT {COLUMNS} FROM collection_installs WHERE id=?1");
        let found = self.0.query_row(&query, [id], install).optional()?;
        found.ok_or(GONE)
    }

    /// The mods that the user left out. Without a plan, these are the optional ones that are not
    /// installed.
    pub(super) fn left_out(
        &self,
        id: &str,
        mods: &[Entry],
        installed: impl Fn(usize) -> bool,
    ) -> Result<BTreeSet<usize>> {
        let query = "SELECT without FROM collection_installs WHERE collection_id=?1";
        let known = self.0.query_row(query, [id], |r| r.get::<_, String>(0));
        Ok(match known.optional()? {
            Some(without) => positions(mods, &read(&without)),
            None => {
                let mods = mods.iter().enumerate();
                let left = mods.filter(|(at, entry)| entry.optional && !installed(*at));
                left.map(|(at, _)| at).collect()
            }
        })
    }

    /// Keeps what the user chose, in place of an earlier plan for the same revision. Returns its
    /// number.
    pub fn plan_install(&mut self, plan: Plan) -> Result<i64> {
        let id = match (&plan.collection, &plan.slug, plan.revision) {
            (Some(id), ..) => Some(id.clone()),
            (None, Some(slug), Some(revision)) => {
                let known = "SELECT id FROM collections
                             WHERE lower(slug)=lower(?1) AND revision=?2 ORDER BY rowid DESC";
                let known = self
                    .0
                    .query_row(known, params![slug, revision], |r| r.get(0));
                known.optional()?
            }
            _ => return Err(GONE),
        };
        let mut without = plan.without;
        let mut notes = Vec::new();
        if let Some(id) = &id {
            // Its archive can be damaged, and most collections do not need it any more.
            let inside = self.inside(id, &mut |_| true);
            notes = inside.map_or_else(|_| Vec::new(), |(files, _)| left_to_user(&files));
            let left = positions(&self.manifest(id)?.mods, &without);
            without = left.into_iter().map(Left::At).collect();
        }
        let tx = self.0.transaction()?;
        tx.execute(
            "DELETE FROM collection_installs WHERE collection_id=?1
             OR (collection_id IS NULL AND lower(slug)=lower(?2) AND revision=?3)",
            params![id, plan.slug, plan.revision],
        )?;
        tx.execute(
            "INSERT INTO collection_installs(collection_id,name,slug,revision,profile_id,new_profile,without,notes)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                id,
                tidy(&plan.name, 100, "Unnamed collection"),
                plan.slug,
                plan.revision,
                plan.profile,
                plan.new_profile,
                write(&without),
                about_all(&notes)
            ],
        )?;
        let number = tx.last_insert_rowid();
        tx.commit()?;
        Ok(number)
    }

    /// Forgets a plan. The collection and its mods stay in the library.
    pub fn drop_install(&self, id: i64) -> Result<()> {
        let sql = "DELETE FROM collection_installs WHERE id=?1";
        self.0.execute(sql, [id])?;
        Ok(())
    }
    pub(super) fn reopen_install(&self, id: i64) -> Result<()> {
        let sql = "UPDATE collection_installs SET over=0 WHERE id=?1";
        self.0.execute(sql, [id])?;
        Ok(())
    }

    /// Leaves out a mod, or takes it back.
    pub(super) fn leave_out(&self, id: i64, position: usize, left: bool) -> Result<()> {
        let query = "SELECT without FROM collection_installs WHERE id=?1";
        let known = self.0.query_row(query, [id], |r| r.get::<_, String>(0));
        let mut without = read(&known.optional()?.ok_or(GONE)?);
        without.retain(|own| *own != Left::At(position));
        if left {
            without.push(Left::At(position));
        }
        let sql = "UPDATE collection_installs SET without=?2 WHERE id=?1";
        self.0.execute(sql, params![id, write(&without)])?;
        Ok(())
    }

    /// Remembers what there is to know about a mod that was just installed for a collection.
    pub(super) fn note_installed(&self, id: &str, title: &str, said: &[String]) -> Result<()> {
        let query = "SELECT notes FROM collection_installs WHERE collection_id=?1";
        let known = self.0.query_row(query, [id], |r| r.get::<_, String>(0));
        let Some(known) = known.optional()? else {
            return Ok(());
        };
        let mut notes: Vec<Note> = read(&known);
        notes.retain_mut(|note| {
            let about_all = note.names.is_empty();
            note.names.retain(|name| name != title);
            about_all || !note.names.is_empty()
        });
        let said = said.iter().map(|message| Note {
            message: message.clone(),
            names: vec![title.to_owned()],
        });
        join(&mut notes, said.collect());
        let sql = "UPDATE collection_installs SET notes=?2,over=0 WHERE collection_id=?1";
        self.0.execute(sql, params![id, write(&notes)])?;
        Ok(())
    }

    /// Puts what is installed of a collection where the user wants it: into the profile of its
    /// plan, or into all that have it or another revision of it. The open profile stays open, and
    /// older revisions that no profile has any more leave the library.
    pub fn finish_install(&mut self, plan: i64) -> Result<Used> {
        let id = self.install_plan(plan)?.collection.ok_or(GONE)?;
        loop {
            match self.put_in_profiles(&id) {
                // Something else is at work for a moment. All of this can be done again.
                Err(failure) if failure.code == "LIBRARY_BUSY" => {
                    drop(library::wait(&self.1, &mut |_| true)?);
                }
                done => return done,
            }
        }
    }
    fn put_in_profiles(&mut self, id: &str) -> Result<Used> {
        let info = self.manifest(id)?.info;
        let (slug, own): (Option<String>, i64) = self.0.query_row(
            "SELECT slug,rowid FROM collections WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let query = "SELECT profile_id,new_profile,name FROM collection_installs
                     WHERE collection_id=?1";
        let goal = self.0.query_row(query, [id], |r| {
            Ok((
                r.get(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
            ))
        });
        let (profile, new, name): (Option<String>, _, _) =
            goal.optional()?.unwrap_or((None, None, info.name.clone()));

        // Every other revision, with its age and its profiles.
        let mut others = Vec::new();
        for other in self.collections()? {
            let page = other.slug.as_deref();
            if other.id != id && related((page, &other.info), (slug.as_deref(), &info)) {
                others.push(other);
            }
        }
        let mut places = Vec::new();
        if let Some(profile) = &profile {
            places.push(profile.clone());
        } else if new.is_none() {
            let query = "SELECT profile_id FROM profile_collections WHERE collection_id=?1";
            let mut query = self.0.prepare(query)?;
            let own = query.query_map([id], |r| r.get(0))?;
            places = own.collect::<rusqlite::Result<_>>()?;
            places.extend(others.iter().flat_map(|other| other.profiles.clone()));
            places.sort();
            places.dedup();
        }

        let open = "SELECT selected_id FROM settings WHERE singleton=1";
        let open: Option<String> = self.0.query_row(open, [], |r| r.get(0))?;
        let mut notes = Vec::new();
        // If nothing could be installed, there is nothing to put anywhere yet.
        if !self.collected(id)?.is_empty() {
            for place in &places {
                let revision = "SELECT revision FROM profiles WHERE id=?1";
                let revision = self.0.query_row(revision, [place], |r| r.get(0))?;
                let target = Target {
                    id: place.clone(),
                    revision,
                };
                let used = self.use_collection(id, Place::Profile { target })?;
                join(&mut notes, used.notes);
            }
            if places.is_empty() {
                let name = tidy(&new.unwrap_or(name), 60, "Collection");
                let name = self.free_name(&name)?;
                let used = self.use_collection(id, Place::New { name })?;
                join(&mut notes, used.notes);
            }
            for other in others {
                self.supersede(&other.id, own)?;
            }
        }
        self.0.execute(
            "UPDATE collection_installs SET over=1,used=?2 WHERE collection_id=?1",
            [id, &write(&notes)],
        )?;
        let action = open.map_or(Action::Load, |id| Action::Select { id });
        let workspace = self.execute(action)?;
        Ok(Used { workspace, notes })
    }

    /// Removes an older revision that nothing uses.
    fn supersede(&mut self, id: &str, newer: i64) -> Result<()> {
        let unused = self.0.query_row(
            "SELECT rowid<?2 AND NOT EXISTS(SELECT 1 FROM profile_collections WHERE collection_id=?1)
             AND NOT EXISTS(SELECT 1 FROM collection_installs WHERE collection_id=?1 AND over=0)
             FROM collections WHERE id=?1",
            params![id, newer],
            |r| r.get(0),
        )?;
        if unused {
            self.remove_collection(id)?;
        }
        Ok(())
    }

    /// Whether a plan that is not over waits for this file, so that nobody has to be asked what to
    /// do with it.
    pub(super) fn plan_awaits(&self, file: (u32, u32)) -> Result<bool> {
        for plan in self.installs()?.into_iter().filter(|plan| !plan.over) {
            let Some(id) = plan.collection else { continue };
            let waits = self.collection(&id)?.into_iter().any(|member| {
                member.wanted && member.state != State::Installed && member.file() == Some(file)
            });
            if waits {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
