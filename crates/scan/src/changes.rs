//! Finds out what is different between two listings of the same folder.
use crate::{
    key,
    list::{join, Entry, Listing, Numbers},
};
use std::collections::HashMap;

#[derive(Debug, PartialEq)]
pub struct Changes<'a> {
    /// Everything that is not the same, by path.
    pub list: Vec<Change<'a>>,
    pub unchanged: u64,
    /// Whether both listings have numbers and times of changes from the same drive. If not, only
    /// size and date could be compared, and a changed file that kept both counts as unchanged.
    pub certain: bool,
}

#[derive(Debug, PartialEq)]
pub struct Change<'a> {
    /// Spelled as in the later listing, if the file is in it.
    pub path: String,
    pub kind: Kind,
    pub before: Option<&'a Entry>,
    pub after: Option<&'a Entry>,
    /// Whether the file has to be read to know what is in it now.
    pub read: bool,
}

#[derive(Debug, PartialEq)]
pub enum Kind {
    Added,
    Removed,
    Changed(Differs),
    /// Probably the file that was at `from`, as it has the same number and size. Another file can
    /// be there now.
    Moved {
        from: String,
    },
    /// Only one of the listings has the file, and the other one has a gap or a link there. So
    /// nobody knows whether it was added or removed.
    Unknown,
}

/// What is not the same.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Differs {
    pub size: bool,
    pub written: bool,
    /// The time of the last change of any kind. Also set if the earlier listing does not know it.
    pub changed: bool,
    /// Another file is in the place of the earlier one.
    pub number: bool,
    pub link: bool,
}

/// Compares two listings of the same folder. The case of letters in a path makes no difference.
/// A program can still hide a change, for example by writing through a memory map.
pub fn changes<'a>(earlier: &'a Listing, later: &'a Listing) -> Changes<'a> {
    let certain = later.numbers != Numbers::None
        && (earlier.drive, earlier.numbers) == (later.drive, later.numbers)
        && earlier.change_times
        && later.change_times;
    let mut all = Changes {
        list: Vec::new(),
        unchanged: 0,
        certain,
    };
    // Files that have no counterpart with the same path yet. The old ones by path without case.
    let mut new = Vec::new();
    let mut gone: HashMap<String, Vec<(String, &Entry)>> = HashMap::new();
    let mut miss = |folder: &str, old: &'a Entry| {
        let path = join(folder, &old.name);
        gone.entry(key(&path)).or_default().push((path, old));
    };
    // Nearly all files are found here, so their paths are not even put together.
    for (folder, files) in &later.folders {
        let olds = earlier.folders.get(folder).into_iter().flatten();
        let mut olds: HashMap<&str, &Entry> = olds.map(|old| (&*old.name, old)).collect();
        for file in files {
            match olds.remove(&*file.name) {
                Some(old) => all.pair(old, file, || join(folder, &file.name)),
                None => new.push((join(folder, &file.name), file)),
            }
        }
        olds.into_values().for_each(|old| miss(folder, old));
    }
    for (folder, files) in &earlier.folders {
        if !later.folders.contains_key(folder) {
            files.iter().for_each(|old| miss(folder, old));
        }
    }
    // Some folders tell names apart by case. There, the file with the same number is the right one.
    for any_number in [false, true] {
        new.retain(|(path, file)| {
            let Some(olds) = gone.get_mut(&key(path)) else {
                return true;
            };
            let fits = |(_, old): &(_, &Entry)| any_number || old.number == file.number;
            let Some(at) = olds.iter().position(fits) else {
                return true;
            };
            all.pair(olds.swap_remove(at).1, file, || path.clone());
            false
        });
    }
    all.unmatched(new, gone.into_values().flatten().collect(), earlier, later);
    all.list.sort_by(|a, b| a.path.cmp(&b.path));
    all
}

impl<'a> Changes<'a> {
    /// Compares a file with the one that had the same path.
    fn pair(&mut self, old: &'a Entry, file: &'a Entry, path: impl FnOnce() -> String) {
        let differs = differs(old, file, self.certain);
        if differs == Differs::default() {
            self.unchanged += 1;
            return;
        }
        self.list.push(Change {
            path: path(),
            kind: Kind::Changed(differs),
            before: Some(old),
            after: Some(file),
            read: !file.link,
        });
    }

