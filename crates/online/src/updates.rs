use crate::{
    api::{now, Api, Files, ModFile},
    Failure, Result,
};
use atrium_storage::nexus::{from_name, same_download, NewerFile, Outcome, Source};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Mutex, PoisonError,
    },
    thread,
};

const DAY: i64 = 24 * 60 * 60;
/// The longest list of changed mods covers a month. A day less leaves room for a clock that is
/// off and for lists that Nexus Mods made a while ago.
const LONGEST: i64 = 27 * DAY;
/// Other errors stop a check at once. An odd answer can be about a single mod, but this many
/// mean that Nexus Mods has a problem.
const ODD_ANSWERS: usize = 3;
/// How many updates to keep besides the newest one, and how much of what is said about each.
const MOST_BEFORE: usize = 10;
const MOST_ABOUT: usize = 2000;

/// Looks for newer files. One request finds out which mods changed since the last look, and only
/// those and the ones that are new to Atrium need another one each. Answers with the versions it
/// could look at, and the reason if it could not look at all of them.
pub fn check_updates(
    api: &Api,
    sources: Vec<Source>,
    stop: &AtomicBool,
    progress: impl Fn(u64, u64) + Sync,
) -> (Vec<Source>, Option<Failure>) {
    let now = now();
    let mut mods: BTreeMap<u32, Vec<Source>> = BTreeMap::new();
    for source in sources {
        mods.entry(source.mod_id).or_default().push(source);
    }
    let changed = match changed(api, &mods, now) {
        Ok(changed) => changed,
        Err(failure) => return (Vec::new(), Some(failure)),
    };
    let mut done = Vec::new();
    let mut open = Vec::new();
    for (mod_id, mut sources) in mods {
        let known = last_look(&sources, now)
            .is_some_and(|at| changed.get(&mod_id).is_none_or(|&update| update < at - DAY));
        if known {
            for source in &mut sources {
                source.checked = Some(now);
            }
            done.append(&mut sources);
        } else {
            open.push((mod_id, sources));
        }
    }

    let next = AtomicUsize::new(0);
    let finished = AtomicUsize::new(0);
    let results = Mutex::new((done, None, 0));
    let work = || {
        while !stop.load(Ordering::Relaxed) {
            let Some((mod_id, sources)) = open.get(next.fetch_add(1, Ordering::Relaxed)) else {
                return;
            };
            let files = api.files(*mod_id);
            let mut results = results.lock().unwrap_or_else(PoisonError::into_inner);
            let (done, failure, odd) = &mut *results;
            match files {
                Ok(files) => {
                    done.extend(sources.iter().map(|source| look(source, &files, now)));
                }
                Err(error) if error.code == "NOT_FOUND" => {
                    done.extend(sources.iter().map(|source| Source {
                        checked: Some(now),
                        outcome: Some(Outcome::Unknown),
                        ..source.clone()
                    }));
                }
                Err(error) => {
                    *odd += 1;
                    let passes = matches!(error.code, "UNEXPECTED_ANSWER" | "SERVER_DOWN");
                    let give_up = !passes || *odd == ODD_ANSWERS;
                    failure.get_or_insert(error);
                    if give_up {
                        next.store(open.len(), Ordering::Relaxed);
                    }
                }
            }
            let finished = finished.fetch_add(1, Ordering::Relaxed) + 1;
            progress(finished as u64, open.len() as u64);
        }
    };
    thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(work);
        }
    });
    let (done, failure, _) = results.into_inner().unwrap_or_else(PoisonError::into_inner);
    (done, failure)
}

/// When all versions of a mod were last looked at, unless that is too long ago to go on from.
fn last_look(sources: &[Source], now: i64) -> Option<i64> {
    let looks = sources.iter().map(|source| match source.outcome {
        // An older Atrium did not keep what the files are for.
        None | Some(Outcome::Newer { about: None, .. }) => None,
        _ => source.checked,
    });
    let oldest = looks.min().flatten()?;
    (now - LONGEST..=now).contains(&oldest).then_some(oldest)
}

/// Which mods got a new file lately, and when.
fn changed(api: &Api, mods: &BTreeMap<u32, Vec<Source>>, now: i64) -> Result<HashMap<u32, i64>> {
    let looks = mods.values().filter_map(|sources| last_look(sources, now));
    let Some(oldest) = looks.min() else {
        return Ok(HashMap::new());
    };
    let period = if now - oldest < 6 * DAY { "1w" } else { "1m" };
    Ok(api
        .changed(period)?
        .into_iter()
        .map(|changed| (changed.mod_id, changed.latest_file_update))
        .collect())
}

fn look(source: &Source, files: &Files, now: i64) -> Source {
    let file_id = source.file_id.or_else(|| {
        let name = source.filename.as_deref()?;
        identify(name, files)
    });
    Source {
        file_id,
        checked: Some(now),
        outcome: Some(file_id.map_or(Outcome::Unknown, |id| outcome(id, files))),
        ..source.clone()
    }
}

