//! Which NPCs stay as they are, whatever the rules for clothes and looks say. One record for each
//! profile, and a copy of it goes into the list of rules, so that another PC has it too.
use crate::{
    clothing::{self, Ready},
    looks, read_rows, Result, Store, Target,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
    process::Command,
    thread,
};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct People {
    /// As the programs name them, like `0x1A696~Skyrim.esm`.
    pub never: BTreeSet<String>,
    /// Whether the rules are also about those who can follow the player.
    followers: bool,
    /// What the user knows better about somebody, by each of their records.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tags: BTreeMap<String, Said>,
}

/// The words are those of the program for clothing, like `cook` and `rich`. None is as it finds.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Said {
    #[serde(skip_serializing_if = "Option::is_none")]
    work: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    standing: Option<String>,
}

/// The mods with a list, by what they are made for.
const LISTS: [(&str, &str); 2] = [
    (clothing::SUBJECT, clothing::LIST),
    (looks::SUBJECT, looks::LIST),
];

#[derive(Deserialize)]
struct List {
    /// Not there in one from before.
    people: Option<People>,
}

/// What the programs say about one adult, with the lists that are saved.
#[derive(Debug, Serialize)]
pub struct Card {
    /// The rules of all mods, so it is there without a list of our own too.
    clothes: Option<Value>,
    /// None without a list.
    look: Option<Value>,
}

