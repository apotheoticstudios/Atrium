//! What the page shows of an `Analysis`. With thousands of mods the complete file list runs to
//! hundreds of megabytes, so the page gets a summary and asks for the rows it shows.
use super::{Analysis, Blocker, PreviewFile};
use crate::path_key::{check_path, fold};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Files in one answer. The page asks for all conflicts in such parts, and each time this goes
/// through every file of the profile.
const ROWS: usize = 2000;
pub(crate) const PLUGINS: [&str; 3] = [".esp", ".esm", ".esl"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Filter {
    All,
    Conflict,
    Identical,
    Single,
    Chosen,
    Changes,
    Add,
    Replace,
    Unchanged,
    Blocked,
}
impl Filter {
    const EVERY: [Self; 10] = [
        Self::All,
        Self::Conflict,
        Self::Identical,
        Self::Single,
        Self::Chosen,
        Self::Changes,
        Self::Add,
        Self::Replace,
        Self::Unchanged,
        Self::Blocked,
    ];
    fn holds(self, file: &PreviewFile) -> bool {
        let operation = file.operation.as_deref();
        match self {
            Self::All => true,
            Self::Conflict => differs(file),
            Self::Identical => file.providers.len() > 1 && !differs(file),
            Self::Single => file.providers.len() < 2,
            Self::Chosen => file.reason == "override",
            Self::Changes => matches!(operation, Some("add" | "replace")),
            Self::Add => operation == Some("add"),
            Self::Replace => operation == Some("replace"),
            Self::Unchanged => operation == Some("unchanged"),
            Self::Blocked => operation == Some("blocked"),
        }
    }
}

/// The game only loads plugins and archives from the top level of Data.
pub(crate) fn at_top(key: &str, endings: &[&str]) -> bool {
    let named = |end: &&str| key.len() > end.len() && key.ends_with(end);
    endings.iter().any(named) && !key.contains('/')
}

/// Only overlaps with different bytes count as a conflict.
fn differs(file: &PreviewFile) -> bool {
    let mut digests = file.providers.iter().map(|p| &p.digest);
    let first = digests.next();
    digests.any(|digest| Some(digest) != first)
}

#[derive(Debug, Serialize)]
pub struct Summary {
    /// Names this result in later questions about it.
    pub id: u64,
    pub totals: BTreeMap<Filter, usize>,
    /// Conflicts that each mod wins and loses, by variant ID.
    pub counts: HashMap<String, Score>,
    pub plugins: Vec<Listed>,
    pub archives: Vec<Listed>,
    // shortcut: sends every blocker, page them too if thousands at once turn out to be common
    pub blockers: Vec<Problem>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Score {
    pub wins: usize,
    pub losses: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub key: String,
    pub path: String,
    pub winner_id: String,
}

#[derive(Debug, Serialize)]
pub struct Problem {
    #[serde(flatten)]
    pub blocker: Blocker,
    /// Key of the listed file that it is about, if there is one.
    pub file: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileQuery {
    /// Part of a path or of the name and version of a mod that has the file.
    pub text: String,
    /// A file has to pass all of these.
    pub filters: Vec<Filter>,
    pub selected: Option<Selected>,
    /// The answer holds the rows around this one, or else around the selected file.
    pub around: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Selected {
    Key(String),
    Index(usize),
}

#[derive(Debug, Serialize)]
pub struct FilePage {
    /// Number of files that match the query.
    pub total: usize,
    /// Position of the first of `files` among them.
    pub offset: usize,
    pub files: Vec<PreviewFile>,
    /// The selected file, even if it does not match the query. Without one, the first match.
    pub selected: Option<Found>,
}

#[derive(Debug, Serialize)]
pub struct Found {
    pub index: Option<usize>,
    pub file: PreviewFile,
}

/// The other mod is overwritten by the selected one, overwrites it, or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Relation {
    Overwritten,
    Overwrites,
    Both,
}

impl Analysis {
    pub fn summary(&self, id: u64) -> Summary {
        let mut totals = [0; Filter::EVERY.len()];
        for file in &self.files {
            for (total, filter) in totals.iter_mut().zip(Filter::EVERY) {
                *total += usize::from(filter.holds(file));
            }
        }
        let top = |endings: &[&str]| {
            let listed = self.files.iter().filter(|file| at_top(&file.key, endings));
            listed
                .map(|file| Listed {
                    key: file.key.clone(),
                    path: file.path.clone(),
                    winner_id: file.winner_id.clone(),
                })
                .collect()
        };
        Summary {
            id,
            totals: Filter::EVERY.into_iter().zip(totals).collect(),
            counts: self.counts(),
            plugins: top(&PLUGINS),
            archives: top(&[".bsa"]),
            blockers: self.problems(),
        }
    }

    /// Identical copies are still in the file list, but do not inflate a mod's count.
    fn counts(&self) -> HashMap<String, Score> {
        let mut counts: HashMap<&str, Score> = HashMap::new();
        for file in self.files.iter().filter(|file| differs(file)) {
            let winner = file
                .providers
                .iter()
                .find(|p| p.variant_id == file.winner_id);
            for provider in &file.providers {
                if provider.variant_id == file.winner_id {
                    counts.entry(&provider.variant_id).or_default().wins += 1;
                } else if winner.is_none_or(|winner| winner.digest != provider.digest) {
                    // A mod whose copy matches the winner loses nothing.
                    counts.entry(&provider.variant_id).or_default().losses += 1;
                }
            }
        }
        counts
            .into_iter()
            .map(|(id, score)| (id.to_owned(), score))
            .collect()
    }

    fn problems(&self) -> Vec<Problem> {
        let keys: Vec<_> = self
            .blockers
            .iter()
            .map(|b| check_path(&b.path, false).map(|(_, key)| key))
            .collect();
        let wanted: HashSet<_> = keys.iter().flatten().collect();
        let listed: HashSet<_> = self
            .files
            .iter()
            .map(|file| &file.key)
            .filter(|key| wanted.contains(key))
            .collect();
        self.blockers
            .iter()
            .zip(&keys)
            .map(|(blocker, key)| Problem {
                blocker: blocker.clone(),
                file: key.clone().filter(|key| listed.contains(key)),
            })
            .collect()
    }

    pub fn page(&self, query: &FileQuery) -> FilePage {
        let text = fold(query.text.trim());
        let named: HashSet<_> = self
            .labels
            .iter()
            .filter(|(_, label)| fold(label).contains(&text))
            .map(|(id, _)| id)
            .collect();
        let matches = |file: &PreviewFile| {
            query.filters.iter().all(|filter| filter.holds(file))
                && (text.is_empty()
                    || file.key.contains(&text)
                    || file.providers.iter().any(|p| named.contains(&p.variant_id)))
        };
        let shown: Vec<usize> = (0..self.files.len())
            .filter(|&at| matches(&self.files[at]))
            .collect();
        let picked = match &query.selected {
            Some(Selected::Key(key)) => self.files.iter().position(|file| file.key == *key),
            Some(Selected::Index(index)) => shown.get(*index).or(shown.last()).copied(),
            None => None,
        };
        let selected = picked.or(shown.first().copied()).map(|at| Found {
            index: shown.binary_search(&at).ok(),
            file: self.files[at].clone(),
        });
        let center = query
            .around
            .or(selected.as_ref().and_then(|found| found.index))
            .unwrap_or(0);
        let offset = center
            .saturating_sub(ROWS / 2)
            .min(shown.len().saturating_sub(ROWS));
        FilePage {
            total: shown.len(),
            offset,
            files: shown[offset..]
                .iter()
                .take(ROWS)
                .map(|&at| self.files[at].clone())
                .collect(),
            selected,
        }
    }

    /// How the other mods relate to this one, wherever both have a file with different bytes.
    /// Providers run from lowest to highest priority, and a chosen winner beats them all.
    pub fn related(&self, variant: &str) -> HashMap<String, Relation> {
        let mut related = HashMap::new();
        for file in &self.files {
            let Some(own) = file.providers.iter().position(|p| p.variant_id == variant) else {
                continue;
            };
            for (i, other) in file.providers.iter().enumerate() {
                if other.digest == file.providers[own].digest {
                    continue;
                }
                let beaten =
                    file.winner_id == variant || (other.variant_id != file.winner_id && i < own);
                let relation = if beaten {
                    Relation::Overwritten
                } else {
                    Relation::Overwrites
                };
                related
                    .entry(other.variant_id.clone())
                    .and_modify(|known| {
                        if *known != relation {
                            *known = Relation::Both;
                        }
                    })
                    .or_insert(relation);
            }
        }
        related
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::Provider;
    use serde_json::{json, Value};

    /// Pairs every mod with its content, in mod order.
    fn file(path: &str, owners: &[(&str, &str)]) -> PreviewFile {
        let provider = |&(id, digest): &(&str, &str)| Provider {
            variant_id: id.to_owned(),
            path: path.to_owned(),
            digest: digest.to_owned(),
            bytes: 1,
        };
        PreviewFile {
            key: fold(path),
            path: path.to_owned(),
            providers: owners.iter().map(provider).collect(),
            winner_id: owners.last().unwrap().0.to_owned(),
            reason: "priority".to_owned(),
            operation: None,
            before_digest: None,
            also: None,
        }
    }
    fn analysis(files: Vec<PreviewFile>) -> Analysis {
        let label = |name: &str| (name.to_owned(), format!("{name} 1.0"));
        Analysis {
            files,
            blockers: Vec::new(),
            labels: ["Stone", "Snow", "Moss", "Sky"].map(label).into(),
            order: Vec::new(),
        }
    }
    fn scores(analysis: &Analysis) -> Vec<(String, usize, usize)> {
        let counts = analysis.summary(1).counts.into_iter();
        let mut counts: Vec<_> = counts.map(|(id, s)| (id, s.wins, s.losses)).collect();
        counts.sort();
        counts
    }

    #[test]
    fn only_files_with_different_bytes_count_and_relate_mods() {
        let mut rock = file("textures/rock.dds", &[("Stone", "a"), ("Snow", "b")]);
        rock.winner_id = "Stone".to_owned();
        let all = analysis(vec![
            file("textures/snow.dds", &[("Stone", "a"), ("Snow", "b")]),
            rock,
            file("textures/moss.dds", &[("Stone", "a"), ("Moss", "b")]),
            file("textures/same.dds", &[("Stone", "a"), ("Sky", "a")]),
            file(
                "textures/deep.dds",
                &[("Snow", "c"), ("Moss", "b"), ("Sky", "a")],
            ),
        ]);
        let expected = [
            ("Moss", 1, 1),
            ("Sky", 1, 0),
            ("Snow", 1, 2),
            ("Stone", 1, 2),
        ];
        assert_eq!(
            scores(&all),
            expected.map(|(id, wins, losses)| (id.to_owned(), wins, losses))
        );

        use Relation::{Both, Overwrites, Overwritten};
        let related = |id, others: &[(&str, Relation)]| {
            let others: Vec<_> = others.iter().map(|&(id, r)| (id.to_owned(), r)).collect();
            assert_eq!(all.related(id), HashMap::from_iter(others), "{id}");
        };
        // Stone comes first but was chosen for rock.dds, so it also overwrites Snow.
        related("Stone", &[("Snow", Both), ("Moss", Overwrites)]);
        related(
            "Snow",
            &[("Stone", Both), ("Moss", Overwrites), ("Sky", Overwrites)],
        );
        // Moss only meets Snow in deep.dds. It beats Snow there even though Sky wins the file.
        related(
            "Moss",
            &[
                ("Stone", Overwritten),
                ("Snow", Overwritten),
                ("Sky", Overwrites),
            ],
        );
        related("Unknown", &[]);

        // A copy that is identical to the winner is neither won nor lost.
        let copies = [("Stone", "a"), ("Snow", "b"), ("Moss", "b")];
        assert_eq!(
            scores(&analysis(vec![file("a.dds", &copies)])),
            [("Moss".to_owned(), 1, 0), ("Stone".to_owned(), 0, 1)]
        );
    }

    #[test]
    fn a_summary_has_what_the_game_loads_and_finds_the_file_behind_a_blocker() {
        let mut chosen = file("Stone.ESP", &[("Sky", "a"), ("Stone", "a")]);
        chosen.reason = "override".to_owned();
        chosen.operation = Some("replace".to_owned());
        let mut all = analysis(vec![
            chosen,
            file("Sky.esl", &[("Sky", "a")]),
            file("docs/nested.esp", &[("Stone", "a")]),
            file(".esm", &[("Stone", "a")]),
            file("Sky.bsa", &[("Sky", "a")]),
            file("textures/nested.bsa", &[("Snow", "a"), ("Sky", "b")]),
        ]);
        let about = ["TEXTURES/Nested.bsa", "textures", "../stone.esp", ""];
        all.blockers = about
            .map(|path| Blocker {
                code: "CODE".to_owned(),
                path: path.to_owned(),
                message: "Message".to_owned(),
            })
            .into();
        let summary = serde_json::to_value(all.summary(7)).unwrap();
        assert_eq!(summary["id"], 7);
        assert_eq!(
            summary["totals"],
            json!({
                "all": 6, "conflict": 1, "identical": 1, "single": 4, "chosen": 1,
                "changes": 1, "add": 0, "replace": 1, "unchanged": 0, "blocked": 0,
            })
        );
        assert_eq!(
            summary["plugins"],
            json!([
                { "key": "stone.esp", "path": "Stone.ESP", "winnerId": "Stone" },
                { "key": "sky.esl", "path": "Sky.esl", "winnerId": "Sky" },
            ])
        );
        assert_eq!(summary["archives"].as_array().unwrap().len(), 1);
        let files: Vec<_> = (0..4).map(|i| &summary["blockers"][i]["file"]).collect();
        assert_eq!(files[0], "textures/nested.bsa");
        assert!(files[1..].iter().all(|file| file.is_null()));
        assert_eq!(summary["blockers"][0]["message"], "Message");
    }

    #[test]
    fn a_page_holds_the_rows_around_the_selected_file_or_the_place_asked_for() {
        // Snow also has every second file.
        let files = (0..10_000).map(|i| {
            let owners = [("Snow", "b"), ("Stone", "a")];
            file(&format!("Meshes/{i:04}.nif"), &owners[1 - i % 2..])
        });
        let all = analysis(files.collect());
        let ask = |text: &str, filters: Value, selected: Value, around: Option<usize>| {
            let query = json!({
                "text": text, "filters": filters, "selected": selected, "around": around,
            });
            let page = all.page(&serde_json::from_value(query).unwrap());
            let selected = page.selected.map(|found| (found.index, found.file.key));
            let first = page.files.first().map(|file| file.key.clone());
            assert!(page.files.len() == ROWS || page.files.len() == page.total);
            (page.total, page.offset, first, selected)
        };
        let key = |i: usize| format!("meshes/{i:04}.nif");
        let page = |total, offset, first, selected: (Option<usize>, usize)| {
            let selected = Some((selected.0, key(selected.1)));
            (total, offset, Some(key(first)), selected)
        };
        let none = Value::Null;
        let every = || json!([]);
        assert_eq!(
            ask("", every(), none.clone(), None),
            page(10_000, 0, 0, (Some(0), 0))
        );
        let far = json!({ "key": key(5000) });
        assert_eq!(
            ask("", every(), far.clone(), None),
            page(10_000, 4000, 4000, (Some(5000), 5000))
        );
        assert_eq!(
            ask("", every(), far.clone(), Some(9900)),
            page(10_000, 8000, 8000, (Some(5000), 5000))
        );
        assert_eq!(
            ask("", every(), json!({ "index": 50_000 }), None),
            page(10_000, 8000, 8000, (Some(9999), 9999))
        );
        // Only odd files have two providers, so this one is outside the filter but still shown.
        let shared = || json!(["all", "conflict"]);
        assert_eq!(ask("", shared(), far, None), page(5000, 0, 1, (None, 5000)));
        assert_eq!(
            ask("", shared(), json!({ "index": 2500 }), None),
            page(5000, 1500, 3001, (Some(2500), 5001))
        );
        // A file that is gone gives way to the first match.
        assert_eq!(
            ask("", shared(), json!({ "key": "gone" }), None),
            page(5000, 0, 1, (Some(0), 1))
        );

        // Either kind of slash, any case, and mods whose file loses.
        for (text, total) in [
            (" MESHES\\00 ", 100),
            ("snow 1", 5000),
            ("STONE", 10_000),
            ("moss", 0),
        ] {
            assert_eq!(ask(text, every(), none.clone(), None).0, total, "{text}");
        }
        assert_eq!(ask("moss", every(), none, None), (0, 0, None, None));
    }
}
