//! The installer that many mods bring along. `fomod/ModuleConfig.xml` lists pages of options and
//! says which files each option copies to where. Atrium reads that one file and follows the rules
//! itself. It never runs anything from a mod.
//!
//! - After every choice, all pages are worked out again from the start. A choice counts for
//!   whatever comes after it, also on its own page. Options on a page that is not shown are off.
//! - A group that nobody touched has the options on that the mod recommends or its rules need.
//! - Of two files for the same place, the one with the higher priority counts, then the later one.
//! - Some conditions ask about plugins and other files. The answers come from a saved profile.
//! - The mods of that profile can add to what a group starts with, but never replace what the mod
//!   recommends.
mod config;
mod suggest;
#[cfg(test)]
mod tests;
mod xml;

use crate::{
    library,
    path_key::fold,
    preview::{at_top, data_path, PLUGINS},
    unpack::{self, Entry, Member, Zip},
    Failure, Inspect, Result, Store, Target,
};
use config::{Condition, Config, Item};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::Path,
};
use suggest::{Fit, Has, Names, Profile};

const UNREADABLE: Failure = Failure::new(
    "BAD_INSTALLER",
    "Atrium cannot read the installer of this mod. You can still import all of its files.",
);
const SCRIPT: Failure = Failure::new(
    "SCRIPTED_INSTALLER",
    "The installer of this mod is a script, which Atrium never runs. You can still import all of its files.",
);
const UNFIT: Failure = Failure::new(
    "INVALID_CHOICES",
    "These choices do not fit this installer. Go through its pages again.",
);
const NOTHING: Failure = Failure::new(
    "NOTHING_CHOSEN",
    "These choices install no files. Choose at least one option that does.",
);
const CHANGED: Failure = Failure::new(
    "CHANGED_ZIP",
    "This ZIP changed after you opened it. Choose it again.",
);
const NO_IMAGE: Failure = Failure::new("BAD_IMAGE", "Atrium cannot show this image.");

const LARGEST_CONFIG: u64 = 8 << 20;
const LARGEST_IMAGE: u64 = 16 << 20;
/// An installer can copy the same files to many places, but it must not keep Atrium busy forever.
const MOST_COPIES: usize = 4 * unpack::MAX_ENTRIES;

/// What the person set in one group. Every other group follows the installer.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub step: usize,
    pub group: usize,
    /// All options of the group that are on.
    pub options: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupKind {
    AtLeastOne,
    AtMostOne,
    ExactlyOne,
    All,
    Any,
}

/// From best to worst.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OptionKind {
    Required,
    Recommended,
    Optional,
    /// It works, but can make the game unstable with what else is installed.
    CouldBeUsable,
    NotUsable,
}

/// What to show, and what the choices so far come to.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wizard {
    pub name: String,
    pub image: Option<String>,
    /// What this mod asks for and the profile does not have. It can be imported anyway.
    pub unmet: Option<String>,
    pub pages: Vec<Page>,
    /// Whether an import would accept these choices.
    pub ready: bool,
    pub files: usize,
    pub bytes: u64,
    /// What the chosen options should copy but the ZIP does not have.
    pub missing: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Page {
    /// Its number for a `Choice`. Pages that do not apply are left out.
    pub step: usize,
    pub name: String,
    pub groups: Vec<PageGroup>,
}

#[derive(Debug, Serialize)]
pub struct PageGroup {
    pub name: String,
    pub kind: GroupKind,
    /// Whether as many options are on as this kind of group needs.
    pub complete: bool,
    pub options: Vec<PageOption>,
}

#[derive(Debug, Serialize)]
pub struct PageOption {
    pub name: String,
    pub description: String,
    /// For `image`.
    pub image: Option<String>,
    pub kind: OptionKind,
    pub on: bool,
    /// The person cannot change it.
    pub locked: bool,
    /// Mods of the profile that it goes with. These are the reason to suggest it.
    pub fits: BTreeSet<String>,
    /// Files that it goes with and that are not on in the profile.
    pub lacks: BTreeSet<String>,
}