impl Store {
    /// Why somebody wears what they wear and looks as they do. Both programs refuse whoever is not
    /// surely an adult, and then there is nothing else to say.
    pub(crate) fn person(
        &mut self,
        clothing: Option<PathBuf>,
        looks: Option<PathBuf>,
        target: &Target,
        id: &str,
    ) -> Result<Card> {
        let rows = read_rows(&self.0, &target.id)?;
        let list: Option<Value> = self.made_list(&rows, looks::SUBJECT, looks::LIST)?;
        let mut ready = Vec::new();
        if let Some(program) = clothing {
            let one = self.ready_for(&clothing::PROGRAM, program, target, false)?;
            let mut command = one.command("why");
            command.arg(id);
            ready.push((one, command));
        }
        let wears = ready.len();
        if let Some((program, list)) = looks.zip(list) {
            let one = self.ready_for(&looks::PROGRAM, program, target, false)?;
            let file = one.folder.path().join(looks::LIST);
            fs::write(&file, list.to_string())?;
            let mut command = one.command("why");
            command.arg(file).arg(id).arg("--json");
            ready.push((one, command));
        }
        // An ID is one record, so each program has one answer.
        let ask = |(ready, command): (Ready, Command)| -> Result<Value> {
            let all: Vec<Value> = ready.parse(&ready.ask(command)?)?;
            Ok(all.into_iter().next().unwrap_or_default())
        };
        let mut all = thread::scope(|scope| {
            let works: Vec<_> = ready
                .into_iter()
                .map(|one| scope.spawn(|| ask(one)))
                .collect();
            let ends = works.into_iter().map(|work| work.join());
            ends.map(|end| end.unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
                .collect::<Result<Vec<_>>>()
        })?;
        let look = all.drain(wears..).next();
        Ok(Card {
            clothes: all.pop(),
            look,
        })
    }

    /// The choices in the lists of the profile, by what each list is for.
    fn listed_people(&self, profile_id: &str) -> Result<Vec<(&'static str, People)>> {
        let rows = read_rows(&self.0, profile_id)?;
        let mut lists = Vec::new();
        for (subject, name) in LISTS {
            let list: Option<List> = self.made_list(&rows, subject, name)?;
            lists.extend(list.and_then(|list| Some((subject, list.people?))));
        }
        Ok(lists)
    }

    /// Without a record they are as in the lists of the profile, which can be from another PC.
    pub(crate) fn people(&self, profile_id: &str) -> Result<People> {
        let sql = "SELECT choices FROM people WHERE profile_id=?1";
        let mut find = self.0.prepare_cached(sql)?;
        let kept: Option<String> = find.query_row([profile_id], |r| r.get(0)).optional()?;
        if let Some(people) = kept.and_then(|text| serde_json::from_str(&text).ok()) {
            return Ok(people);
        }
        Ok(joined(self.listed_people(profile_id)?))
    }

    /// What was saved last, for the tool with this list. None if that says the same, or if the
    /// other tool has saved what it is now.
    pub(crate) fn people_before(&self, profile_id: &str, subject: &str) -> Result<Option<People>> {
        let now = self.people(profile_id)?;
        Ok(before(&now, self.listed_people(profile_id)?, subject))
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

    /// What this person is, by all their records. Without any word it is as the program finds.
    pub(crate) fn tag_people(&self, profile_id: &str, ids: &[String], said: Said) -> Result<()> {
        let mut people = self.people(profile_id)?;
        people.tags.retain(|id, _| !ids.contains(id));
        if said != Said::default() {
            people
                .tags
                .extend(ids.iter().map(|id| (id.clone(), said.clone())));
        }
        self.keep_people(profile_id, &people)
    }

    pub(crate) fn keep_people(&self, profile_id: &str, people: &People) -> Result<()> {
        let text = serde_json::to_string(people).expect("only texts and a switch");
        let sql = "INSERT INTO people VALUES(?1,?2)
                   ON CONFLICT(profile_id) DO UPDATE SET choices=excluded.choices";
        self.0.execute(sql, params![profile_id, text])?;
        Ok(())
    }
}

fn before(now: &People, lists: Vec<(&str, People)>, subject: &str) -> Option<People> {
    let own = lists.iter().find(|(of, _)| *of == subject);
    let own = own.map(|(_, people)| people.clone());
    let is_saved = lists.iter().any(|(_, people)| people == now);
    let all = joined(lists);
    (!is_saved && all != *now).then(|| own.unwrap_or(all))
}

/// Whoever is left alone in one of the lists stays so. Followers are only in if no list says no. What
/// the first list says about somebody counts.
fn joined(lists: Vec<(&str, People)>) -> People {
    let tags = lists.iter().rev();
    let tags = tags.flat_map(|(_, list)| list.tags.clone());
    People {
        followers: !lists.is_empty() && lists.iter().all(|(_, list)| list.followers),
        tags: tags.collect(),
        never: lists.into_iter().flat_map(|(_, list)| list.never).collect(),
    }
}

#[test]
fn the_more_careful_list_wins() {
    let list = |id: &str, followers| {
        let never = [id.to_owned()].into();
        let people = People {
            never,
            followers,
            ..People::default()
        };
        ("", people)
    };
    let all = |of: Vec<_>| {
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

#[test]
fn undo_takes_back_only_what_no_tool_has_saved() {
    let of = |ids: &[&str], followers| People {
        never: ids.iter().map(|id| id.to_string()).collect(),
        followers,
        ..People::default()
    };
    let (none, one, two) = (of(&[], false), of(&["a"], false), of(&["a", "b"], true));
    let lists = || vec![("clothes", one.clone()), ("looks", none.clone())];
    assert_eq!(before(&two, lists(), "clothes"), Some(one.clone()));
    assert_eq!(before(&two, lists(), "looks"), Some(none.clone()));
    // The tool for clothes has saved this, so the one for looks does not take it away.
    assert_eq!(before(&one, lists(), "looks"), None);
    // Without a list of its own, the other one says it.
    assert_eq!(
        before(&two, vec![("looks", one.clone())], "clothes"),
        Some(one)
    );
    assert_eq!(before(&two, vec![], "clothes"), Some(none.clone()));
    assert_eq!(before(&none, vec![], "clothes"), None);
}

#[test]
fn a_correction_is_in_both_lists_and_one_from_before_still_loads() {
    let said = |work: &str| Said {
        work: Some(work.into()),
        standing: None,
    };
    let list = |work: &str| People {
        tags: [("a".to_owned(), said(work))].into(),
        ..People::default()
    };
    let all = joined(vec![("clothes", list("cook")), ("looks", list("smith"))]);
    assert_eq!(all.tags["a"], said("cook"));
    let text = serde_json::to_string(&all).unwrap();
    assert!(text.ends_with(r#""tags":{"a":{"work":"cook"}}}"#), "{text}");
    // Without any, it is the same record as before there were any.
    let old = r#"{"never":["a"],"followers":true}"#;
    let people: People = serde_json::from_str(old).unwrap();
    assert_eq!(serde_json::to_string(&people).unwrap(), old);
}
