//! What the mods of a profile say about the options of an installer.
//!
//! - A plugin lists the files that it needs. An option whose plugins need a mod of the profile was
//!   made for it, so it starts out on. If only one option can be on, a recommended one goes first.
//! - The installer can ask for the file of another mod itself. That gives the reason to show.
//! - The name of an option can contain the name of a mod. A name can also mean something else, so
//!   it only decides where the installer would otherwise start with the first option.
//!
//! Whatever most options have in common, or the name of the installer says, is about the mod as a
//! whole. It says nothing about a single option.
use super::{
    config::{Condition, Item},
    Installer, OptionKind, MOST_COPIES,
};
use crate::{
    path_key::fold,
    plugins,
    preview::{at_top, data_path, PLUGINS},
    unpack::{self, Zip},
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    io::Read,
};

/// What Atrium reads of all plugins in a ZIP together. Each needs only its first record.
const LARGEST_HEADERS: u64 = 16 << 20;
/// A mod whose name has nothing but these could be any.
const COMMON: [&str; 58] = [
    "a", "addon", "ae", "aio", "all", "and", "armor", "armors", "base", "body", "core", "default",
    "enb", "esl", "esm", "esp", "file", "files", "fix", "fixes", "for", "full", "hair", "hd", "le",
    "lite", "main", "mcm", "merged", "mesh", "meshes", "mod", "mods", "new", "npc", "npcs", "of",
    "optional", "output", "patch", "patches", "plugin", "plugins", "script", "scripts", "se",
    "skse", "skyrim", "sse", "standard", "texture", "textures", "the", "update", "vanilla", "vr",
    "weapon", "weapons",
];
/// “No Campfire” is not for those who have it.
const NOT: [&str; 7] = ["dont", "no", "non", "none", "not", "skip", "without"];

/// How well an option goes with the profile, from worst to best.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Fit {
    Lacking,
    #[default]
    Unknown,
    Hinted,
    /// Its plugins need this many mods of the profile.
    Made(usize),
}

#[derive(Debug, Default)]
pub(super) struct Advice {
    pub fits: BTreeSet<String>,
    pub lacks: BTreeSet<String>,
    pub fit: Fit,
}

/// A plugin of the profile, or a file that the installer asks about.
pub(super) struct Has {
    pub on: bool,
    /// The mod that it comes from. None if it says nothing about the options.
    pub from: Option<String>,
}
/// By key.
pub(super) type Profile = HashMap<String, Has>;
/// The name of each plugin by its key.
type Needs = BTreeMap<String, String>;

impl Installer {
    pub(super) fn advise(&mut self, zip: &mut Zip, profile: &Profile, mods: &Names<'_>) {
        let mut needs = self.needs(zip).into_iter();
        let mut advice = Vec::new();
        for group in self.config.steps.iter().flat_map(|step| &step.groups) {
            let mut named: Vec<_> = group.options.iter().map(|o| mods.option(&o.name)).collect();
            // If one of them has to be chosen, the name of a mod that all have does not help.
            if let (true, [first, others @ ..]) = (group.kind.is_single(), &named[..]) {
                let mut common = first.clone();
                common.retain(|name| others.iter().all(|other| other.contains(name)));
                if !others.is_empty() {
                    named
                        .iter_mut()
                        .for_each(|names| *names = &*names - &common);
                }
            }
            for (option, named) in group.options.iter().zip(named) {
                let mut fits: BTreeSet<_> = named.into_iter().map(str::to_owned).collect();
                let mut lacks = BTreeSet::new();
                let from = |key: &str| profile.get(key).and_then(|has| has.from.clone());

                let usual = option.kinds.last().map(|(_, kind)| *kind);
                let better = option.kinds.iter().filter(|(_, kind)| {
                    let usual = usual.filter(|usual| *usual > OptionKind::Recommended);
                    usual.is_some_and(|usual| *kind < usual)
                });
                let asked: Vec<_> = better.map(|(condition, _)| self.asked(condition)).collect();
                if asked.iter().any(Asked::holds) {
                    let on = asked
                        .iter()
                        .filter(|asked| asked.holds())
                        .flat_map(|a| &a.on);
                    fits.extend(on.filter_map(|name| from(&data_path(name)?.1)));
                } else {
                    let off = asked.iter().flat_map(|asked| &asked.off);
                    lacks.extend(off.map(|name| (*name).to_owned()));
                }

                let mut made = BTreeSet::new();
                for (key, name) in needs.next().unwrap_or_default() {
                    match profile.get(&key) {
                        Some(has) if has.on => made.extend(from(&key)),
                        // Atrium turns on what an enabled plugin needs, but this one is off.
                        Some(_) => (),
                        None => _ = lacks.insert(name),
                    }
                }
                fits.extend(made.iter().cloned());
                let fit = match (lacks.is_empty(), made.len(), fits.is_empty()) {
                    (false, ..) => Fit::Lacking,
                    (_, 0, true) => Fit::Unknown,
                    (_, 0, false) => Fit::Hinted,
                    (_, mods, _) => Fit::Made(mods),
                };
                advice.push(Advice { fits, lacks, fit });
            }
        }
        let groups = self.config.steps.iter_mut().flat_map(|s| &mut s.groups);
        let options = groups.flat_map(|group| &mut group.options);
        for (option, advice) in options.zip(advice) {
            option.advice = advice;
        }
    }