/// The installer of one ZIP, with the answers to everything it asks about.
#[derive(Debug)]
pub struct Installer {
    config: Config,
    /// Tells whether the file is still the same later on.
    digest: String,
    /// Everything in the ZIP, sorted by key.
    entries: Vec<Entry>,
    /// The folder that holds `fomod`, with a slash at its end, or nothing for the ZIP itself.
    base: String,
    /// The files that it asks about and that are there, and whether they are on.
    files: HashMap<String, bool>,
    /// The version of Skyrim, if Atrium knows it.
    game: Option<[u32; 4]>,
}

/// The flags that the choices so far have set.
type Flags<'a> = HashMap<&'a str, &'a str>;
/// Where files go, by key: the path and the number of the entry.
type Places = BTreeMap<String, (String, usize)>;

impl Store {
    /// Opens the installer of a ZIP. None if it has none. The installer can ask what `target` has.
    pub fn installer(
        &mut self,
        source: &Path,
        target: Option<&Target>,
    ) -> Result<Option<Installer>> {
        let Some((mut installer, mut zip)) = Installer::read(source)? else {
            return Ok(None);
        };
        let game = self.selected_game()?;
        let game = game.filter(|game| game.valid && game.source != "demo");
        let version = game.as_ref().and_then(|game| game.runtime.as_deref());
        installer.game = version.map(config::version);
        let Some(target) = target else {
            return Ok(Some(installer));
        };

        let request = Inspect {
            target: target.clone(),
            draft: None,
        };
        let analysis = self.inspect(request, None)?.analysis.unwrap_or_default();
        let mut mods = HashMap::new();
        let mut name = self.0.prepare("SELECT name FROM variants WHERE id=?1")?;
        for id in &analysis.order {
            let name: String = name.query_row([id], |row| row.get(0))?;
            mods.insert(id, name);
        }
        // Every option of “Campfire Patches” is about Campfire, so that says nothing about one.
        let names = Names::new(mods.values().map(String::as_str));
        let whole = names.find(&installer.config.name);
        let whole: HashSet<_> = whole.into_iter().map(str::to_owned).collect();
        mods.retain(|_, name| !whole.contains(name));
        let names = Names::new(mods.values().map(String::as_str));
        // A file that no mod has stands for itself.
        let from = |id: Option<&String>, file: &str| {
            let name = id.map_or(Some(file), |id| mods.get(id).map(String::as_str));
            name.map(str::to_owned)
        };

        let _guard = library::lock(&self.1)?;
        let plugins = self.load_order(&target.id, &analysis)?;
        let plugins = plugins.iter().map(|p| {
            // Everybody has the files of the game.
            let from = (!p.fixed).then(|| from(p.variant_id.as_ref(), &p.name));
            let from = from.flatten();
            let on = p.enabled;
            (fold(&p.name), Has { on, from })
        });
        let mut profile: Profile = plugins.collect();
        let data = game.map(|game| Path::new(&game.folder).join("Data"));
        for name in &installer.config.asks {
            // Nobody has a file with an unsafe path.
            let Some((path, key)) = data_path(name) else {
                continue;
            };
            if !at_top(&key, &PLUGINS) {
                let files = &analysis.files;
                let at = files.binary_search_by(|file| file.key.cmp(&key));
                let supplier = at.ok().map(|at| &files[at].winner_id);
                let there = data.as_ref().is_some_and(|dir| dir.join(&path).is_file());
                if supplier.is_some() || there {
                    let from = from(supplier, &path);
                    profile.insert(key.clone(), Has { on: true, from });
                }
            }
            if let Some(has) = profile.get(&key) {
                installer.files.insert(name.clone(), has.on);
            }
        }
        installer.advise(&mut zip, &profile, &names);
        Ok(Some(installer))
    }
}

