//! Writes a file for every crash and problem that the user solved, for a knowledge base.
//!
//! - It is off until the user turns it on, and only counts what goes wrong from then on.
//! - The files wait in the folder `solved` beside the catalogue until something sends them.
//!   `solved.json` knows what is still open. Losing it loses no more than that.
//! - What a button of Atrium solved gets no file.
//! - A file is made of chosen facts, and `Cleaner` takes out what is private and still got in.
//! - Nothing here makes a run or a check fail. What goes wrong is in the log.
#[cfg(test)]
mod tests;

use crate::{
    clashes::CLASH,
    events::{self, now, Event, EventQuery},
    handover,
    health::Problem,
    history::{Difference, Moment},
    ini, launcher,
    logs::{self, format_utc, Level, Source},
    plugins,
    profile_data::{self, Group, INI},
    runs::{Certainty, Finding, MADE},
    saves, Failure, Result, Store,
};
use atrium_traces::clean::has_path;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

const FOLDER: &str = "solved";
const BOOK: &str = "solved.json";
/// Starts of Skyrim that are looked at.
const RUNS: usize = 300;
/// How many good runs show that a crash is over which came with every start.
const ENOUGH: usize = 3;
/// For how long a change can come from a button on the page Problems, which may download first.
// shortcut: goes by the time, so a slower download counts as the user's, note it with the import
// if such files turn up
const HOUR: i64 = 60 * 60 * 1000;
/// Somebody who puts a list of mods together has a problem after every other step.
const MINUTE: i64 = 60 * 1000;
/// Names in one line, lines of one kind and causes in a file.
const MOST: usize = 20;
const MOST_CAUSES: usize = 3;
/// How much of the past the book keeps.
const KEPT: usize = 500;
/// Longer files cannot be from here. GitHub takes 65,536 characters.
const LONGEST: u64 = 60_000;
/// GitHub refuses one with more than 256 characters.
const LONGEST_TITLE: usize = 200;

/// Held while the book is read and written.
static BUSY: Mutex<()> = Mutex::new(());

#[derive(Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
struct Book {
    /// The last event before the user turned this on. None while it is off.
    from: Option<i64>,
    crashes: Vec<Crash>,
    open: Vec<Open>,
    helped: Vec<Helped>,
    settings: Vec<Settings>,
    /// The pages of mods on Nexus Mods. The one that made trouble may be deleted by then.
    pages: BTreeMap<String, u32>,
}
/// A crash that is over.
#[derive(Clone, PartialEq, Deserialize, Serialize)]
struct Crash {
    profile: String,
    /// The same for the same crash.
    key: String,
    /// The last run with it, and the first one with the solution.
    bad: i64,
    good: i64,
    /// The ID of the file about it. None if Atrium solved it.
    file: Option<String>,
    solution: Vec<String>,
    /// Undoing the solution brought it back once.
    confirmed: bool,
    /// It came back since.
    back: bool,
}
/// An entry of the page Problems.
#[derive(Clone, PartialEq, Deserialize, Serialize)]
struct Open {
    profile: String,
    key: String,
    title: String,
    text: String,
    files: Vec<String>,
    /// Turning something off is what helps.
    off_helps: bool,
    /// When a check found it first and last, in milliseconds since 1970.
    found: i64,
    seen: i64,
    /// The profile at the last check.
    point: Point,
}
/// The user pressed the button of an entry.
#[derive(Clone, PartialEq, Deserialize, Serialize)]
struct Helped {
    profile: String,
    key: String,
    at: i64,
}
/// The settings of a profile from this run on.
#[derive(Clone, PartialEq, Deserialize, Serialize)]
struct Settings {
    profile: String,
    run: i64,
    values: BTreeMap<String, String>,
}
/// A profile right after an event, or as it is now if there is none.
#[derive(Clone, Default, PartialEq, Deserialize, Serialize)]
struct Point {
    event: Option<i64>,
    skyrim: Option<String>,
    skse: Option<String>,
}

