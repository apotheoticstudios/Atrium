//! Which NPCs stay as they are, whatever the rules for clothes and looks say. One record for each
//! profile, and a copy of it goes into the list of rules, so that another PC has it too.
use crate::{read_rows, Result, Store};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct People {
    /// As the programs name them, like `0x1A696~Skyrim.esm`.
    pub never: BTreeSet<String>,
    /// Whether the rules are also about those who can follow the player.
    followers: bool,
}

/// The mods with a list, by what they are made for.
const LISTS: [(&str, &str); 2] = [
    (crate::clothing::SUBJECT, crate::clothing::LIST),
    (crate::looks::SUBJECT, crate::looks::LIST),
];

#[derive(Deserialize)]
struct List {
    /// Not there in one from before.
    people: Option<People>,
}

impl Store {
    /// Without a record they are as in the lists of the profile, which can be from another PC.
    pub(crate) fn people(&self, profile_id: &str) -> Result<People> {
        let sql = "SELECT choices FROM people WHERE profile_id=?1";
        let mut find = self.0.prepare_cached(sql)?;
        let kept: Option<String> = find.query_row([profile_id], |r| r.get(0)).optional()?;
        if let Some(people) = kept.and_then(|text| serde_json::from_str(&text).ok()) {
            return Ok(people);
        }
        let rows = read_rows(&self.0, profile_id)?;
        let mut lists = Vec::new();
        for (subject, name) in LISTS {
            let list: Option<List> = self.made_list(&rows, subject, name)?;
            lists.extend(list.and_then(|list| list.people));
        }
        Ok(joined(lists))
    }

    pub(crate) fn never_change(&self, profile_id: &str, ids: Vec<String>, on: bool) -> Result<()> {
        let mut people = self.people(profile_id)?;
        if on {
            people.never.extend(ids);
        } else {
            people.never.retain(|id| !ids.contains(id));
        }
        self.keep_people(profile_id, &people)
    }

    pub(crate) fn followers_too(&self, profile_id: &str, on: bool) -> Result<()> {
        let mut people = self.people(profile_id)?;
        people.followers = on;
        self.keep_people(profile_id, &people)
    }

    fn keep_people(&self, profile_id: &str, people: &People) -> Result<()> {
        let text = serde_json::to_string(people).expect("only texts and a switch");
        let sql = "INSERT INTO people VALUES(?1,?2)
                   ON CONFLICT(profile_id) DO UPDATE SET choices=excluded.choices";
        self.0.execute(sql, params![profile_id, text])?;
        Ok(())
    }
}

/// Whoever is left alone in one of the lists stays so. Followers are only in if no list says no.
fn joined(lists: Vec<People>) -> People {
    People {
        followers: !lists.is_empty() && lists.iter().all(|list| list.followers),
        never: lists.into_iter().flat_map(|list| list.never).collect(),
    }
}

#[test]
fn the_more_careful_list_wins() {
    let list = |id: &str, followers| People {
        never: [id.to_owned()].into(),
        followers,
    };
    let all = |of: Vec<People>| {
        let all = joined(of);
        (Vec::from_iter(all.never).join(" "), all.followers)
    };
    assert_eq!(all(vec![]), (String::new(), false));
    let both = vec![list("a", true), list("b", true)];
    assert_eq!(all(both), ("a b".into(), true));
    assert_eq!(
        all(vec![list("a", true), list("a", false)]),
        ("a".into(), false)
    );
}
