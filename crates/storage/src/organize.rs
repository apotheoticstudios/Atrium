//! What helps the user to keep an overview: notes, marks, names and categories of mods, and
//! headings in the list of a profile. None of it changes a file or a deployment.
use crate::{
    check,
    history::in_place,
    library::{key, Metadata},
    rows::read_rows,
    Failure, Result, Row, Store, Target,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ModDetails {
    pub note: String,
    pub mark: String,
}

/// What is None stays as it is.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ModEdit {
    pub mod_ids: Vec<String>,
    /// Only for a single mod.
    pub name: Option<String>,
    pub category: Option<String>,
    pub author: Option<String>,
    pub note: Option<String>,
    pub mark: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub name: String,
    #[serde(default)]
    pub mark: String,
    #[serde(default)]
    pub closed: bool,
    /// The first mod behind the heading. None if there is none.
    pub before: Option<String>,
}

const LONGEST_NOTE: usize = 10_000;

fn short(text: &str, most: usize) -> Result<&str> {
    let text = text.trim();
    let bad = |c: char| c.is_control() && !(most == LONGEST_NOTE && c.is_whitespace());
    if text.chars().count() > most || text.chars().any(bad) {
        return Err(Failure::new(
            "INVALID_TEXT",
            "This text is too long or has characters that nobody can see. Shorten it and try again.",
        ));
    }
    Ok(text)
}

