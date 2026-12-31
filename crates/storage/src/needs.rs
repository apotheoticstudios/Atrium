//! What a mod needs from other mods. The user says so, or its page on Nexus Mods does.
//!
//! Authors also list on their pages what only some people need. Their notes tell those apart, and
//! only what everybody needs is a problem. None of it keeps Skyrim from starting.
mod notes;

pub use notes::{sort, Fits, Sign};

use crate::{health::Problem, library::PROGRAM, Failure, Result, Store};
use rusqlite::{params, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// SKSE on Nexus Mods. It is in the game folder and usually no mod.
const SKSE: u32 = 30379;
/// Backported Extended ESL Support, which Skyrim has itself since 1.6.1130.
const BEES: u32 = 106441;
const FNIS: u32 = 3038;
const NEMESIS: u32 = 60033;
const PANDORA: u32 = 133_232;
/// Dynamic and Open Animation Replacer.
const DAR: u32 = 33746;
const OAR: u32 = 92109;
const HDT_SMP: u32 = 30872;
const FSMP: u32 = 57339;
/// Newer mods that also do the job of an older one. Authors rarely change what their page lists.
const SUCCESSORS: [(u32, &[u32]); 4] = [
    (FNIS, &[NEMESIS, PANDORA]),
    (NEMESIS, &[PANDORA]),
    (DAR, &[OAR]),
    (HDT_SMP, &[FSMP]),
];
const MOST: usize = 100;

/// Either a mod of the library or a page on Nexus Mods.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Need {
    pub mod_id: Option<String>,
    pub nexus_mod: Option<u32>,
    /// A mod of the library always has the name that it has there.
    pub name: String,
    pub note: String,
    // What `sort` says about it.
    pub optional: bool,
    pub check: bool,
    pub choice: Option<u32>,
    pub fits: Option<Fits>,
}

/// The needs of one mod.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Needs {
    pub own: Vec<Need>,
    pub page: Vec<Need>,
}

/// What nothing in a profile meets, and is not optional.
struct Lack {
    /// The same for the same mods.
    key: String,
    /// One of these is enough.
    needs: Vec<Need>,
    own: bool,
    /// Nobody says clearly that it is needed.
    check: bool,
    /// The versions that need it.
    by: Vec<(String, String)>,
    /// Whether the library has the only one that would do.
    in_library: bool,
}
impl Lack {
    fn names(&self) -> String {
        let names: Vec<_> = self.needs.iter().map(|need| &need.name[..]).collect();
        match names.split_last() {
            Some((last, [])) => (*last).to_owned(),
            Some((last, first)) => format!("{} or {last}", first.join(", ")),
            None => String::new(),
        }
    }
}

fn text(text: &str, most: usize) -> String {
    let text = text.chars().map(|c| if c.is_control() { ' ' } else { c });
    let text: String = text.take(most).collect();
    text.trim().to_owned()
}

fn replace(tx: &Transaction<'_>, id: &str, page: bool, needs: &[Need]) -> Result<()> {
    tx.execute(
        "DELETE FROM needs WHERE mod_id=?1 AND from_page=?2",
        params![id, page],
    )?;
    let mut add = tx.prepare_cached("INSERT INTO needs VALUES(?1,?2,?3,?4,?5,?6,?7)")?;
    for (need, at) in needs.iter().zip(0_i64..) {
        let (name, note) = (text(&need.name, 200), text(&need.note, 1000));
        add.execute(params![
            id,
            page,
            at,
            need.mod_id,
            need.nexus_mod,
            name,
            note
        ])?;
    }
    Ok(())
}

fn has_bees(runtime: Option<&str>) -> bool {
    let mut parts = runtime.unwrap_or_default().split('.').map(str::parse);
    let mut next = || parts.next().and_then(|part| part.ok()).unwrap_or(0u32);
    (next(), next(), next()) >= (1, 6, 1130)
}