    /// The other files are in another place now, or in one of the listings only.
    fn unmatched(
        &mut self,
        new: Vec<(String, &'a Entry)>,
        mut gone: Vec<(String, &'a Entry)>,
        earlier: &Listing,
        later: &Listing,
    ) {
        let (unseen_before, unseen_now) = (earlier.unseen(), later.unseen());
        // The map had no fixed order. Backwards, because the last ones are taken first below.
        gone.sort_by(|a, b| b.0.cmp(&a.0));
        for (path, old) in gone {
            let unseen = unseen_now.covers(&path);
            self.list.push(Change {
                path,
                kind: if unseen { Kind::Unknown } else { Kind::Removed },
                before: Some(old),
                after: None,
                read: false,
            });
        }
        // Earlier files that are gone or were replaced can be somewhere else.
        let mut left: HashMap<_, Vec<usize>> = HashMap::new();
        for (at, change) in self.list.iter().enumerate() {
            let stayed = matches!(change.kind, Kind::Changed(differs) if !differs.number);
            let old = change.before.filter(|old| old.number.is_some());
            if let Some(old) = old.filter(|_| self.certain && !stayed) {
                let places = left.entry((old.number, old.size, old.link)).or_default();
                places.push(at);
            }
        }
        for (path, file) in new {
            let places = left.get_mut(&(file.number, file.size, file.link));
            let Some(at) = places.and_then(Vec::pop) else {
                let unseen = unseen_before.covers(&path);
                self.list.push(Change {
                    path,
                    kind: if unseen { Kind::Unknown } else { Kind::Added },
                    before: None,
                    after: Some(file),
                    read: !file.link,
                });
                continue;
            };
            let old = &mut self.list[at];
            let same = |before| differs(before, file, true) == Differs::default();
            let moved = Change {
                path,
                kind: Kind::Moved {
                    from: old.path.clone(),
                },
                before: old.before,
                after: Some(file),
                read: !file.link && !old.before.is_some_and(same),
            };
            if old.after.is_none() {
                *old = moved;
            } else {
                self.list.push(moved);
            }
        }
    }
}

fn differs(old: &Entry, file: &Entry, certain: bool) -> Differs {
    Differs {
        size: old.size != file.size,
        written: old.written != file.written,
        changed: certain && (old.changed.is_none() || old.changed != file.changed),
        number: certain && old.number != file.number,
        link: old.link != file.link,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::{NonZeroI64, NonZeroU128};

    /// Files as path, size, date, time of the last change and number. Zero means unknown.
    fn listing(files: &[(&str, u64, i64, i64, u128)]) -> Listing {
        let mut listing = Listing {
            drive: 1,
            numbers: Numbers::Bits64,
            change_times: true,
            ..Listing::default()
        };
        for (path, size, written, changed, number) in files {
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            listing
                .folders
                .entry(folder.into())
                .or_default()
                .push(Entry {
                    name: name.into(),
                    size: *size,
                    written: *written,
                    changed: NonZeroI64::new(*changed),
                    number: NonZeroU128::new(*number),
                    link: false,
                });
        }
        listing
    }

    /// What happened to each path, and whether it has to be read.
    fn story(earlier: &Listing, later: &Listing) -> Vec<(String, String, bool)> {
        let all = changes(earlier, later).list.into_iter();
        let kind = |kind| match kind {
            Kind::Moved { from } => format!("from {from}"),
            Kind::Changed(differs) => {
                let Differs {
                    size,
                    written,
                    changed,
                    number,
                    link,
                } = differs;
                let all = [
                    (size, "size"),
                    (written, "written"),
                    (changed, "changed"),
                    (number, "number"),
                    (link, "link"),
                ];
                all.into_iter()
                    .filter(|(set, _)| *set)
                    .map(|(_, name)| name)
                    .collect::<Vec<_>>()
                    .join(" ")
            }
            other => format!("{other:?}"),
        };
        all.map(|change| (change.path, kind(change.kind), change.read))
            .collect()
    }
    fn told(path: &str, kind: &str, read: bool) -> (String, String, bool) {
        (path.into(), kind.into(), read)
    }

    #[test]
    fn every_kind_of_change_is_told_apart() {
        let earlier = listing(&[
            ("same", 1, 1, 1, 1),
            ("Data/size", 1, 1, 1, 2),
            ("Data/date", 1, 1, 1, 3),
            ("Data/time", 1, 1, 1, 4),
            ("Data/fresh", 1, 1, 0, 5),
            ("Data/replaced", 1, 1, 1, 6),
            ("Data/removed", 1, 1, 1, 7),
            ("Data/old name", 1, 1, 1, 8),
            ("old/file", 1, 1, 1, 9),
            ("Data/no number", 1, 1, 1, 0),
        ]);
        let later = listing(&[
            ("SAME", 1, 1, 1, 1),
            ("Data/size", 2, 2, 2, 2),
            ("Data/date", 1, 2, 2, 3),
            ("Data/time", 1, 1, 2, 4),
            ("Data/fresh", 1, 1, 1, 5),
            ("DATA/Replaced", 1, 1, 1, 60),
            ("Data/new name", 1, 1, 2, 8),
            ("new/file", 1, 1, 1, 9),
            ("Data/backup", 1, 1, 1, 6),
            ("Data/added", 1, 1, 1, 70),
            // Numbers are used again, so another size means another file.
            ("Data/reused", 2, 1, 1, 7),
            ("Data/no number", 1, 1, 1, 0),
            ("Data/none either", 1, 1, 1, 0),
        ]);
        let expected = [
            told("DATA/Replaced", "number", true),
            told("Data/added", "Added", true),
            told("Data/backup", "from DATA/Replaced", false),
            told("Data/date", "written changed", true),
            told("Data/fresh", "changed", true),
            told("Data/new name", "from Data/old name", true),
            told("Data/none either", "Added", true),
            told("Data/removed", "Removed", false),
            told("Data/reused", "Added", true),
            told("Data/size", "size written changed", true),
            told("Data/time", "changed", true),
            told("new/file", "from old/file", false),
        ];
        assert_eq!(story(&earlier, &later), expected);
        let all = changes(&earlier, &later);
        assert_eq!((all.unchanged, all.certain), (2, true));
        assert!(all.list.iter().all(|change| {
            (change.before.is_none(), change.after.is_none())
                == (change.kind == Kind::Added, change.kind == Kind::Removed)
        }));
    }

    #[test]
    fn without_lasting_numbers_only_size_and_date_count() {
        let earlier = listing(&[("a", 1, 1, 1, 1), ("b", 1, 1, 1, 2), ("c", 1, 1, 1, 3)]);
        let later = listing(&[("a", 1, 1, 9, 9), ("b", 1, 2, 1, 2), ("d", 1, 1, 1, 3)]);
        let expected = [
            told("b", "written", true),
            told("c", "Removed", false),
            told("d", "Added", true),
        ];
        let weaken: [fn(&mut Listing); 4] = [
            |listing| listing.numbers = Numbers::None,
            |listing| listing.numbers = Numbers::Bits128,
            |listing| listing.change_times = false,
            |listing| listing.drive = 2,
        ];
        for weaken in weaken {
            let mut other = later.clone();
            weaken(&mut other);
            assert_eq!(story(&earlier, &other), expected);
            assert!(!changes(&earlier, &other).certain && !changes(&other, &earlier).certain);
        }
        let none = Listing::default();
        assert!(!changes(&none, &none).certain);
    }

    /// Windows can have such folders too, for example from WSL.
    #[test]
    fn names_that_differ_only_in_case_can_be_two_files() {
        let both = listing(&[("Data/a", 1, 1, 1, 1), ("Data/A", 1, 1, 1, 2)]);
        assert_eq!(story(&both, &both), []);
        let one = listing(&[("data/a", 1, 1, 1, 2)]);
        assert_eq!(story(&both, &one), [told("Data/a", "Removed", false)]);
        assert_eq!(story(&one, &both), [told("Data/a", "Added", true)]);
    }

    #[test]
    fn several_names_of_one_file_are_kept_apart() {
        let earlier = listing(&[("a", 1, 1, 1, 1), ("b", 1, 1, 1, 1), ("c", 1, 1, 1, 1)]);
        let later = listing(&[
            ("a", 1, 1, 1, 1),
            ("d", 1, 1, 1, 1),
            ("e", 1, 1, 1, 1),
            ("f", 1, 1, 1, 1),
        ]);
        let expected = [
            told("d", "from b", false),
            told("e", "from c", false),
            told("f", "Added", true),
        ];
        assert_eq!(story(&earlier, &later), expected);
    }
}