/// The ID in there, if all of them are the same.
fn only(ids: impl Iterator<Item = u32>) -> Option<u32> {
    let mut ids = ids.filter(|&id| id > 0);
    let id = ids.next()?;
    ids.all(|other| other == id).then_some(id)
}

/// Finds the file that an archive was, by its name or by the upload time in its name.
fn identify(name: &str, files: &Files) -> Option<u32> {
    let named = files
        .files
        .iter()
        .filter(|file| same_download(&file.file_name, name))
        .map(|file| file.file_id);
    let replaced = files.file_updates.iter().flat_map(|update| {
        let old = (&update.old_file_name, update.old_file_id);
        let new = (&update.new_file_name, update.new_file_id);
        [old, new]
            .into_iter()
            .filter(|(other, _)| same_download(other, name))
            .map(|(_, id)| id)
    });
    only(named.chain(replaced)).or_else(|| {
        let uploaded = from_name(name)?.uploaded?;
        // The newer kind of name leaves the seconds out.
        let precision = if uploaded % 60 == 0 { 60 } else { 1 };
        let at_that_time = files
            .files
            .iter()
            .filter(|file| (uploaded..uploaded + precision).contains(&file.uploaded_timestamp));
        only(at_that_time.map(|file| file.file_id))
    })
}

/// Follows the updates that the author linked. Another file of the same page is no update, unless
/// it clearly took the place of one that is gone.
fn outcome(id: u32, files: &Files) -> Outcome {
    let listed: HashMap<u32, &ModFile> = files.files.iter().map(|f| (f.file_id, f)).collect();
    let mut updates: HashMap<u32, Vec<u32>> = HashMap::new();
    for update in &files.file_updates {
        updates
            .entry(update.old_file_id)
            .or_default()
            .push(update.new_file_id);
    }
    let mut seen = HashSet::from([id]);
    let mut chain = vec![id];
    let mut at = 0;
    while let Some(&id) = chain.get(at) {
        for &next in updates.get(&id).into_iter().flatten() {
            if seen.insert(next) {
                chain.push(next);
            }
        }
        at += 1;
    }
    let installed = listed.get(&id).copied();
    // An author can link files in a circle, where each one would be an update of the other.
    let since = installed.map_or(0, |file| file.uploaded_timestamp);
    let mut later: Vec<_> = chain[1..]
        .iter()
        .filter_map(|id| listed.get(id).copied())
        .filter(|file| file.uploaded_timestamp >= since && !matches!(file.category_id, 6 | 7))
        .collect();
    later.sort_by_key(|file| std::cmp::Reverse((file.uploaded_timestamp, file.file_id)));
    let newest = |offered: bool| {
        let mut later = later.iter().copied();
        later.find(|file| file.is_offered() == offered)
    };
    let is_offered = installed.is_some_and(ModFile::is_offered);
    let found = newest(true).or_else(|| {
        if is_offered {
            return None;
        }
        // An old version that can still be downloaded is newer than one that is older still.
        newest(false).or_else(|| takes_the_place(installed?, files))
    });
    match found {
        Some(file) => {
            let others = later.iter().filter(|other| other.file_id != file.file_id);
            let NewerFile {
                file_id,
                name,
                version,
                uploaded,
                about,
            } = newer(file);
            Outcome::Newer {
                file_id,
                name,
                version,
                uploaded,
                about,
                before: others.take(MOST_BEFORE).map(|file| newer(file)).collect(),
            }
        }
        None if is_offered => Outcome::Current,
        None => Outcome::Withdrawn,
    }
}

fn newer(file: &ModFile) -> NewerFile {
    let about = file.description.as_deref().unwrap_or_default();
    NewerFile {
        file_id: file.file_id,
        name: file.name.clone(),
        version: file.version.clone(),
        uploaded: file.uploaded_timestamp,
        about: Some(about.chars().take(MOST_ABOUT).collect()),
    }
}

