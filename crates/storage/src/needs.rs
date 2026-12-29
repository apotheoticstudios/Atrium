//! What a mod needs from other mods. The user says so, or its page on Nexus Mods does.
//!
//! Authors also list on their pages what only some people need, so those are hints. What the user
//! says is a warning. Neither keeps Skyrim from starting.
use crate::{health::Problem, Failure, Result, Store};
use rusqlite::{params, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// SKSE on Nexus Mods. It is in the game folder and usually no mod.
const SKSE: u32 = 30379;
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
}

/// The needs of one mod.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Needs {
    pub own: Vec<Need>,
    pub page: Vec<Need>,
}

/// A need that nothing in a profile meets, and that is not optional.
struct Lack {
    need: Need,
    own: bool,
    /// The versions that need it.
    by: Vec<(String, String)>,
    in_library: bool,
}

impl Need {
    /// Whether its note says that the mod works without it. Nexus Mods has nothing else for that.
    /// In "Required, with the optional file" the word is about something else.
    fn is_optional(&self) -> bool {
        let note = self.note.to_lowercase();
        let Some((before, after)) = note.split_once("optional") else {
            return false;
        };
        let before = before.trim_end_matches([' ', '-']);
        let ends = ["not", "non", "n't", "n’t", "the"];
        let needed = ["requir", "need", "must"];
        !ends.iter().any(|word| before.ends_with(word))
            && !needed.iter().any(|word| before.contains(word))
            && !after.trim_start().starts_with("file")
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
            });
        }
        Ok(all)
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
        let mods: HashSet<_> = on.iter().map(|(_, id, ..)| id.as_str()).collect();
        let mut pages: HashSet<_> = on.iter().filter_map(|(.., page)| *page).collect();
        if self.selected_game()?.is_some_and(|game| game.skse) {
            pages.insert(SKSE);
        }
        let mut owned = self.0.prepare(
            "SELECT 1 FROM variants v LEFT JOIN nexus_files n ON n.variant_id=v.id
             WHERE v.mod_id=?1 OR n.mod_id=?2",
        )?;

        let all = self.needs()?;
        let mut lacks: Vec<Lack> = Vec::new();
        for (variant, id, name, _) in &on {
            let Some(needs) = all.get(id) else { continue };
            let own = needs.own.iter().map(|need| (need, true));
            for (need, own) in own.chain(needs.page.iter().map(|need| (need, false))) {
                let met = match (&need.mod_id, need.nexus_mod) {
                    (Some(id), _) => mods.contains(id.as_str()),
                    (_, page) => page.is_none_or(|page| pages.contains(&page)),
                };
                if met || need.is_optional() {
                    continue;
                }
                let same = |lack: &&mut Lack| {
                    (&lack.need.mod_id, lack.need.nexus_mod) == (&need.mod_id, need.nexus_mod)
                };
                let by = (variant.clone(), name.clone());
                if let Some(lack) = lacks.iter_mut().find(same) {
                    lack.own |= own;
                    if !lack.by.contains(&by) {
                        lack.by.push(by);
                    }
                    continue;
                }
                lacks.push(Lack {
                    in_library: owned.exists(params![need.mod_id, need.nexus_mod])?,
                    need: need.clone(),
                    own,
                    by: vec![by],
                });
            }
        }
        Ok(lacks)
    }

    /// One problem for each thing that mods of a profile need and that is not on there.
    pub(crate) fn unmet_needs(&self, profile: &str) -> Result<Vec<Problem>> {
        let problem = |lack: Lack| {
            let names: Vec<_> = lack.by.iter().take(5).map(|(_, name)| &name[..]).collect();
            let more = match lack.by.len() - names.len() {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            let says = match (lack.own, lack.by.len()) {
                (true, 1) => "needs it",
                (true, _) => "need it",
                (false, 1) => {
                    "lists it as needed on Nexus Mods. Its page says if everybody needs it"
                }
                (false, _) => {
                    "list it as needed on Nexus Mods. Their pages say if everybody needs it"
                }
            };
            let place = match lack.in_library {
                true => "It is in your library but not on in this profile.",
                false => "It is not in your library.",
            };
            let thing = match &lack.need.mod_id {
                Some(id) => id.clone(),
                None => format!("nexus:{}", lack.need.nexus_mod.unwrap_or_default()),
            };
            Problem {
                key: format!("NEEDS:{thing}"),
                level: if lack.own { "warning" } else { "hint" },
                title: format!("{} is missing", lack.need.name),
                text: format!("{}{more} {says}. {place}", names.join(", ")),
                mods: lack.by.into_iter().map(|(id, _)| id).collect(),
                fix: lack.in_library.then_some("enable"),
                need: Some(lack.need),
                ..Problem::default()
            }
        };
        Ok(self.lacks(profile)?.into_iter().map(problem).collect())
    }

    /// The names of what one version needs and does not have in a profile.
    pub(crate) fn lacked_by(&self, profile: &str, variant: &str) -> Result<Vec<String>> {
        let lacks = self.lacks(profile)?.into_iter();
        let lacks = lacks.filter(|lack| lack.by.iter().any(|(id, _)| id == variant));
        Ok(lacks.map(|lack| lack.need.name).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{plugins::tests::World, runs::Places, Action};

    #[test]
    fn only_a_note_that_calls_the_mod_optional_counts() {
        let optional = |note: &str| {
            let note = note.to_owned();
            Need {
                note,
                ..Need::default()
            }
            .is_optional()
        };
        for note in [
            "Optional",
            "(optional)",
            "OPTIONAL - only needed for the menu",
            "Recommended, but optional.",
        ] {
            assert!(optional(note), "{note}");
        }
        for note in [
            "",
            "Required",
            "Not optional!",
            "This isn't optional",
            "non-optional",
            "Required, and get the optional patch",
            "Main file and optional files",
        ] {
            assert!(!optional(note), "{note}");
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
        let skse = (format!("Page {SKSE} is missing"), "hint", 1, None);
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
}