impl Store {
    /// Notes and marks by mod.
    pub fn mod_details(&self) -> Result<BTreeMap<String, ModDetails>> {
        let mut find = self.0.prepare("SELECT mod_id,note,mark FROM mod_details")?;
        let rows = find.query_map([], |r| {
            let details = ModDetails {
                note: r.get(1)?,
                mark: r.get(2)?,
            };
            Ok((r.get(0)?, details))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What is in each version of a mod: plugins, archives, skse, scripts, textures, meshes,
    /// animations, sounds, interface or beside the game's program.
    pub fn contents(&self) -> Result<BTreeMap<String, Vec<&'static str>>> {
        const KINDS: [&str; 10] = [
            "plugins",
            "archives",
            "skse",
            "scripts",
            "textures",
            "meshes",
            "animations",
            "sounds",
            "interface",
            "beside",
        ];
        let mut find = self.0.prepare(
            "SELECT variant_id,
                MAX(path_key GLOB '*.es[pml]' AND instr(path_key,'/')=0),
                MAX(path_key GLOB '*.bsa' AND instr(path_key,'/')=0),
                MAX(path_key GLOB 'skse/plugins/*.dll'),
                MAX(path_key GLOB '*.pex'),
                MAX(path_key GLOB '*.dds'),
                MAX(path_key GLOB '*.nif' OR path_key GLOB '*.tri'),
                MAX(path_key GLOB '*.hkx'),
                MAX(path_key GLOB '*.wav' OR path_key GLOB '*.xwm' OR path_key GLOB '*.fuz'),
                MAX(path_key GLOB 'interface/*'),
                MAX(path_key GLOB 'root/*')
             FROM (SELECT variant_id,CASE WHEN path_key GLOB 'data/*' THEN substr(path_key,6)
                ELSE path_key END AS path_key FROM variant_files) GROUP BY variant_id",
        )?;
        let rows = find.query_map([], |r| {
            let mut kinds = Vec::new();
            for (kind, column) in KINDS.into_iter().zip(1..) {
                if r.get(column)? {
                    kinds.push(kind);
                }
            }
            Ok((r.get(0)?, kinds))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Changes several mods at once. A mod keeps its place, rules and files under a new name.
    pub fn edit_mods(&mut self, edit: &ModEdit) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if edit.name.is_some() && edit.mod_ids.len() != 1 {
            return Err(Failure::new(
                "ONE_MOD",
                "Choose a single mod to give it a new name.",
            ));
        }
        for id in &edit.mod_ids {
            let sql = "SELECT name,version,category,author FROM variants WHERE mod_id=?1 LIMIT 1";
            let old = tx.query_row(sql, [id], |r| {
                Ok(Metadata {
                    name: r.get(0)?,
                    version: r.get(1)?,
                    category: r.get(2)?,
                    author: r.get(3)?,
                })
            });
            let old = old.optional()?.ok_or(Failure::new(
                "MISSING_MOD",
                "This mod is no longer in the library. Reload the library.",
            ))?;
            let new = Metadata {
                name: edit.name.clone().unwrap_or_else(|| old.name.clone()),
                category: edit.category.clone().unwrap_or(old.category),
                author: edit.author.clone().unwrap_or(old.author),
                version: old.version,
            };
            let new = new.validate()?;
            if new.name != old.name {
                rename(&tx, id, &old.name, &new.name)?;
            }
            // Versions can have different authors and categories, so only what is asked for changes.
            for (column, asked, value) in [
                ("category", &edit.category, new.category),
                ("author", &edit.author, new.author),
            ] {
                if asked.is_some() {
                    let sql = format!("UPDATE variants SET {column}=?1 WHERE mod_id=?2");
                    tx.execute(&sql, [&value, id])?;
                }
            }
            let details = [("note", &edit.note, LONGEST_NOTE), ("mark", &edit.mark, 40)];
            for (column, text, most) in details {
                if let Some(text) = text {
                    let sql = format!(
                        "INSERT INTO mod_details(mod_id,{column}) VALUES(?1,?2)
                         ON CONFLICT(mod_id) DO UPDATE SET {column}=excluded.{column}"
                    );
                    tx.execute(&sql, [id, short(text, most)?])?;
                }
            }
        }
        Ok(tx.commit()?)
    }

    pub fn sections(&self, profile: &str) -> Result<Vec<Section>> {
        Ok(read(&self.0, profile)?)
    }
    /// Replaces the headings of a profile. Those in front of the same mod keep their order.
    pub fn set_sections(&mut self, target: &Target, sections: &[Section]) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        check(&tx, target)?;
        let known: HashSet<_> = families(&tx, &read_rows(&tx, &target.id)?)?
            .into_iter()
            .collect();
        let mut sections = sections.to_vec();
        for section in &mut sections {
            section.name = short(&section.name, 64)?.to_owned();
            section.mark = short(&section.mark, 40)?.to_owned();
            if section.name.is_empty() {
                return Err(Failure::new(
                    "INVALID_TEXT",
                    "Enter a name for this section.",
                ));
            }
            section.before = section.before.take().filter(|id| known.contains(id));
        }
        replace(&tx, &target.id, &sections)?;
        Ok(tx.commit()?)
    }
}

fn rename(tx: &Transaction<'_>, id: &str, old: &str, new: &str) -> Result<()> {
    let mut find = tx.prepare("SELECT DISTINCT name FROM variants WHERE mod_id<>?1")?;
    let others = find.query_map([id], |r| r.get::<_, String>(0))?;
    for other in others {
        if key(&other?) == key(new) {
            return Err(Failure::new(
                "NAME_TAKEN",
                "Another mod in the library has this name. Choose another name.",
            ));
        }
    }
    tx.execute("UPDATE variants SET name=?1 WHERE mod_id=?2", [new, id])?;
    tx.execute(
        "INSERT OR REPLACE INTO former_names VALUES(?1,?2)",
        [&key(old), id],
    )?;
    tx.execute("DELETE FROM former_names WHERE name_key=?1", [key(new)])?;
    Ok(())
}
/// The name of the mod that had this name before.
pub(crate) fn renamed(db: &Connection, name: &str) -> rusqlite::Result<Option<String>> {
    let sql = "SELECT v.name FROM former_names f JOIN variants v USING(mod_id)
        WHERE f.name_key=?1 LIMIT 1";
    db.query_row(sql, [key(name)], |r| r.get(0)).optional()
}

fn families(db: &Connection, rows: &[Row]) -> rusqlite::Result<Vec<String>> {
    let mut find = db.prepare_cached("SELECT mod_id FROM variants WHERE id=?1")?;
    let family = |row: &Row| find.query_row([&row.variant_id], |r| r.get(0));
    rows.iter().map(family).collect()
}

pub(crate) fn read(db: &Connection, profile: &str) -> rusqlite::Result<Vec<Section>> {
    let sql =
        "SELECT name,mark,closed,before_mod FROM sections WHERE profile_id=?1 ORDER BY position";
    let mut find = db.prepare_cached(sql)?;
    let sections = find.query_map([profile], |r| {
        Ok(Section {
            name: r.get(0)?,
            mark: r.get(1)?,
            closed: r.get(2)?,
            before: r.get(3)?,
        })
    })?;
    sections.collect()
}
pub(crate) fn replace(
    tx: &Transaction<'_>,
    profile: &str,
    all: &[Section],
) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM sections WHERE profile_id=?1", [profile])?;
    let mut add = tx.prepare_cached("INSERT INTO sections VALUES(?1,?2,?3,?4,?5,?6)")?;
    for (section, at) in all.iter().zip(0_i64..) {
        add.execute(params![
            profile,
            at,
            section.name,
            section.mark,
            section.closed,
            section.before
        ])?;
    }
    Ok(())
}

/// Keeps the headings where they are when mods leave the list or move away from below one. A
/// heading then stands in front of the next mod that stayed.
pub(crate) fn follow(tx: &Transaction<'_>, profile: &str, new: &[Row]) -> Result<()> {
    let mut sections = read(tx, profile)?;
    if sections.is_empty() {
        return Ok(());
    }
    let old = families(tx, &read_rows(tx, profile)?)?;
    let new = families(tx, new)?;
    let places: HashMap<_, _> = new.iter().zip(0..).collect();
    let kept: Vec<_> = old
        .iter()
        .filter_map(|id| Some((id, *places.get(id)?)))
        .collect();
    let stays = in_place(&kept.iter().map(|(_, place)| *place).collect::<Vec<_>>());
    let stays: HashSet<_> = kept
        .iter()
        .zip(stays)
        .filter(|(_, stays)| *stays)
        .map(|((id, _), _)| *id)
        .collect();
    for section in &mut sections {
        let from = old
            .iter()
            .position(|id| Some(id) == section.before.as_ref());
        let next = from.and_then(|from| old[from..].iter().find(|id| stays.contains(id)));
        section.before = next.cloned();
    }
    Ok(replace(tx, profile, &sections)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{plugins::tests::World, Action, Policy, Rule};

    fn edit(id: &str) -> ModEdit {
        ModEdit {
            mod_ids: vec![id.into()],
            ..ModEdit::default()
        }
    }

    #[test]
    fn a_mod_keeps_its_versions_under_a_new_name() {
        let mut world = World::new();
        world.add("Oak", &[("a.dds", b"1")]);
        world.add("Ash", &[("b.dds", b"1")]);
        let view = world.store.execute(Action::Load).unwrap();
        let find = |name: &str| view.variants.iter().find(|v| v.name == name).unwrap();
        let (oak, ash) = (find("Oak").mod_id.clone(), find("Ash").mod_id.clone());
        assert!(find("Oak").archive.as_ref().unwrap().added.is_some());

        let new = ModEdit {
            name: Some(" Old oak ".into()),
            note: Some("Has\na patch".into()),
            category: Some("Trees".into()),
            ..edit(&oak)
        };
        world.store.edit_mods(&new).unwrap();
        let details = world.store.mod_details().unwrap();
        assert_eq!(details[&oak].note, "Has\na patch");
        for (name, code) in [("ash", "NAME_TAKEN"), ("", "INVALID_METADATA")] {
            let new = ModEdit {
                name: Some(name.into()),
                ..edit(&oak)
            };
            assert_eq!(world.store.edit_mods(&new).unwrap_err().code, code);
        }
        let new = ModEdit {
            mark: Some("x\u{7}".into()),
            ..edit(&ash)
        };
        assert_eq!(
            world.store.edit_mods(&new).unwrap_err().code,
            "INVALID_TEXT"
        );

        // The next version has the name from its archive.
        let details = |version: &str| Metadata {
            name: "OAK".into(),
            version: version.into(),
            author: String::new(),
            category: String::new(),
        };
        let mut next = details("9");
        let id = crate::library::family(&world.store.0, &mut next, "other").unwrap();
        assert_eq!((id, next.name.as_str()), (oak.clone(), "Old oak"));
        // Unless another mod has it now.
        let new = ModEdit {
            name: Some("Oak".into()),
            ..edit(&ash)
        };
        world.store.edit_mods(&new).unwrap();
        let id = crate::library::family(&world.store.0, &mut details("9"), "other").unwrap();
        assert_eq!(id, ash);
    }

    #[test]
    fn a_version_says_what_is_in_it() {
        let mut world = World::new();
        let oak = world.add(
            "Oak",
            &[
                ("Oak.esp", b"1"),
                ("SKSE/Plugins/oak.dll", b"1"),
                ("textures/a.dds", b"1"),
            ],
        );
        let ash = world.add("Ash", &[("Root/d3d11.dll", b"1"), ("sound/a.fuz", b"1")]);
        let contents = world.store.contents().unwrap();
        assert_eq!(contents[&oak], ["plugins", "skse", "textures"]);
        assert_eq!(contents[&ash], ["sounds", "beside"]);
    }

    #[test]
    fn headings_stay_in_their_place() {
        let mut world = World::new();
        for name in ["A", "B", "C", "D"] {
            world.add(name, &[("a.dds", name.as_bytes())]);
        }
        let view = world.store.execute(Action::Load).unwrap();
        let profile = &view.profiles[0];
        let ids = families(&world.store.0, &profile.rows).unwrap();
        let section = |name: &str, before: Option<&String>| Section {
            name: name.into(),
            mark: String::new(),
            closed: false,
            before: before.cloned(),
        };
        let all = [
            section("One", Some(&ids[0])),
            section("Two", Some(&ids[2])),
            section("End", None),
        ];
        let target = world.target();
        world.store.set_sections(&target, &all).unwrap();

        let old = profile.rows.clone();
        let mut places = |order: &[usize]| {
            world.rows = order.iter().map(|at| old[*at].clone()).collect();
            world.save();
            let sections = world.store.sections("default").unwrap().into_iter();
            let place = |s: Section| ids.iter().position(|id| Some(id) == s.before.as_ref());
            sections.map(place).collect::<Vec<_>>()
        };
        // C moves to the top, then A leaves the profile, and then D.
        assert_eq!(places(&[2, 0, 1, 3]), [Some(0), Some(3), None]);
        assert_eq!(places(&[2, 1, 3]), [Some(1), Some(3), None]);
        assert_eq!(places(&[2, 1]), [Some(1), None, None]);
    }

    #[test]
    fn a_profile_can_leave_out_files_of_a_mod() {
        let mut world = World::new();
        world.add("Oak", &[("a.dds", b"1"), ("b.dds", b"1")]);
        world.add("Ash", &[("a.dds", b"2")]);
        let view = world.store.execute(Action::Load).unwrap();
        let ids = families(&world.store.0, &view.profiles[0].rows).unwrap();
        let mut policy = Policy {
            hidden: Some([(ids[1].clone(), ["A.dds".to_owned()].into())].into()),
            ..Policy::default()
        };
        let save = |world: &mut World, policy: &Policy| {
            let (target, rows) = (world.target(), world.rows.clone());
            let policy = Some(policy.clone());
            let done = world.store.execute(Action::Save {
                target,
                rows,
                policy,
            });
            done.map(|_| world.saved())
        };
        save(&mut world, &policy).unwrap();
        let winners = |world: &mut World| {
            let analysis = world.analysis();
            let files = analysis.files.iter();
            files
                .map(|f| (f.key.clone(), analysis.labels[&f.winner_id].clone()))
                .collect::<Vec<_>>()
        };
        let oak = |key: &str| (key.to_owned(), "Oak 1".to_owned());
        assert_eq!(winners(&mut world), [oak("a.dds"), oak("b.dds")]);

        // A page that knows nothing about this keeps it.
        policy.hidden = None;
        save(&mut world, &policy).unwrap();
        assert_eq!(winners(&mut world), [oak("a.dds"), oak("b.dds")]);
        // And nobody can choose a file that is left out.
        policy.overrides = [("a.dds".to_owned(), world.rows[1].variant_id.clone())].into();
        assert_eq!(
            save(&mut world, &policy).unwrap_err().code,
            "INVALID_OVERRIDE"
        );
        policy.overrides.clear();
        policy.hidden = Some(Default::default());
        policy.rules = vec![Rule {
            before: ids[0].clone(),
            after: ids[1].clone(),
        }];
        save(&mut world, &policy).unwrap();
        assert_eq!(winners(&mut world)[0].1, "Ash 1");

        let query = crate::events::EventQuery {
            limit: 50,
            ..Default::default()
        };
        let events = world.store.events().list(&query).unwrap();
        let hidden = events
            .iter()
            .find(|event| event.details.get("hidden") == Some(&1.into()))
            .unwrap();
        let moment = |event| crate::history::Moment {
            profile_id: "default".into(),
            event,
        };
        let (then, now) = (moment(Some(hidden.id)), moment(None));
        let difference = world.store.compare_profiles(&then, &now).unwrap();
        assert_eq!(difference.shown, [("Ash".to_owned(), "a.dds".to_owned())]);
        let target = world.target();
        world.store.restore_profile(target, &then).unwrap();
        world.saved();
        assert_eq!(winners(&mut world)[0].1, "Oak 1");
    }
}