/// One change between two points.
#[derive(Default)]
struct Step {
    text: String,
    /// It only turned something off or took it away.
    off: bool,
    /// Neither a button of Atrium nor a tool does this.
    outside: bool,
}
/// A start of Skyrim that says something about the mods.
struct Start {
    event: Event,
    /// None if it went well.
    issue: Option<Issue>,
}
struct Issue {
    key: String,
    title: String,
    /// Facts by their name.
    facts: Vec<(&'static str, String)>,
}

/// What the page shows about this.
#[derive(Debug, PartialEq, Serialize)]
pub struct Solved {
    pub on: bool,
    /// How many files wait.
    pub files: usize,
}
/// A file that is ready to be sent.
#[derive(Debug, PartialEq)]
pub struct Letter {
    pub id: String,
    pub title: String,
    pub body: String,
}

impl Book {
    fn crash(&self, profile: &str, key: &str) -> Option<&Crash> {
        let mut crashes = self.crashes.iter();
        crashes.find(|crash| crash.profile == profile && crash.key == key)
    }
    fn settings_at(&self, profile: &str, event: i64) -> Option<&BTreeMap<String, String>> {
        let mut all = self.settings.iter();
        let last = all.rfind(|s| s.profile == profile && s.run <= event);
        Some(&last?.values)
    }
    /// Whether a button did what happened at this time. One of another entry only counts after
    /// `since`, when the problem was last there.
    fn has_helped(&self, profile: &str, key: &str, since: i64, time: i64) -> bool {
        self.helped.iter().any(|helped| {
            helped.profile == profile
                && (helped.at..=helped.at + HOUR).contains(&time)
                && (helped.at >= since || helped.key == key)
        })
    }
    fn trim(&mut self) {
        fn last<T>(list: &mut Vec<T>) {
            list.drain(..list.len().saturating_sub(KEPT));
        }
        last(&mut self.crashes);
        last(&mut self.open);
        last(&mut self.helped);
        last(&mut self.settings);
    }
}

impl Point {
    fn of(event: &Event) -> Self {
        let detail = |name: &str| Some(event.details.get(name)?.as_str()?.to_owned());
        Self {
            event: Some(event.id),
            skyrim: detail("version"),
            skse: detail("skse"),
        }
    }
}

fn many(names: &[String]) -> String {
    let more = names.len().saturating_sub(MOST);
    let mut text = names[..names.len() - more].join(", ");
    if more > 0 {
        let _ = write!(text, " and {more} more");
    }
    text
}
fn day(time: i64) -> String {
    format_utc(time)[..10].to_owned()
}
fn or_none(version: &Option<String>) -> &str {
    version.as_deref().unwrap_or("none")
}
fn id_of(parts: &[&str]) -> String {
    let digest = Sha256::digest(parts.join("\n"));
    digest[..6]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl Store {
    fn solved_folder(&self) -> PathBuf {
        self.catalogue().with_file_name(FOLDER)
    }
    /// Changes the book, if the user wants one.
    fn with_book(&self, work: impl FnOnce(&mut Book) -> Result<()>) {
        let _busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
        let old = self.book();
        if old.from.is_none() {
            return;
        }
        let mut new = old.clone();
        let done = work(&mut new).and_then(|()| {
            new.trim();
            if new == old {
                return Ok(());
            }
            self.save_book(&new)
        });
        if let Err(failure) = done {
            logs::error(format!(
                "Solved problems: {} {}",
                failure.code, failure.message
            ));
        }
    }
    fn book(&self) -> Book {
        let path = self.catalogue().with_file_name(BOOK);
        let text = match fs::read(&path) {
            Ok(text) => text,
            Err(_) => return Book::default(),
        };
        serde_json::from_slice(&text).unwrap_or_else(|error| {
            logs::error(format!("Solved problems: {BOOK} is damaged: {error}"));
            Book::default()
        })
    }
    fn save_book(&self, book: &Book) -> Result<()> {
        let text = serde_json::to_vec(book).map_err(std::io::Error::from)?;
        handover::write(&self.catalogue().with_file_name(BOOK), &text)
    }

    pub fn solved(&self) -> Solved {
        Solved {
            on: self.book().from.is_some(),
            files: self.solved_files().len(),
        }
    }
    /// Turns it on or off. Files that wait stay in both cases.
    pub fn collect_solved(&self, on: bool) -> Result<Solved> {
        {
            let _busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
            if on != self.book().from.is_some() {
                let from = on.then(|| self.last_event()).transpose()?;
                self.save_book(&Book {
                    from,
                    ..Book::default()
                })?;
            }
        }
        Ok(self.solved())
    }
    /// The folder with the files, to show it.
    pub fn open_solved(&self) -> Result<PathBuf> {
        let folder = self.solved_folder();
        fs::create_dir_all(&folder)?;
        Ok(folder)
    }
    /// The files that wait, the oldest first.
    pub fn solved_files(&self) -> Vec<PathBuf> {
        let entries = fs::read_dir(self.solved_folder()).into_iter().flatten();
        let files = entries.flatten().map(|entry| entry.path());
        let is_own = |path: &PathBuf| {
            path.extension().is_some_and(|end| end == "md") && launcher::is_regular(path)
        };
        let mut files: Vec<_> = files.filter(is_own).collect();
        files.sort();
        files
    }
    /// What to send of a file. `secrets` are texts that must not be in it. Fails if something
    /// private is still in it, or if it is not from here.
    pub fn letter(&self, file: &Path, secrets: &[&str]) -> Result<Letter> {
        let odd = Failure::new(
            "ODD_FILE",
            "This file is too long, or its title or ID is missing, so Atrium does not send it.",
        );
        let text = crate::runs::watch::read(file, LONGEST).ok_or(odd.clone())?;
        let text = String::from_utf8(text).map_err(|_| odd.clone())?;
        let body = self.solved_cleaner(secrets)?.clean(&text);
        if has_path(&body) {
            return Err(Failure::new(
                "PRIVATE",
                "This file names a folder of this PC, so Atrium does not send it. Remove that, or delete the file.",
            ));
        }
        let title = body.lines().next().and_then(|line| line.strip_prefix("# "));
        let id = body.lines().find_map(|line| line.strip_prefix("- ID: "));
        match (title, id) {
            (Some(title), Some(id)) if !id.trim().is_empty() => Ok(Letter {
                id: id.trim().to_owned(),
                title: title.trim().chars().take(LONGEST_TITLE).collect(),
                body,
            }),
            _ => Err(odd),
        }
    }
    fn solved_cleaner(&self, secrets: &[&str]) -> Result<atrium_traces::clean::Cleaner> {
        let mut profiles = self.0.prepare("SELECT id FROM profiles")?;
        let profiles = profiles.query_map([], |r| r.get::<_, String>(0))?;
        let mut names = Vec::new();
        for profile in profiles {
            names.extend(saves::characters(&self.1, &profile?));
        }
        self.cleaner(secrets, names)
    }

    fn last_event(&self) -> Result<i64> {
        let sql = "SELECT COALESCE(MAX(id),0) FROM events";
        Ok(self.2.db().query_row(sql, [], |r| r.get(0))?)
    }
    /// The version of SKSE in the folder of the game.
    pub(crate) fn skse_version(&self) -> Option<String> {
        let game = self.selected_game().ok()??;
        let version = launcher::version_of(&Path::new(&game.folder).join("skse64_loader.exe"))?;
        // 2.2.6 calls itself 0.2.2.6.
        Some(version.strip_prefix("0.").unwrap_or(&version).to_owned())
    }
    fn here(&self) -> Result<Point> {
        Ok(Point {
            event: None,
            skyrim: self.selected_game()?.and_then(|game| game.runtime),
            skse: self.skse_version(),
        })
    }
    /// Somebody looks for a broken mod in this copy of a profile, and changes it all the time.
    pub(crate) fn is_trial(&self, profile: &str) -> Result<bool> {
        let sql = "SELECT EXISTS(SELECT 1 FROM searches WHERE trial=?1)";
        Ok(self.0.query_row(sql, [profile], |r| r.get(0))?)
    }
    fn note_pages(&self, book: &mut Book) -> Result<()> {
        let mut find = self.0.prepare(
            "SELECT v.name||' '||v.version,n.mod_id FROM variants v
             JOIN nexus_files n ON n.variant_id=v.id",
        )?;
        let pages = find.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let pages = pages.collect::<rusqlite::Result<BTreeMap<String, u32>>>()?;
        if book.pages.len() > 10 * KEPT {
            book.pages.clear();
        }
        book.pages.extend(pages);
        Ok(())
    }

    /// Whether two runs are alike, without reading the whole profile twice.
    fn is_same(&self, book: &Book, profile: &str, from: &Point, to: &Point) -> Result<bool> {
        let (Some(start), Some(end)) = (from.event, to.event) else {
            return Ok(false);
        };
        let sql = "SELECT EXISTS(SELECT 1 FROM states
                     WHERE profile_id=?3 AND event_id>?1 AND event_id<=?2)
                   OR EXISTS(SELECT 1 FROM events
                     WHERE id>?1 AND id<?2 AND kind IN ('tool','outside')
                     AND (profile_id IS NULL OR profile_id=?3))";
        let db = self.2.db();
        let changed: bool = db.query_row(sql, params![start, end, profile], |r| r.get(0))?;
        Ok(!changed
            && (&from.skyrim, &from.skse) == (&to.skyrim, &to.skse)
            && book.settings_at(profile, start) == book.settings_at(profile, end))
    }
    /// Everything that changed from one point to the other.
    fn steps(&self, book: &Book, profile: &str, from: &Point, to: &Point) -> Result<Vec<Step>> {
        if self.is_same(book, profile, from, to)? {
            return Ok(Vec::new());
        }
        let moment = |point: &Point| Moment {
            profile_id: profile.to_owned(),
            event: point.event,
        };
        let since = self.compare_profiles(&moment(from), &moment(to))?;
        let start = from.event.unwrap_or(i64::MAX);
        let end = to.event.unwrap_or(i64::MAX);

        let between = {
            let db = self.2.db();
            let mut find = db.prepare_cached(&format!(
                "SELECT {} FROM events e WHERE id>?1 AND id<?2 AND kind IN ('tool','outside')
                 AND (profile_id IS NULL OR profile_id=?3) ORDER BY id LIMIT 200",
                events::EVENT
            ))?;
            let events = find.query_map(params![start, end, profile], |r| events::event(r, 0))?;
            events.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut steps = Vec::new();
        let mut tools = BTreeSet::new();
        for event in between.iter().filter(|event| event.kind == "tool") {
            if verdict(event) == Some("good") && tools.insert(&event.subject) {
                steps.push(Step {
                    text: format!("Ran {}", event.subject),
                    ..Step::default()
                });
            }
        }
        // The mod with the output of a tool changes along with it.
        let made: HashSet<String> = match tools.is_empty() {
            true => HashSet::new(),
            false => {
                let sql = "SELECT name||' '||version FROM variants WHERE substr(id,1,?1)=?2";
                let mut find = self.0.prepare(sql)?;
                let made = find.query_map(params![MADE.len(), MADE], |r| r.get(0))?;
                made.collect::<rusqlite::Result<_>>()?
            }
        };
        profile_steps(&since, &made, &book.pages, &mut steps);

        let outside = |text: String| Step {
            text,
            outside: true,
            ..Step::default()
        };
        if let (Some(old), Some(new)) = (
            from.event.and_then(|run| book.settings_at(profile, run)),
            to.event.and_then(|run| book.settings_at(profile, run)),
        ) {
            let names: BTreeSet<_> = old.keys().chain(new.keys()).collect();
            let changed = names
                .into_iter()
                .filter(|name| old.get(*name) != new.get(*name));
            steps.extend(changed.take(MOST).map(|name| {
                let value = |all: &BTreeMap<String, String>| {
                    all.get(name).map_or("not set".into(), String::clone)
                };
                outside(format!(
                    "Setting {name}: from {} to {}",
                    value(old),
                    value(new)
                ))
            }));
        }
        let versions = [
            ("Skyrim", &from.skyrim, &to.skyrim),
            ("SKSE", &from.skse, &to.skse),
        ];
        let versions = versions.iter().filter(|(_, old, new)| old != new);
        let versions: Vec<_> = versions
            .map(|(name, old, new)| {
                outside(format!("{name}: from {} to {}", or_none(old), or_none(new)))
            })
            .collect();
        // An update brings many files along.
        if versions.is_empty() {
            for event in between.iter().filter(|event| event.kind == "outside") {
                let files = self.2.files(event.id, "", 0, 1000)?.files;
                // The folders of the user have names of saves in them.
                let of_the_game = |path: &str| {
                    let own = ["Documents/", "AppData/", "Output/", "Tool/"];
                    !own.iter().any(|name| path.starts_with(name)) && !path.ends_with(".log")
                };
                let files = files.into_iter().map(|file| file.path);
                let files: Vec<_> = files.filter(|path| of_the_game(path)).collect();
                if !files.is_empty() {
                    let text =
                        format!("Files of the game changed without Atrium: {}", many(&files));
                    steps.push(outside(text));
                }
            }
        }
        steps.extend(versions);
        Ok(steps)
    }
    /// Whether the user had a part in these steps. `since` is when the problem was last there.
    fn by_user(
        &self,
        book: &Book,
        steps: &[Step],
        (profile, key): (&str, &str),
        since: i64,
        (from, to): (&Point, &Point),
    ) -> Result<bool> {
        if steps.iter().any(|step| step.outside) {
            return Ok(true);
        }
        let db = self.2.db();
        let mut find = db.prepare_cached(
            "SELECT started FROM events WHERE id>?1 AND id<?2 AND profile_id=?3
             AND (kind='tool' OR id IN (SELECT event_id FROM states))",
        )?;
        let start = from.event.unwrap_or(i64::MAX);
        let end = to.event.unwrap_or(i64::MAX);
        let times = find.query_map(params![start, end, profile], |r| r.get::<_, i64>(0))?;
        let times = times.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut times = times.into_iter();
        Ok(times.any(|time| !book.has_helped(profile, key, since, time)))
    }

    /// The user pressed the buttons of these entries, so Atrium does what comes next.
    pub fn helped(&self, profile: &str, keys: &[String]) {
        self.with_book(|book| {
            let at = now();
            book.helped.extend(keys.iter().map(|key| Helped {
                profile: profile.to_owned(),
                key: key.clone(),
                at,
            }));
            Ok(())
        });
    }

    /// Compares the entries of the page Problems with those of the last check.
    pub(crate) fn note_problems(&self, profile: &str, problems: &[Problem]) {
        self.with_book(|book| {
            if self.is_trial(profile)? {
                return Ok(());
            }
            let mut listed: BTreeMap<&str, Vec<&Problem>> = BTreeMap::new();
            for problem in problems.iter().filter(|problem| counts(&problem.key)) {
                listed.entry(&problem.key).or_default().push(problem);
            }
            let (event, here, now) = (self.last_event()?, self.here()?, now());
            let all = std::mem::take(&mut book.open);
            let (own, others): (Vec<_>, _) =
                all.into_iter().partition(|open| open.profile == profile);
            book.open = others;
            let mut known = BTreeMap::new();
            for open in own {
                if listed.contains_key(open.key.as_str()) {
                    known.insert(open.key.clone(), open);
                } else if let Err(failure) = self.settle(book, &open, &here) {
                    logs::error(format!("Solved problem: {}", failure.message));
                }
            }
            if !listed.is_empty() {
                self.note_pages(book)?;
            }
            for (key, all) in listed {
                let texts: BTreeSet<_> = all.iter().map(|problem| problem.text.as_str()).collect();
                let files: BTreeSet<_> = all.iter().flat_map(|problem| &problem.files).collect();
                book.open.push(Open {
                    profile: profile.to_owned(),
                    key: key.to_owned(),
                    title: all[0].title.clone(),
                    text: texts.into_iter().take(MOST).collect::<Vec<_>>().join("\n"),
                    files: files.into_iter().take(MOST).cloned().collect(),
                    off_helps: all.iter().any(|problem| problem.fix == Some("disable")),
                    found: known.get(key).map_or(now, |open| open.found),
                    seen: now,
                    point: Point {
                        event: Some(event),
                        ..here.clone()
                    },
                });
            }
            Ok(())
        });
    }
    /// Writes a file about an entry that is gone, if the user did something about it.
    fn settle(&self, book: &Book, open: &Open, here: &Point) -> Result<()> {
        let steps = self.steps(book, &open.profile, &open.point, here)?;
        let own = (open.profile.as_str(), open.key.as_str());
        // Without the mod there is no problem, but nothing is solved either.
        let gave_up = !open.off_helps && steps.iter().all(|step| step.off);
        if steps.is_empty()
            || gave_up
            || open.seen - open.found < MINUTE
            || !self.by_user(book, &steps, own, open.seen, (&open.point, here))?
        {
            return Ok(());
        }
        let mut facts = vec![("Kind", "problem that Atrium found".to_owned())];
        if !open.files.is_empty() {
            facts.push(("Files", many(&open.files)));
        }
        facts.extend(versions(&open.point));
        facts.push((
            "Found",
            format!("{} to {}", day(open.found), day(open.seen)),
        ));
        facts.push(("Certainty", certainty(steps.len()).into()));
        let texts: Vec<_> = steps.iter().map(|step| step.text.clone()).collect();
        let id = id_of(&[&open.profile, &open.key, &open.found.to_string()]);
        let mut parts = vec![
            ("What Atrium said", vec![open.text.clone()]),
            ("What solved it", texts),
        ];
        parts.extend(only_off(&steps));
        self.write_solved(&id, &format!("Solved: {}", open.title), &facts, &parts)
    }

    /// Looks whether a crash is over or back after a run of Skyrim. `new` is one that just ended.
    pub(crate) fn note_runs(&self, event: &Event, new: bool) {
        let Some(profile) = event.profile_id.as_deref().filter(|_| event.kind == "game") else {
            return;
        };
        self.with_book(|book| {
            if self.is_trial(profile)? {
                return Ok(());
            }
            if new {
                let values = self.settings_of(profile)?;
                if book.settings_at(profile, event.id) != Some(&values) {
                    book.settings.push(Settings {
                        profile: profile.to_owned(),
                        run: event.id,
                        values,
                    });
                }
            }
            let starts = self.starts(profile)?;
            let from = book.from.unwrap_or_default();
            let bad = starts.iter().filter(|start| start.event.id > from);
            let keys: BTreeSet<_> = bad
                .filter_map(|start| Some(start.issue.as_ref()?.key.as_str()))
                .collect();
            if !keys.is_empty() {
                self.note_pages(book)?;
            }
            for key in keys {
                if let Err(failure) = self.follow_crash(book, profile, key, &starts) {
                    logs::error(format!("Solved crash: {}", failure.message));
                }
            }
            Ok(())
        });
    }
    /// The settings of a profile by their file, section and name.
    fn settings_of(&self, profile: &str) -> Result<BTreeMap<String, String>> {
        let folder = profile_data::folder(&self.1, profile, Group::Ini)?;
        let mut values = BTreeMap::new();
        for file in INI {
            let Some(text) = handover::read(&folder.join(file))? else {
                continue;
            };
            for setting in ini::read(&plugins::decode(&text)) {
                let name = format!("{file} [{}] {}", setting.section, setting.key);
                values.insert(name, setting.value.unwrap_or_default());
            }
        }
        Ok(values)
    }
    /// The last starts of Skyrim that say something, the oldest first.
    fn starts(&self, profile: &str) -> Result<Vec<Start>> {
        let events = self.2.list(&EventQuery {
            kinds: vec!["game".into()],
            profile_id: Some(profile.to_owned()),
            limit: RUNS,
            ..EventQuery::default()
        })?;
        let mut starts = Vec::new();
        for event in events.into_iter().rev() {
            let issue = match verdict(&event) {
                Some("good") => None,
                Some(how @ ("crashed" | "hung" | "notStarted")) => {
                    Some(issue(&event, how, &self.findings(event.id)?))
                }
                _ => continue,
            };
            starts.push(Start { event, issue });
        }
        Ok(starts)
    }
    fn follow_crash(
        &self,
        book: &mut Book,
        profile: &str,
        key: &str,
        starts: &[Start],
    ) -> Result<()> {
        let place = |crash: &Crash| crash.profile == profile && crash.key == key;
        let mut known = book.crash(profile, key).cloned();
        let after = known.as_ref().map_or(0, |crash| crash.good);
        let after = after.max(book.from.unwrap_or_default());
        let has_it = |start: &Start| start.issue.as_ref().is_some_and(|issue| issue.key == key);
        let is_new = |start: &Start| start.event.id > after && has_it(start);
        let first = starts.iter().position(is_new);
        let last = starts.iter().rposition(is_new);
        let (Some(first), Some(last)) = (first, last) else {
            return Ok(());
        };
        let of_run = |start: &Start| Point::of(&start.event);

        if let Some(crash) = known.as_mut().filter(|crash| !crash.back) {
            crash.back = true;
            if crash.file.is_some() {
                self.came_back(book, crash, &starts[first])?;
            }
            book.crashes.retain(|crash| !place(crash));
            book.crashes.push(crash.clone());
        }

        // The first good run after a change. Those before it were luck.
        let (bad, was) = (&starts[last], of_run(&starts[last]));
        let mut found = None;
        for (at, start) in starts.iter().enumerate().skip(last + 1) {
            if start.issue.is_none() {
                let steps = self.steps(book, profile, &was, &of_run(start))?;
                if !steps.is_empty() {
                    found = Some((at, steps));
                    break;
                }
            }
        }
        let Some((good, steps)) = found else {
            return Ok(());
        };
        let well = starts[good..].iter().filter(|start| start.issue.is_none());
        let well = well.count();
        // How often it came. Good runs right before the first one count too, if nothing changed.
        let crashes = starts[first..=last].iter().filter(|s| has_it(s)).count();
        let needed = |all: usize| (ENOUGH * all).div_ceil(crashes);
        let mut all = good - first;
        for start in starts[..first].iter().rev() {
            let to = of_run(&starts[first]);
            if well < needed(all)
                || start.issue.is_some()
                || !self.steps(book, profile, &of_run(start), &to)?.is_empty()
            {
                break;
            }
            all += 1;
        }
        if well < needed(all) {
            return Ok(());
        }

        let solution: Vec<_> = steps.iter().map(|step| step.text.clone()).collect();
        let mut crash = Crash {
            profile: profile.to_owned(),
            key: key.to_owned(),
            bad: bad.event.id,
            good: starts[good].event.id,
            file: None,
            solution,
            confirmed: false,
            back: false,
        };
        let ended = bad.event.ended.unwrap_or(bad.event.started);
        let to = of_run(&starts[good]);
        let known = known.filter(|known| known.file.is_some());
        let same = |known: &&Crash| {
            let mut own = crash.solution.iter();
            known.confirmed && own.all(|step| known.solution.contains(step))
        };
        if let Some(known) = known.as_ref().filter(same) {
            // The file about it says so already.
            crash.file.clone_from(&known.file);
            crash.confirmed = true;
        } else if self.by_user(book, &steps, (profile, key), ended, (&was, &to))? {
            let id = id_of(&[profile, key, &bad.event.id.to_string()]);
            let issue = bad.issue.as_ref().expect("a bad run has one");
            let mut facts = issue.facts.clone();
            facts.extend(versions(&was));
            let started = |at: usize| day(starts[at].event.started);
            facts.push((
                "Bad runs",
                format!(
                    "{crashes} of {all}, {} to {}",
                    started(first),
                    started(last)
                ),
            ));
            facts.push((
                "Good runs since",
                format!("{well}, {} to {}", started(good), started(starts.len() - 1)),
            ));
            facts.push(("Certainty", certainty(steps.len()).into()));
            if let Some(file) = known.as_ref().and_then(|known| known.file.as_ref()) {
                let text = if known.as_ref().is_some_and(|known| known.confirmed) {
                    "see also"
                } else {
                    "did not hold:"
                };
                facts.push(("Earlier solution", format!("{text} {file}")));
            }
            let mut parts = Vec::new();
            let causes = self.causes_of(bad.event.id)?;
            if !causes.is_empty() {
                parts.push(("What Atrium said", causes));
            }
            parts.push(("What solved it", crash.solution.clone()));
            parts.extend(only_off(&steps));
            self.write_solved(&id, &format!("Solved: {}", issue.title), &facts, &parts)?;
            crash.file = Some(id);
        }
        book.crashes.retain(|crash| !place(crash));
        book.crashes.push(crash);
        Ok(())
    }
    /// Writes that a solution did not hold, or that it was the right one because somebody undid it.
    fn came_back(&self, book: &Book, crash: &mut Crash, start: &Start) -> Result<()> {
        let old = self.2.get(crash.bad)?;
        let steps = self.steps(
            book,
            &crash.profile,
            &Point::of(&old),
            &Point::of(&start.event),
        )?;
        let still = |text: &String| steps.iter().any(|step| step.text == *text);
        let (kept, undone): (Vec<_>, Vec<_>) = crash.solution.iter().cloned().partition(still);
        if !undone.is_empty() && crash.confirmed {
            return Ok(());
        }
        let issue = start.issue.as_ref().expect("a bad run has one");
        let earlier = crash.file.clone().unwrap_or_default();
        let mut facts = issue.facts.clone();
        facts.extend(versions(&Point::of(&start.event)));
        facts.push(("Back since", day(start.event.started)));
        facts.push(("Earlier solution", earlier));
        let (word, parts) = if undone.is_empty() {
            facts.push(("Certainty", "the earlier solution did not hold".into()));
            ("Not solved", vec![("What did not hold", kept)])
        } else {
            facts.push((
                "Certainty",
                "confirmed, undoing it brought the crash back".into(),
            ));
            crash.confirmed = true;
            crash.solution.clone_from(&undone);
            let mut parts = vec![("What solved it", undone)];
            if !kept.is_empty() {
                parts.push(("What made no difference", kept));
            }
            ("Confirmed", parts)
        };
        let id = id_of(&[
            &crash.profile,
            &crash.key,
            "back",
            &start.event.id.to_string(),
        ]);
        self.write_solved(&id, &format!("{word}: {}", issue.title), &facts, &parts)
    }
    fn causes_of(&self, run: i64) -> Result<Vec<String>> {
        let causes = self.run_report(run)?.causes.into_iter();
        let causes = causes.filter(|cause| !cause.old).take(MOST_CAUSES);
        let name = |certainty| match certainty {
            Certainty::Proved => "Proved",
            Certainty::Strong => "Likely",
            Certainty::Hint => "Hint",
        };
        let text = causes.map(|cause| {
            let source = cause.source.map(|mod_| format!(" It is from {mod_}."));
            let source = source.unwrap_or_default();
            format!("{}: {}{source}", name(cause.certainty), cause.text)
        });
        Ok(text.collect())
    }

    /// Writes a file under a temporary name first, so that nothing sends a half one.
    fn write_solved(
        &self,
        id: &str,
        title: &str,
        facts: &[(&str, String)],
        parts: &[(&str, Vec<String>)],
    ) -> Result<()> {
        let line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut text = format!("# {}\n\n- ID: {id}\n", line(title));
        for (name, fact) in facts {
            let _ = writeln!(text, "- {name}: {}", line(fact));
        }
        let _ = writeln!(text, "- Atrium: {}", env!("CARGO_PKG_VERSION"));
        for (heading, lines) in parts {
            let _ = writeln!(text, "\n## {heading}\n");
            for one in lines.iter().take(5 * MOST) {
                let _ = writeln!(text, "- {}", line(one));
            }
            if lines.len() > 5 * MOST {
                let _ = writeln!(text, "- {} more", lines.len() - 5 * MOST);
            }
        }
        // Nobody can tell where a path with spaces in it ends, so the whole line goes.
        let without_paths = |line: &str| match has_path(line) {
            true => "- (Left out, because it names a folder of the PC.)\n".to_owned(),
            false => line.to_owned(),
        };
        let text = self.solved_cleaner(&[])?.clean(&text);
        let text: String = text.split_inclusive('\n').map(without_paths).collect();
        let file = format!("{} {id}.md", day(now()));
        handover::write(&self.solved_folder().join(file), text.as_bytes())?;
        let text = format!("Wrote a file about a solved problem: {id}");
        logs::write(Level::Info, Source::Atrium, text);
        Ok(())
    }
}

/// Runs have their own way here. The others say that Atrium or a tool has to work again.
fn counts(key: &str) -> bool {
    // Nobody found out anything new about mods that somebody said do not work together.
    let not = ["LAST_RUN:", "OUTDATED_OUTPUT:", "Recovery", CLASH];
    !not.iter().any(|start| key.starts_with(start))
}
fn verdict(event: &Event) -> Option<&str> {
    let detail = |name: &str| event.details.get(name).and_then(Value::as_str);
    detail("said").or(detail("verdict"))
}
fn certainty(steps: usize) -> &'static str {
    match steps {
        1 => "likely, only this changed",
        _ => "unconfirmed, several things changed",
    }
}
fn versions(point: &Point) -> [(&'static str, String); 2] {
    let known = |version: &Option<String>| version.clone().unwrap_or_else(|| "unknown".into());
    [
        ("Skyrim", known(&point.skyrim)),
        ("SKSE", known(&point.skse)),
    ]
}
fn only_off(steps: &[Step]) -> Option<(&'static str, Vec<String>)> {
    let text = "Something was only turned off or taken away. Nothing was repaired.";
    let all = steps.iter().all(|step| step.off);
    all.then(|| ("Note", vec![text.to_owned()]))
}

/// What went wrong in a run, and where.
fn issue(event: &Event, how: &str, findings: &[Finding]) -> Issue {
    let of = |kind: &str| findings.iter().find(|finding| finding.kind == kind);
    let text = |data: &Value, name: &str| data[name].as_str().map(str::to_owned);
    let place = |data: &Value| {
        let module = text(data, "module")?;
        let offset = data["offset"].as_u64();
        let offset = offset.map(|offset| format!("+{offset:07X}"));
        Some((module, offset.unwrap_or_default()))
    };
    let what = match how {
        "hung" => "Skyrim stopped responding",
        "notStarted" => "Skyrim did not start",
        _ => "Skyrim crashed",
    };
    let code = event.details.get("code").and_then(Value::as_u64);
    let code = code.map(|code| format!("0x{code:08X}"));

    let (mut key, mut at, mut error) = (None, None, None);
    if let Some(crash) = of("crash") {
        let exception = &crash.data["exception"];
        key = text(&crash.data, "related").or(crash.key.clone());
        at = place(exception);
        error = text(exception, "name");
    } else if let Some(freeze) = of("freeze") {
        at = place(&freeze.data);
    } else if let Some(report) = of("windows") {
        at = place(&report.data);
    }
    let reason = of("skse").filter(|_| at.is_none());
    let module = at.as_ref().map(|(module, _)| module.to_lowercase());
    let other = reason.and_then(|reason| reason.key.clone());
    let key = key.or(module).or(other).or(code.clone());
    let title = match (&at, reason) {
        (Some((module, _)), _) => format!("{what} in {module}"),
        (None, Some(reason)) => match text(&reason.data, "file") {
            Some(file) => format!("{what}, SKSE did not load {file}"),
            None => format!("{what} because of SKSE"),
        },
        _ => what.to_owned(),
    };
    let mut facts = vec![("Kind", "crash".to_owned())];
    let mut fact = |name, value: Option<String>| facts.extend(value.map(|value| (name, value)));
    fact("Place", at.map(|(module, offset)| module + &offset));
    fact("Error", error);
    fact("Exit code", code);
    fact(
        "SKSE says",
        reason.and_then(|reason| text(&reason.data, "reason")),
    );
    Issue {
        key: format!("{how} {}", key.unwrap_or_default()),
        title,
        facts,
    }
}

/// What a change of a profile is in words. `made` are the mods that a tool filled.
fn profile_steps(
    since: &Difference,
    made: &HashSet<String>,
    pages: &BTreeMap<String, u32>,
    steps: &mut Vec<Step>,
) {
    let named = |label: &String| match pages.get(label) {
        Some(page) => format!("{label} (Nexus Mods {page})"),
        None => label.clone(),
    };
    let mut add = |off: bool, text: String| {
        steps.push(Step {
            text,
            off,
            ..Step::default()
        });
    };
    let mods = &since.mods;
    for (what, off, labels) in [
        ("Added", false, &mods.added),
        ("Turned on", false, &mods.on),
        ("Removed", true, &mods.removed),
        ("Turned off", true, &mods.off),
    ] {
        for label in labels.iter().filter(|label| off || !made.contains(*label)) {
            add(off, format!("{what}: {}", named(label)));
        }
    }
    for updated in &since.updated {
        let label = format!("{} {}", updated.name, updated.to);
        if made.contains(&label) {
            continue;
        }
        let label = named(&label);
        add(
            false,
            match updated.from == updated.to {
                true => format!("Installed again: {label}"),
                false => format!("Another version: {label} instead of {}", updated.from),
            },
        );
    }
    if !mods.moved.is_empty() {
        add(
            false,
            format!("Moved in the list of mods: {}", many(&mods.moved)),
        );
    }
    for (first, then) in &since.rules_added {
        add(false, format!("New rule: {first} before {then}"));
    }
    for (first, then) in &since.rules_removed {
        add(false, format!("Removed the rule: {first} before {then}"));
    }
    for winner in &since.winners {
        let by_order = "the order of the mods".to_owned();
        let name = |winner: &Option<String>| winner.as_ref().unwrap_or(&by_order).clone();
        let (from, to) = (name(&winner.from), name(&winner.to));
        add(
            false,
            format!("Winner of {}: {to} instead of {from}", winner.path),
        );
    }
    for (label, path) in &since.hidden {
        add(true, format!("Left out: {path} of {label}"));
    }
    for (label, path) in &since.shown {
        add(false, format!("No longer left out: {path} of {label}"));
    }
    // Plugins come and go with their mods.
    let plugins = &since.plugins;
    for name in &plugins.on {
        add(false, format!("Turned on the plugin {name}"));
    }
    for name in &plugins.off {
        add(true, format!("Turned off the plugin {name}"));
    }
    if !plugins.moved.is_empty() {
        add(
            false,
            format!("Moved in the load order: {}", many(&plugins.moved)),
        );
    }
}