/// The only file on offer with the name of an old one, apart from the version in that name.
fn takes_the_place<'a>(old: &ModFile, files: &'a Files) -> Option<&'a ModFile> {
    let plain = |file: &ModFile| {
        let name = file.name.to_lowercase();
        let version = file.version.to_lowercase();
        let name = if version.is_empty() {
            name
        } else {
            name.replace(&version, "")
        };
        name.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let name = plain(old);
    let mut same = files
        .files
        .iter()
        .filter(|file| file.is_offered() && plain(file) == name);
    let only = same.next()?;
    (same.next().is_none() && only.uploaded_timestamp > old.uploaded_timestamp).then_some(only)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::FileUpdate;

    fn file(id: u32, category_id: u32, name: &str, version: &str) -> ModFile {
        ModFile {
            file_id: id,
            category_id,
            name: name.into(),
            version: version.into(),
            file_name: format!("{name}-{id}.zip"),
            uploaded_timestamp: 1_600_000_000 + i64::from(id),
            ..ModFile::default()
        }
    }
    fn update(old: u32, new: u32) -> FileUpdate {
        FileUpdate {
            old_file_id: old,
            new_file_id: new,
            old_file_name: format!("old-{old}.zip"),
            new_file_name: format!("new-{new}.zip"),
        }
    }
    fn found(
        id: u32,
        files: &[ModFile],
        updates: &[(u32, u32)],
    ) -> std::result::Result<u32, Outcome> {
        let files = Files {
            files: files.to_vec(),
            file_updates: updates.iter().map(|&(old, new)| update(old, new)).collect(),
        };
        match outcome(id, &files) {
            Outcome::Newer { file_id, .. } => Ok(file_id),
            other => Err(other),
        }
    }

    #[test]
    fn follows_the_links_between_files() {
        let files = [
            file(1, 4, "Pines", "1"),
            file(2, 6, "Pines", "2"),
            file(3, 1, "Pines", "3"),
            file(4, 3, "Pines - Snow", "3"),
        ];
        assert_eq!(found(1, &files, &[(1, 2), (2, 3)]), Ok(3));
        assert_eq!(found(3, &files, &[(1, 2), (2, 3)]), Err(Outcome::Current));
        // Another file of the page is no update, however new it is.
        assert_eq!(found(3, &files, &[]), Err(Outcome::Current));
        assert_eq!(found(2, &files[1..], &[(2, 9)]), Ok(3));
        // Files that nobody lists any more can still be part of a chain.
        assert_eq!(found(9, &files, &[(9, 8), (8, 3)]), Ok(3));
        assert_eq!(found(9, &files, &[]), Err(Outcome::Withdrawn));
        assert_eq!(found(9, &[], &[]), Err(Outcome::Withdrawn));
        // Circles end, and never lead back to something older.
        assert_eq!(
            found(3, &files, &[(3, 1), (1, 3), (3, 3)]),
            Err(Outcome::Current)
        );
        assert_eq!(found(1, &files, &[(3, 1), (1, 3)]), Ok(3));
    }

    #[test]
    fn the_updates_in_between_are_kept_with_what_the_author_says() {
        let about = |file: ModFile, text: &str| ModFile {
            description: Some(text.repeat(MOST_ABOUT)),
            ..file
        };
        let files = Files {
            files: vec![
                file(1, 4, "Pines", "1"),
                about(file(2, 4, "Pines", "2"), "ä"),
                file(3, 7, "Pines", "2.5"),
                file(4, 1, "Pines", "3"),
            ],
            file_updates: vec![update(1, 2), update(2, 3), update(3, 4)],
        };
        let Outcome::Newer {
            version,
            about,
            before,
            ..
        } = outcome(1, &files)
        else {
            panic!("nothing newer");
        };
        assert_eq!((&*version, about.as_deref()), ("3", Some("")));
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].version, "2");
        assert_eq!(before[0].about, Some("ä".repeat(MOST_ABOUT)));
    }

    #[test]
    fn old_files_without_a_link_need_a_clear_successor() {
        let old = file(1, 4, "Pines 1.0", "1.0");
        let new = file(5, 1, "Pines 1.1", "1.1");
        let other = file(6, 3, "Pines Snow 1.1", "1.1");
        assert_eq!(
            found(1, &[old.clone(), new.clone(), other.clone()], &[]),
            Ok(5)
        );
        assert_eq!(
            found(1, &[old.clone(), other], &[]),
            Err(Outcome::Withdrawn)
        );
        let twin = file(7, 5, "Pines", "1.1");
        assert_eq!(
            found(1, &[old.clone(), new, twin], &[]),
            Err(Outcome::Withdrawn)
        );
        // The next old version is still newer than this one.
        let next = file(2, 4, "Pines 1.0b", "1.0b");
        assert_eq!(found(1, &[old, next], &[(1, 2)]), Ok(2));
    }

    #[test]
    fn archives_are_known_by_name_or_upload_time() {
        let mut files = Files {
            files: vec![file(1, 1, "Pines", "1"), file(70, 1, "Oaks", "1")],
            file_updates: vec![update(3, 1)],
        };
        for (name, id) in [
            ("pines-1 (2).zip", Some(1)),
            ("old-3.zip", Some(3)),
            ("Any name-48213-1-1600000070.7z", Some(70)),
            // 2020-09-13T12:27Z covers the 60 seconds up to 1600000079.
            ("Any name 48213 1 2020-09-13T12-27Z abc.7z", Some(70)),
            ("Any name-48213-1-1600000071.7z", None),
            ("Pines.zip", None),
        ] {
            assert_eq!(identify(name, &files), id, "{name}");
        }
        files.files.push(file(1, 1, "Pines", "1"));
        files.files[2].file_id = 9;
        assert_eq!(identify("pines-1.zip", &files), None);
    }

    #[test]
    fn long_chains_stay_quick() {
        let files: Vec<_> = (1..=100_000).map(|id| file(id, 1, "Pines", "1")).collect();
        let updates: Vec<_> = (1..100_000).map(|id| (id, id + 1)).collect();
        assert_eq!(found(1, &files, &updates), Ok(100_000));
    }
}