impl Store {
    /// The needs of all mods that have any, by mod.
    pub fn needs(&self) -> Result<BTreeMap<String, Needs>> {
        let mut find = self.0.prepare(
            "SELECT mod_id,from_page,needs_mod,needs_nexus,
                COALESCE((SELECT name FROM variants WHERE variants.mod_id=needs_mod LIMIT 1),name),note
             FROM needs ORDER BY mod_id,from_page,position",
        )?;
        let mut rows = find.query([])?;
        let mut all: BTreeMap<String, Needs> = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let needs = all.entry(row.get(0)?).or_default();
            let list = if row.get(1)? {
                &mut needs.page
            } else {
                &mut needs.own
            };
            list.push(Need {
                mod_id: row.get(2)?,
                nexus_mod: row.get(3)?,
                name: row.get(4)?,
                note: row.get(5)?,
                ..Need::default()
            });
        }
        for Needs { own, page } in all.values_mut() {
            // Each of those that the user added stands for itself.
            for need in own {
                need.optional = sort(&[(None, &need.name, &need.note)])[0].optional;
            }
            let listed: Vec<_> = page
                .iter()
                .map(|need| (need.nexus_mod, &need.name[..], &need.note[..]))
                .collect();
            let signs = sort(&listed);
            for (need, sign) in page.iter_mut().zip(signs) {
                (need.optional, need.check) = (sign.optional, sign.check);
                (need.choice, need.fits) = (sign.choice, sign.fits);
            }
        }
        Ok(all)
    }

    /// The versions in the library that are a body or change one, with that body. Their pages and
    /// files say so, whatever their names are.
    pub fn bodies(&self) -> Result<BTreeMap<String, Fits>> {
        let mut found: BTreeMap<String, Vec<Fits>> = BTreeMap::new();
        let mut by_page = self
            .0
            .prepare("SELECT variant_id FROM nexus_files WHERE mod_id=?1")?;
        let mut by_file = self
            .0
            .prepare("SELECT variant_id FROM variant_files WHERE path_key=?1")?;
        for (page, body, files) in notes::BODIES {
            let mut add = |ids: Vec<String>| {
                for id in ids {
                    found.entry(id).or_default().push(body);
                }
            };
            let ids = by_page.query_map([page], |r| r.get(0))?;
            add(ids.collect::<rusqlite::Result<_>>()?);
            for file in files {
                let ids = by_file.query_map([file], |r| r.get(0))?;
                add(ids.collect::<rusqlite::Result<_>>()?);
            }
        }
        let only = |(id, all)| Some((id, notes::body_of(all)?));
        Ok(found.into_iter().filter_map(only).collect())
    }

    /// Replaces what the user says that a mod needs.
    pub fn set_needs(&mut self, id: &str, needs: &[Need]) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut known = tx.prepare("SELECT name FROM variants WHERE mod_id=?1 LIMIT 1")?;
        if !known.exists([id])? {
            return Err(Failure::new(
                "MISSING_MOD",
                "This mod is no longer in the library. Reload the library.",
            ));
        }
        let invalid = |message| Failure::new("INVALID_NEED", message);
        let mut needs = needs.to_vec();
        if needs.len() > MOST {
            return Err(invalid("A mod can need up to 100 others."));
        }
        for need in &mut needs {
            match (&need.mod_id, need.nexus_mod) {
                (Some(other), None) if other == id => {
                    return Err(invalid("A mod cannot need itself."))
                }
                (Some(other), None) => {
                    let name = known.query_row([other], |r| r.get(0));
                    need.name = name.map_err(|_| invalid("Choose a mod from the library."))?;
                }
                (None, Some(1..)) => {
                    if need.name.trim().is_empty() {
                        need.name = format!("Mod {}", need.nexus_mod.unwrap_or_default());
                    }
                }
                _ => return Err(invalid("Choose a mod from the library or from Nexus Mods.")),
            }
        }
        drop(known);
        replace(&tx, id, false, &needs)?;
        Ok(tx.commit()?)
    }

    /// Keeps what pages on Nexus Mods say, by the number of the page.
    pub fn save_page_needs(&mut self, pages: &[(u32, Vec<Need>)]) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (page, needs) in pages {
            let needs: Vec<_> = needs
                .iter()
                .filter(|need| need.nexus_mod.is_some_and(|id| id > 0 && id != *page))
                .take(MOST)
                .map(|need| Need {
                    mod_id: None,
                    ..need.clone()
                })
                .collect();
            let mut find = tx.prepare_cached(
                "SELECT DISTINCT v.mod_id FROM nexus_files n JOIN variants v ON v.id=n.variant_id
                 WHERE n.mod_id=?1",
            )?;
            let mods = find.query_map([page], |r| r.get::<_, String>(0))?;
            for id in mods.collect::<rusqlite::Result<Vec<_>>>()? {
                replace(&tx, &id, true, &needs)?;
            }
        }
        Ok(tx.commit()?)
    }

    fn lacks(&self, profile: &str) -> Result<Vec<Lack>> {
        // Every version that is on, with its mod and its page.
        let mut find = self.0.prepare(
            "SELECT v.id,v.mod_id,v.name,n.mod_id FROM profile_mods p JOIN variants v ON v.id=p.variant_id
             LEFT JOIN nexus_files n ON n.variant_id=v.id
             WHERE p.profile_id=?1 AND p.enabled ORDER BY p.position",
        )?;
        type On = (String, String, String, Option<u32>);
        let on = find.query_map([profile], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?;
        let on = on.collect::<rusqlite::Result<Vec<On>>>()?;
        // A program is never on in a profile.
        let mut programs = self.0.prepare(
            "SELECT v.mod_id,n.mod_id FROM variants v LEFT JOIN nexus_files n ON n.variant_id=v.id
             WHERE v.id LIKE ?1||'%'",
        )?;
        let programs = programs.query_map([PROGRAM], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let programs = programs.collect::<rusqlite::Result<Vec<(String, Option<u32>)>>>()?;
        let mut mods: HashSet<_> = on.iter().map(|(_, id, ..)| id.as_str()).collect();
        mods.extend(programs.iter().map(|(id, _)| id.as_str()));
        let mut pages: HashSet<_> = on.iter().filter_map(|(.., page)| *page).collect();
        pages.extend(programs.iter().filter_map(|(_, page)| *page));
        if let Some(game) = self.selected_game()? {
            if game.skse {
                pages.insert(SKSE);
            }
            if has_bees(game.runtime.as_deref()) {
                pages.insert(BEES);
            }
        }
        // A body from another site has no page, but does the same.
        let bodies: HashMap<_, _> = self.bodies()?.into_iter().collect();
        for body in on.iter().filter_map(|(id, ..)| bodies.get(id)) {
            let same = notes::BODIES.iter().filter(|(_, own, _)| own == body);
            pages.extend(same.map(|(page, ..)| *page).take(1));
        }
        // These can also be in a folder that Atrium did not make.
        for (tool, page) in [("fnis", FNIS), ("nemesis", NEMESIS), ("pandora", PANDORA)] {
            let sql = "SELECT 1 FROM events WHERE kind='tool' AND profile_id=?1
                AND json_extract(details,'$.tool')=?2
                AND COALESCE(json_extract(details,'$.said'),json_extract(details,'$.verdict'))='good'";
            if self.2.db().prepare(sql)?.exists([profile, tool])? {
                pages.insert(page);
            }
        }
        for (page, newer) in SUCCESSORS {
            if newer.iter().any(|page| pages.contains(page)) {
                pages.insert(page);
            }
        }
        let mut owned = self.0.prepare(
            "SELECT 1 FROM variants v LEFT JOIN nexus_files n ON n.variant_id=v.id
             WHERE v.mod_id=?1 OR n.mod_id=?2",
        )?;

        let all = self.needs()?;
        let mut lacks: Vec<Lack> = Vec::new();
        for (variant, id, name, _) in &on {
            let Some(needs) = all.get(id) else { continue };
            let met = |need: &&Need| match (&need.mod_id, need.nexus_mod) {
                (Some(id), _) => mods.contains(id.as_str()),
                (_, page) => page.is_none_or(|page| pages.contains(&page)),
            };
            let own = needs.own.iter().map(|need| (vec![need], true));
            let listed = needs.page.iter().enumerate().filter_map(|(at, need)| {
                let Some(choice) = need.choice else {
                    return Some((vec![need], false));
                };
                // All of a choice come with the first one.
                let same = |other: &&Need| other.choice == Some(choice);
                let is_first = !needs.page[..at].iter().any(|other| same(&other));
                is_first.then(|| (needs.page.iter().filter(same).collect(), false))
            });
            for (some, own) in own.chain(listed) {
                if some[0].optional || some.iter().any(met) {
                    continue;
                }
                let mut ids: Vec<_> = some
                    .iter()
                    .map(|need| match &need.mod_id {
                        Some(id) => id.clone(),
                        None => format!("nexus:{}", need.nexus_mod.unwrap_or_default()),
                    })
                    .collect();
                ids.sort();
                let key = ids.join("+");
                let by = (variant.clone(), name.clone());
                let check = some[0].check;
                if let Some(lack) = lacks.iter_mut().find(|lack| lack.key == key) {
                    lack.own |= own;
                    lack.check &= check;
                    if !lack.by.contains(&by) {
                        lack.by.push(by);
                    }
                    continue;
                }
                let [need, more @ ..] = &some[..] else {
                    continue;
                };
                lacks.push(Lack {
                    in_library: more.is_empty()
                        && owned.exists(params![need.mod_id, need.nexus_mod])?,
                    key,
                    needs: some.into_iter().cloned().collect(),
                    own,
                    check,
                    by: vec![by],
                });
            }
        }
        Ok(lacks)
    }

    /// One problem for each thing that mods of a profile need and that is not on there, and for
    /// every two that do not work together.
    pub(crate) fn unmet_needs(&self, profile: &str) -> Result<Vec<Problem>> {
        let problem = |lack: Lack| {
            let names: Vec<_> = lack.by.iter().take(5).map(|(_, name)| &name[..]).collect();
            let more = match lack.by.len() - names.len() {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            let one = lack.by.len() == 1;
            let choice = lack.needs.len() > 1;
            let says = match (lack.own, choice, lack.check) {
                (true, ..) if one => "needs it",
                (true, ..) => "need it",
                (_, true, _) if one => "needs one of them",
                (_, true, _) => "need one of them",
                (_, _, true) if one => "lists it on Nexus Mods, but not clearly as required",
                (_, _, true) => "list it on Nexus Mods, but not clearly as required",
                _ if one => "lists it as required on Nexus Mods",
                _ => "list it as required on Nexus Mods",
            };
            let place = match lack.in_library {
                _ if choice => "None of them is active in this profile.",
                true => "It is in your library, but not active in this profile.",
                false => "It is not in your library.",
            };
            let missing = match lack.check {
                true => "may be missing",
                false => "is missing",
            };
            Problem {
                key: format!("NEEDS:{}", lack.key),
                level: if lack.check { "hint" } else { "warning" },
                title: format!("{} {missing}", lack.names()),
                text: format!("{}{more} {says}. {place}", names.join(", ")),
                mods: lack.by.iter().map(|(id, _)| id.clone()).collect(),
                fix: lack.in_library.then_some("enable"),
                need: lack.needs.first().map(|need| Need {
                    check: lack.check,
                    ..need.clone()
                }),
                choices: if choice { lack.needs } else { Vec::new() },
                ..Problem::default()
            }
        };
        let mut all: Vec<_> = self.lacks(profile)?.into_iter().map(problem).collect();
        all.extend(self.clashing(profile)?);
        Ok(all)
    }

    /// The names of what one version needs and does not have in a profile.
    pub(crate) fn lacked_by(&self, profile: &str, variant: &str) -> Result<Vec<String>> {
        let lacks = self.lacks(profile)?.into_iter();
        let lacks = lacks.filter(|lack| !lack.check && lack.by.iter().any(|(id, _)| id == variant));
        Ok(lacks.map(|lack| lack.names()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{plugins::tests::World, runs::Places, Action};

    #[test]
    fn newer_versions_of_skyrim_have_what_bees_brings() {
        for (runtime, has) in [
            (Some("1.5.97"), false),
            (Some("1.6.659"), false),
            (Some("1.6.1130"), true),
            (Some("1.7.104"), true),
            (None, false),
        ] {
            assert_eq!(has_bees(runtime), has, "{runtime:?}");
        }
    }

    #[test]
    fn a_profile_lacks_what_its_mods_need_until_it_is_on() {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", b"made up")]);
        let oak = world.add("Oak", &[("textures/a.dds", b"1")]);
        let ash = world.add("Ash", &[("textures/b.dds", b"1")]);
        let elm = world.add("Elm", &[("textures/c.dds", b"1")]);
        let view = world.store.execute(Action::Load).unwrap();
        let family = |id: &str| {
            let found = view.variants.iter().find(|v| v.id == id);
            found.unwrap().mod_id.clone()
        };
        let on_page = |page: u32| Need {
            nexus_mod: Some(page),
            name: format!("Page {page}"),
            ..Need::default()
        };
        let needs_ash = Need {
            mod_id: Some(family(&ash)),
            ..Need::default()
        };
        world
            .store
            .set_needs(&family(&oak), &[needs_ash.clone(), on_page(77)])
            .unwrap();
        // Elm is page 5, which also lists itself, SKSE and something of another game.
        world.store.set_nexus_source(&elm, Some((5, None))).unwrap();
        let mut optional = on_page(78);
        optional.note = "Optional, for the menu".into();
        optional.optional = true;
        let listed = [
            on_page(77),
            on_page(5),
            on_page(SKSE),
            on_page(0),
            optional.clone(),
        ];
        world
            .store
            .save_page_needs(&[(5, listed.to_vec()), (6, vec![on_page(8)])])
            .unwrap();
        let all = world.store.needs().unwrap();
        assert_eq!(all[&family(&oak)].own[0].name, "Ash");
        assert_eq!(
            all[&family(&elm)].page,
            [on_page(77), on_page(SKSE), optional]
        );

        let found = |world: &mut World| {
            let target = world.target();
            let problems = world
                .store
                .problems(&target, &Places::default(), &mut |_| true)
                .unwrap();
            let needs = problems.into_iter().filter(|p| p.need.is_some());
            let all = needs.map(|p| (p.title, p.level, p.mods.len(), p.fix));
            all.collect::<Vec<_>>()
        };
        let page = ("Page 77 is missing".to_owned(), "warning", 2, None);
        let skse = (format!("Page {SKSE} is missing"), "warning", 1, None);
        assert_eq!(found(&mut world), [page.clone(), skse.clone()]);

        world.rows[1].enabled = false;
        world.save();
        let off = ("Ash is missing".to_owned(), "warning", 1, Some("enable"));
        assert_eq!(found(&mut world), [off, page, skse]);
        let target = world.target();
        let story = world.store.explain_mod(&target, &oak).unwrap();
        assert!(
            story.reasons.contains(&"It needs Ash, Page 77.".to_owned()),
            "{:?}",
            story.reasons
        );

        for bad in [
            Need::default(),
            on_page(0),
            Need {
                mod_id: Some(family(&oak)),
                ..Need::default()
            },
            Need {
                mod_id: Some("gone".into()),
                ..Need::default()
            },
            Need {
                nexus_mod: Some(3),
                ..needs_ash
            },
        ] {
            let error = world.store.set_needs(&family(&oak), &[bad]).unwrap_err();
            assert_eq!(error.code, "INVALID_NEED");
        }
        world.store.set_needs(&family(&oak), &[]).unwrap();
        assert!(!world.store.needs().unwrap().contains_key(&family(&oak)));
    }

    #[test]
    fn a_newer_mod_does_the_job_of_an_older_one() {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", b"made up")]);
        let hair = world.add("Hair", &[("textures/a.dds", b"1")]);
        let other = world.add("Other", &[("textures/b.dds", b"1")]);
        let source = |world: &mut World, id: &str, page| {
            let source = world.store.set_nexus_source(id, Some((page, None)));
            source.unwrap();
        };
        source(&mut world, &hair, 5);
        let listed = [FNIS, NEMESIS, DAR, HDT_SMP].map(|page| Need {
            nexus_mod: Some(page),
            name: page.to_string(),
            ..Need::default()
        });
        let pages = [(5, listed.to_vec())];
        world.store.save_page_needs(&pages).unwrap();
        let missing = |world: &World, id| {
            let all = world.store.lacks(id).unwrap().into_iter();
            all.map(|lack| lack.names()).collect::<Vec<_>>()
        };
        let id = world.target().id;
        for (page, left) in [
            (1, &[FNIS, NEMESIS, DAR, HDT_SMP][..]),
            // An older one is no newer one.
            (FNIS, &[NEMESIS, DAR, HDT_SMP]),
            (NEMESIS, &[DAR, HDT_SMP]),
            (PANDORA, &[DAR, HDT_SMP]),
            (OAR, &[FNIS, NEMESIS, HDT_SMP]),
            (FSMP, &[FNIS, NEMESIS, DAR]),
        ] {
            source(&mut world, &other, page);
            let left: Vec<_> = left.iter().map(u32::to_string).collect();
            assert_eq!(missing(&world, &id), left, "{page}");
        }

        // Pandora also works from a folder of its own.
        source(&mut world, &other, 1);
        let sql = "INSERT INTO events(kind,subject,profile_id,started,outcome,details)
            VALUES('tool','Pandora',?1,1,'done',json_object('tool','pandora','verdict',?2))";
        let run = |verdict: &str| world.store.2.db().execute(sql, [&id, verdict]).unwrap();
        run("crashed");
        assert_eq!(missing(&world, &id).len(), 4);
        run("good");
        assert_eq!(
            missing(&world, &id),
            [DAR, HDT_SMP].map(|page| page.to_string())
        );
    }

    #[test]
    fn one_of_several_is_one_problem_and_an_unclear_one_a_hint() {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", b"made up")]);
        let skin = world.add("Skin", &[("textures/a.dds", b"1")]);
        let hair = world.add("Hair", &[("textures/b.dds", b"1")]);
        let source = |world: &mut World, id: &str, page| {
            let source = world.store.set_nexus_source(id, Some((page, None)));
            source.unwrap();
        };
        source(&mut world, &skin, 5);
        source(&mut world, &hair, 6);
        let listed = |page, name: &str, note: &str| Need {
            nexus_mod: Some(page),
            name: name.into(),
            note: note.into(),
            ..Need::default()
        };
        let bodies = [listed(198, "CBBE", ""), listed(31126, "BHUNP", "")];
        let mut other = bodies.to_vec();
        other.reverse();
        other.push(listed(9, "Elm", "Maybe"));
        world
            .store
            .save_page_needs(&[(5, bodies.to_vec()), (6, other)])
            .unwrap();
        let found = |world: &mut World| {
            let target = world.target();
            let all = world
                .store
                .problems(&target, &Places::default(), &mut |_| true);
            let all = all.unwrap().into_iter().filter(|p| p.need.is_some());
            let all = all.map(|p| (p.key, p.level, p.title, p.mods.len(), p.choices.len()));
            all.collect::<Vec<_>>()
        };
        let choice = (
            "NEEDS:nexus:198+nexus:31126".to_owned(),
            "warning",
            "CBBE or BHUNP is missing".to_owned(),
            2,
            2,
        );
        let elm = (
            "NEEDS:nexus:9".to_owned(),
            "hint",
            "Elm may be missing".to_owned(),
            1,
            0,
        );
        assert_eq!(found(&mut world), [choice.clone(), elm.clone()]);
        let target = world.target();
        let story = world.store.explain_mod(&target, &hair).unwrap();
        let reason = "It needs CBBE or BHUNP.".to_owned();
        assert!(story.reasons.contains(&reason), "{:?}", story.reasons);

        // One of them is enough, and it does not have to be from Nexus Mods.
        let body = world.add("My body", &[("BHUNP3BBB.esp", b"TES4")]);
        assert_eq!(found(&mut world), [elm.clone()]);
        let bodies = world.store.bodies().unwrap();
        assert_eq!(bodies, BTreeMap::from([(body.clone(), Fits::Bhunp)]));
        world
            .rows
            .iter_mut()
            .find(|row| row.variant_id == body)
            .unwrap()
            .enabled = false;
        world.save();
        assert_eq!(found(&mut world), [choice, elm]);

        // Its page says it too. One made on top of another counts as that one.
        source(&mut world, &body, 198);
        assert!(!world.store.bodies().unwrap().contains_key(&body));
        let body = world.add("Other", &[("CBBE.esp", b"TES4"), ("3BBB.esp", b"TES4")]);
        assert_eq!(world.store.bodies().unwrap()[&body], Fits::Ba3);
    }
}