impl Installer {
    /// Also returns the ZIP, without its list of entries.
    fn read(source: &Path) -> Result<Option<(Self, Zip)>> {
        let mut zip = unpack::open(source, &mut |_| true)?;
        let Some((at, base)) = find(&zip.entries, "fomod/moduleconfig.xml") else {
            return match find(&zip.entries, "fomod/script.cs") {
                Some(_) => Err(SCRIPT),
                None => Ok(None),
            };
        };
        if zip.entries[at].bytes > LARGEST_CONFIG {
            return Err(UNREADABLE);
        }
        let text = zip.read(at)?;
        let mut entries = std::mem::take(&mut zip.entries);
        entries.sort_by(|a, b| a.key.cmp(&b.key));
        let installer = Self {
            config: config::read(&config::decode(&text)).ok_or(UNREADABLE)?,
            digest: unpack::hex(Sha256::new_with_prefix(&text)),
            entries,
            base,
            files: HashMap::new(),
            game: None,
        };
        Ok(Some((installer, zip)))
    }

    /// What to show for these choices. Without any, that is what the installer and the profile suggest.
    pub fn wizard(&self, choices: &[Choice]) -> Result<Wizard> {
        let (pages, items) = self.decide(choices)?;
        let (places, missing) = self.place(items)?;
        Ok(Wizard {
            name: self.config.name.clone(),
            image: self.image(&self.config.image),
            unmet: self.unmet(&self.config.needs),
            ready: complete(&pages) && !places.is_empty(),
            files: places.len(),
            bytes: self.size(&places),
            missing: missing.into_iter().collect(),
            pages,
        })
    }

    /// What to import for these choices. `zip` is the copy that the import works with.
    pub(crate) fn pick(&self, zip: &Path, choices: &[Choice]) -> Result<Plan> {
        let copy = Self::read(zip)?;
        let same = |copy: &Self| copy.digest == self.digest && copy.entries == self.entries;
        if !copy.is_some_and(|(copy, _)| same(&copy)) {
            return Err(CHANGED);
        }
        let (pages, items) = self.decide(choices)?;
        if !complete(&pages) {
            return Err(UNFIT);
        }
        let (places, _) = self.place(items)?;
        if places.is_empty() {
            return Err(NOTHING);
        }
        let source = |at: usize| self.entries[at].key.clone();
        Ok(Plan {
            sources: places.values().map(|(_, at)| source(*at)).collect(),
            files: places
                .into_iter()
                .map(|(key, (path, at))| (key, (path, source(at))))
                .collect(),
        })
    }

    /// Goes through the pages in order. Returns the ones to show and everything to copy.
    fn decide(&self, choices: &[Choice]) -> Result<(Vec<Page>, Vec<&Item>)> {
        let steps = &self.config.steps;
        let fits = |choice: &Choice| {
            let step = steps.get(choice.step);
            let group = step.and_then(|step| step.groups.get(choice.group));
            group.is_some_and(|group| choice.options.iter().all(|&at| at < group.options.len()))
        };
        if !choices.iter().all(fits) {
            return Err(UNFIT);
        }

        let mut flags = Flags::new();
        let mut items: Vec<_> = self.config.required.iter().collect();
        let mut pages = Vec::new();
        for (step_at, step) in steps.iter().enumerate() {
            let shown = self.holds(&step.visible, &flags);
            let mut groups = Vec::new();
            for (group_at, group) in step.groups.iter().enumerate() {
                let kind = |kinds: &[(Condition, OptionKind)]| {
                    let mut kinds = kinds.iter();
                    let first = kinds.find(|(condition, _)| self.holds(condition, &flags));
                    first.map_or(OptionKind::Optional, |(_, kind)| *kind)
                };
                let kinds: Vec<_> = group.options.iter().map(|o| kind(&o.kinds)).collect();
                let fits: Vec<_> = group.options.iter().map(|o| o.advice.fit).collect();
                let choice = choices
                    .iter()
                    .rfind(|choice| (choice.step, choice.group) == (step_at, group_at));
                let on = match shown {
                    true => {
                        let choice = choice.map(|choice| &*choice.options);
                        group.kind.select(&kinds, &fits, choice)
                    }
                    false => vec![false; kinds.len()],
                };
                for ((option, &kind), &on) in group.options.iter().zip(&kinds).zip(&on) {
                    if on {
                        let set = option.flags.iter();
                        flags.extend(set.map(|(name, value)| (name.as_str(), value.as_str())));
                    }
                    let anyway = |item: &&Item| {
                        item.always || (item.if_usable && kind != OptionKind::NotUsable)
                    };
                    items.extend(option.files.iter().filter(|item| on || anyway(item)));
                }
                let locked = group.kind.locked(&kinds);
                let options = group.options.iter().zip(kinds.iter().zip(&on).zip(locked));
                groups.push(PageGroup {
                    name: group.name.clone(),
                    kind: group.kind,
                    complete: group.kind.is_complete(&kinds, &on),
                    options: options
                        .map(|(option, ((&kind, &on), locked))| PageOption {
                            name: option.name.clone(),
                            description: option.description.clone(),
                            image: self.image(&option.image),
                            kind,
                            on,
                            locked,
                            fits: option.advice.fits.clone(),
                            lacks: option.advice.lacks.clone(),
                        })
                        .collect(),
                });
            }
            if shown {
                pages.push(Page {
                    step: step_at,
                    name: step.name.clone(),
                    groups,
                });
            }
        }
        for (condition, files) in &self.config.extra {
            if self.holds(condition, &flags) {
                items.extend(files);
            }
        }
        Ok((pages, items))
    }