    /// The plugins of other mods that each option needs, for all options in order.
    fn needs(&self, zip: &mut Zip) -> Vec<Needs> {
        let file_name = |key: &str| key.rsplit('/').next().unwrap_or_default().to_owned();
        let own = self.entries.iter().map(|entry| file_name(&entry.key));
        let own: HashSet<_> = own.filter(|name| at_top(name, &PLUGINS)).collect();
        // Many installers only set a flag and copy the files at the end.
        let mut by_flag: HashMap<_, Vec<&Item>> = HashMap::new();
        for (condition, items) in &self.config.extra {
            if let [flag] = condition.flags()[..] {
                by_flag.entry(flag).or_default().extend(items);
            }
        }

        let mut known: HashMap<usize, Vec<(String, String)>> = HashMap::new();
        let mut bytes = LARGEST_HEADERS;
        let mut copies = 0;
        // None if there is no plugin.
        let mut read = |items: &mut dyn Iterator<Item = &Item>| {
            let mut needs = None;
            for item in items {
                let mut count = || {
                    copies += 1;
                    (copies <= MOST_COPIES).then_some(()).ok_or(unpack::limit())
                };
                let looked = count().and_then(|()| {
                    self.copies(item, &mut |at, path| {
                        count()?;
                        let is_plugin = |(_, key): (_, String)| at_top(&key, &PLUGINS);
                        if !data_path(path).is_some_and(is_plugin) {
                            return Ok(());
                        }
                        let masters = known.entry(at).or_insert_with(|| {
                            let Ok(file) = zip.start(&self.entries[at]) else {
                                return Vec::new();
                            };
                            let mut file = file.take(bytes);
                            let masters = plugins::masters(&mut file);
                            bytes = file.limit();
                            masters.unwrap_or_default()
                        });
                        let others = masters.iter().filter(|(_, key)| !own.contains(key));
                        let others = others.map(|(name, key)| (key.clone(), name.clone()));
                        needs.get_or_insert_with(Needs::new).extend(others);
                        Ok(())
                    })
                });
                if looked.is_err() {
                    break;
                }
            }
            needs
        };

        let always = read(&mut self.config.required.iter()).unwrap_or_default();
        let groups = self.config.steps.iter().flat_map(|step| &step.groups);
        let options = groups.flat_map(|group| &group.options).map(|option| {
            let flags = option.flags.iter();
            let flags = flags.filter_map(|(name, value)| by_flag.get(&(&**name, &**value)));
            read(&mut option.files.iter().chain(flags.flatten().copied()))
        });
        let options: Vec<_> = options.collect();
        // Too much to look through. Half of the answer could suggest the wrong option.
        if copies > MOST_COPIES || bytes == 0 {
            return Vec::new();
        }
        let mut count: HashMap<String, usize> = HashMap::new();
        for key in options.iter().flatten().flat_map(Needs::keys) {
            *count.entry(key.clone()).or_default() += 1;
        }
        let all = options.iter().flatten().count();
        let general = |key: &String| {
            let count = count[key];
            always.contains_key(key) || (count > 1 && 2 * count > all)
        };
        let options = options.into_iter().map(|needs| {
            let mut needs = needs.unwrap_or_default();
            needs.retain(|key, _| !general(key));
            needs
        });
        options.collect()
    }

    fn asked<'a>(&self, condition: &'a Condition) -> Asked<'a> {
        let mut parts: Vec<_> = match condition {
            Condition::File(name, Some(true)) => {
                let on = self.files.get(name) == Some(&true);
                let (on, off) = [name.as_str()].into_iter().partition(|_| on);
                return Asked { on, off };
            }
            Condition::All(parts) | Condition::Any(parts) => {
                parts.iter().map(|part| self.asked(part)).collect()
            }
            _ => Vec::new(),
        };
        if matches!(condition, Condition::Any(_)) && parts.iter().any(Asked::holds) {
            parts.retain(Asked::holds);
        }
        let mut asked = Asked::default();
        for part in parts {
            asked.on.extend(part.on);
            asked.off.extend(part.off);
        }
        asked
    }
}