    fn holds(&self, condition: &Condition, flags: &Flags<'_>) -> bool {
        match condition {
            Condition::All(parts) => parts.iter().all(|part| self.holds(part, flags)),
            Condition::Any(parts) => {
                parts.is_empty() || parts.iter().any(|part| self.holds(part, flags))
            }
            Condition::Flag(name, value) => {
                flags.get(name.as_str()).copied().unwrap_or_default() == value
            }
            Condition::File(name, wanted) => self.files.get(name).copied() == *wanted,
            // A version that Atrium does not know must not lock options.
            Condition::Game(least) => self.game.is_none_or(|game| game >= *least),
        }
    }

    /// Says what a condition of the whole mod still asks for. None if it holds.
    fn unmet(&self, condition: &Condition) -> Option<String> {
        if self.holds(condition, &Flags::new()) {
            return None;
        }
        let list = |parts: &[Condition], between| {
            let parts: Vec<_> = parts.iter().filter_map(|part| self.unmet(part)).collect();
            parts.join(between)
        };
        Some(match condition {
            Condition::All(parts) => list(parts, ", "),
            Condition::Any(parts) => list(parts, " or "),
            Condition::Flag(name, value) => format!("{name} set to {value}"),
            Condition::File(name, Some(true)) => format!("{name} turned on"),
            Condition::File(name, Some(false)) => format!("{name} turned off"),
            Condition::File(name, None) => format!("no {name}"),
            Condition::Game(least) => {
                format!("Skyrim {} or newer", least.map(|n| n.to_string()).join("."))
            }
        })
    }

    /// Works out which file goes where, and names the sources that the ZIP does not have.
    fn place(&self, mut items: Vec<&Item>) -> Result<(Places, BTreeSet<String>)> {
        items.sort_by_key(|item| (item.priority, item.at));
        let mut places = Places::new();
        let mut missing = BTreeSet::new();
        let mut copies = 0;
        let mut put = |at: usize, path: &str| {
            copies += 1;
            if copies > MOST_COPIES {
                return Err(unpack::limit());
            }
            if self.entries[at].folder {
                return Ok(());
            }
            let (path, key) = data_path(path).ok_or_else(|| unpack::unsafe_file(path))?;
            places.insert(key, (path, at));
            Ok(())
        };
        for item in items {
            if !self.copies(item, &mut put)? {
                missing.insert(item.source.clone());
            }
        }
        if places.len() > unpack::MAX_ENTRIES || self.size(&places) > unpack::MAX_EXPANDED {
            return Err(unpack::limit());
        }
        // Nothing can be a file and a folder at once.
        for (key, (path, _)) in &places {
            let mut folders = key.match_indices('/').map(|(end, _)| &key[..end]);
            if folders.any(|folder| places.contains_key(folder)) {
                return Err(unpack::unsafe_file(path));
            }
        }
        Ok((places, missing))
    }

    /// Calls `put` with the number and new path of every entry that an item copies. Returns whether
    /// the ZIP has its source.
    fn copies(&self, item: &Item, put: &mut dyn FnMut(usize, &str) -> Result<()>) -> Result<bool> {
        let mut put = |at: usize, name: &str| {
            let path = format!("{}/{name}", item.to);
            put(at, path.trim_matches('/'))
        };
        let source = self.base.clone() + &fold(&item.source);
        let listed = self.find(&source);
        if let Some(at) = listed.filter(|&at| !self.entries[at].folder) {
            let path = &self.entries[at].path;
            let own_name = path.rsplit('/').next().filter(|_| item.keeps_name);
            put(at, own_name.unwrap_or_default())?;
            return Ok(true);
        }
        let inside = source + "/";
        let depth = inside.matches('/').count();
        let start = self.entries.partition_point(|entry| entry.key < inside);
        let mut found = listed.is_some();
        for (at, entry) in self.entries.iter().enumerate().skip(start) {
            if !entry.key.starts_with(&inside) {
                break;
            }
            found = true;
            let rest: Vec<_> = entry.path.split('/').skip(depth).collect();
            put(at, &rest.join("/"))?;
        }
        Ok(found)
    }

    fn size(&self, places: &Places) -> u64 {
        let sizes = places.values().map(|(_, at)| self.entries[*at].bytes);
        sizes.sum()
    }

    fn find(&self, key: &str) -> Option<usize> {
        let found = self.entries.binary_search_by(|e| e.key.as_str().cmp(key));
        found.ok()
    }

    /// The key of an image, if the ZIP has it.
    fn image(&self, path: &Option<String>) -> Option<String> {
        let key = self.base.clone() + &fold(path.as_deref()?);
        self.find(&key).map(|_| key)
    }
}

impl GroupKind {
    fn needs_one(self) -> bool {
        matches!(self, Self::ExactlyOne | Self::AtLeastOne)
    }
    fn is_single(self) -> bool {
        matches!(self, Self::ExactlyOne | Self::AtMostOne)
    }
    /// A required option leaves nothing to choose in a group for one option.
    fn is_decided(self, kinds: &[OptionKind]) -> bool {
        self == Self::All || (self.is_single() && kinds.contains(&OptionKind::Required))
    }

    /// Which options are on. `fits` tells how well each goes with the profile.
    fn select(self, kinds: &[OptionKind], fits: &[Fit], choice: Option<&[usize]>) -> Vec<bool> {
        use OptionKind::*;
        if self == Self::All {
            return vec![true; kinds.len()];
        }
        let mut on: Vec<_> = kinds.iter().map(|kind| *kind == Required).collect();
        if self.is_decided(kinds) {
            return on;
        }
        // A choice made before something else ruled it out does not count any more.
        let choice = choice.filter(|choice| choice.iter().all(|&at| kinds[at] != NotUsable));
        if let Some(choice) = choice {
            choice.iter().for_each(|&at| on[at] = true);
            return on;
        }
        let made = |at: usize| kinds[at] == Optional && fits[at] >= Fit::Made(1);
        // The first one if several are as good.
        let best = |test: &dyn Fn(usize) -> bool| {
            let all = (0..kinds.len()).rev().filter(|&at| test(at));
            all.max_by_key(|&at| (kinds[at] == Optional, fits[at]))
        };
        if self.is_single() {
            let first = kinds.iter().position(|kind| *kind == Recommended);
            if let Some(at) = first.or_else(|| best(&made)) {
                on[at] = true;
            }
        } else {
            for (at, on) in on.iter_mut().enumerate() {
                *on |= kinds[at] == Recommended || made(at);
            }
        }
        if self.needs_one() && !on.contains(&true) {
            if let Some(at) = best(&|at| matches!(kinds[at], Optional | CouldBeUsable)) {
                on[at] = true;
            }
        }
        on
    }