/// The files that a condition wants to be on: the ones that are, and the ones that are not.
#[derive(Default)]
struct Asked<'a> {
    on: Vec<&'a str>,
    off: Vec<&'a str>,
}
impl Asked<'_> {
    fn holds(&self) -> bool {
        self.off.is_empty() && !self.on.is_empty()
    }
}

/// The names of mods in the ways that others write them.
pub(super) struct Names<'a> {
    /// In lower case and without spaces, so that “Soul Gems” and “Soulgems” are the same.
    titles: HashMap<String, Vec<&'a str>>,
    /// Short ones, which count only if they are written the same.
    short: HashMap<String, Vec<&'a str>>,
    longest: usize,
}

impl<'a> Names<'a> {
    pub(super) fn new(mods: impl Iterator<Item = &'a str>) -> Self {
        let mut names = Self {
            titles: HashMap::new(),
            short: HashMap::new(),
            longest: 0,
        };
        for name in mods {
            // “Campfire - Complete Camping System” is known as Campfire.
            let divided = name.replace(" -", "(").replace("- ", "(");
            let mut parts = divided
                .split([':', '(', ')', '[', ']', '–', '—'])
                .map(words);
            let Some(mut title) = parts.find(|part| !is_common(part)) else {
                continue;
            };
            without_edition(&mut title);
            for part in parts {
                let [word] = &part[..] else { continue };
                let capital = |c: char| c.is_uppercase() || c.is_numeric();
                let is_short_name = word.chars().count() > 2
                    && word.chars().all(capital)
                    && word.chars().any(char::is_uppercase)
                    && !COMMON.contains(&&*fold(word));
                if is_short_name {
                    names.short.entry(word.clone()).or_default().push(name);
                }
            }
            if title.len() > 3 {
                let initials = title.iter().filter_map(|word| word.chars().next());
                let initials = initials.flat_map(char::to_uppercase).collect();
                names.short.entry(initials).or_default().push(name);
            }
            let joined = title.concat();
            if joined.chars().count() > 3 {
                let joined = fold(&joined);
                names.longest = names.longest.max(joined.len());
                names.titles.entry(joined).or_default().push(name);
            } else {
                names.short.entry(joined).or_default().push(name);
            }
        }
        names
    }

    /// The mods that a text names.
    pub(super) fn find(&self, text: &str) -> BTreeSet<&'a str> {
        let words = words(text);
        let mut found = BTreeSet::new();
        for (at, first) in words.iter().enumerate() {
            found.extend(self.short.get(first).into_iter().flatten());
            let mut joined = String::new();
            for (more, word) in words[at..].iter().enumerate() {
                joined.push_str(&fold(word));
                if joined.len() > self.longest {
                    break;
                }
                // “Full experience” does not mean the mod Experience.
                let capital = |text: &str| {
                    let mut letters = text.chars().filter(|c| c.is_alphanumeric());
                    letters.next().is_some_and(char::is_uppercase)
                };
                let names = self.titles.get(&joined).into_iter().flatten();
                found.extend(names.filter(|name| more > 0 || capital(word) || !capital(name)));
            }
        }
        found
    }

    /// The mods that an option is for, going by its name.
    fn option(&self, name: &str) -> BTreeSet<&'a str> {
        if words(name).iter().any(|word| NOT.contains(&&*fold(word))) {
            return BTreeSet::new();
        }
        self.find(name)
    }
}

fn words(text: &str) -> Vec<String> {
    let text = text.replace(['\'', '’'], "");
    let words = text.split(|c: char| !c.is_alphanumeric());
    words
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn is_number(word: &str) -> bool {
    word.trim_start_matches(['v', 'V'])
        .starts_with(|c: char| c.is_ascii_digit())
}

fn is_common(words: &[String]) -> bool {
    let common = |word: &String| is_number(word) || COMMON.contains(&&*fold(word));
    words.iter().all(common)
}

/// Leaves out the version and the edition of Skyrim at the end.
fn without_edition(words: &mut Vec<String>) {
    while let [_, .., last] = &words[..] {
        let last = &*fold(last);
        let edition = matches!(
            last,
            "se" | "sse" | "ae" | "le" | "vr" | "edition" | "special" | "anniversary"
        );
        if !is_number(last) && !edition {
            break;
        }
        words.pop();
    }
}