    fn is_complete(self, kinds: &[OptionKind], on: &[bool]) -> bool {
        let count = on.iter().filter(|on| **on).count();
        let enough = match self {
            Self::ExactlyOne => count == 1,
            Self::AtMostOne => count <= 1,
            Self::AtLeastOne => count >= 1,
            Self::All | Self::Any => true,
        };
        // If nothing is usable, there is nothing to ask for.
        let none = self.needs_one() && kinds.iter().all(|kind| *kind == OptionKind::NotUsable);
        enough || none || self.is_decided(kinds)
    }

    /// Which options the person cannot change.
    fn locked(self, kinds: &[OptionKind]) -> Vec<bool> {
        let decided = self.is_decided(kinds);
        let fixed = |kind: &_| matches!(kind, OptionKind::Required | OptionKind::NotUsable);
        kinds.iter().map(|kind| decided || fixed(kind)).collect()
    }
}

fn complete(pages: &[Page]) -> bool {
    let mut groups = pages.iter().flat_map(|page| &page.groups);
    groups.all(|group| group.complete)
}

/// Finds a file of the installer. ZIPs often have a folder around everything, so the one closest
/// to the top counts. Returns its number and that folder. Several at the same depth mean that the
/// ZIP holds several mods.
fn find(entries: &[Entry], name: &str) -> Option<(usize, String)> {
    let found = entries.iter().enumerate().filter_map(|(at, entry)| {
        let base = entry.key.strip_suffix(name)?;
        (base.is_empty() || base.ends_with('/')).then_some((at, base))
    });
    let mut found: Vec<_> = found.collect();
    let depth = |(_, base): &(usize, &str)| base.matches('/').count();
    let top = found.iter().map(depth).min()?;
    found.retain(|one| depth(one) == top);
    match found[..] {
        [(at, base)] => Some((at, base.to_owned())),
        _ => None,
    }
}

/// Reads an image out of a ZIP by the key that a `Wizard` has for it.
pub fn image(source: &Path, key: &str) -> Result<Vec<u8>> {
    let mut zip = unpack::open(source, &mut |_| true)?;
    let mut entries = zip.entries.iter();
    let at = entries.position(|entry| entry.key == key && entry.bytes <= LARGEST_IMAGE);
    let content = zip.read(at.ok_or(NO_IMAGE)?)?;
    // PNG, JPEG, GIF and BMP. The page gets nothing else out of a ZIP.
    let starts: [&[u8]; 4] = [b"\x89PNG", b"\xFF\xD8\xFF", b"GIF8", b"BM"];
    if !starts.iter().any(|start| content.starts_with(start)) {
        return Err(NO_IMAGE);
    }
    Ok(content)
}

/// Which files of a ZIP to import, and where they go.
pub(crate) struct Plan {
    /// By key: the path and the key of the file in the ZIP.
    files: BTreeMap<String, (String, String)>,
    sources: HashSet<String>,
}

impl Plan {
    /// The same ZIP with other files is another version. It does not matter which choices led to
    /// the same files.
    pub(crate) fn id(&self, digest: &str) -> String {
        let mut hash = Sha256::new_with_prefix(digest);
        for (key, (_, source)) in &self.files {
            // No name contains a line break.
            hash.update(format!("\n{key}\n{source}"));
        }
        format!("fomod-{}", unpack::hex(hash))
    }

    pub(crate) fn needs(&self, key: &str) -> bool {
        self.sources.contains(key)
    }

    /// Gives the unpacked files their new places.
    pub(crate) fn place(&self, unpacked: &[Member]) -> Vec<Member> {
        let unpacked: HashMap<_, _> = unpacked.iter().map(|m| (m.key.as_str(), m)).collect();
        let files = self.files.iter().map(|(key, (path, source))| {
            let member = unpacked[source.as_str()];
            Member {
                key: key.clone(),
                path: path.clone(),
                bytes: member.bytes,
                digest: member.digest.clone(),
            }
        });
        files.collect()
    }
}
