//! The load order of a profile: which plugins Skyrim loads, in which order, and what they need.
//!
//! plugins.txt in the profile's own folder is the only place that keeps an order. It has the form
//! that Skyrim reads, so an imported list counts right away. Nothing here reads or changes the
//! list that the game itself uses.
//!
//! - Skyrim's own files come first and are always on. The list leaves them out, as the game does.
//! - Files that Skyrim treats as masters come before the others.
//! - Whatever a plugin needs loads before it, and is on for as long as the plugin is.
//! - A plugin that the list does not have yet comes last, in the order of the mods. One from a mod
//!   is on. One that is only in the game folder is off, as it is for the game.
//! - The list also keeps plugins that are gone, so that a mod that is disabled for a while gets
//!   its place back. Skyrim skips such lines.
//! - The page also shows the plugins of disabled mods, where they would be. Skyrim does not find
//!   them, so nothing else here counts them or takes them for something that a plugin needs.
#[cfg(test)]
pub(crate) mod tests;

use crate::{
    check,
    deployment::InData,
    history,
    launcher::small_text,
    library,
    path_key::{check_path, fold},
    preview::{at_top, data_path, Analysis, PLUGINS},
    profile_data, rows, Failure, Result, Store, Target,
};
use serde::{Deserialize, Serialize};
use serde_json::Map;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File},
    io::Read,
    path::Path,
};

/// Skyrim SE loads these first, then the ones that Skyrim.ccc lists.
pub(crate) const OFFICIAL: [&str; 5] = [
    "Skyrim.esm",
    "Update.esm",
    "Dawnguard.esm",
    "HearthFires.esm",
    "Dragonborn.esm",
];
/// Plugins that Skyrim can load at once. Light ones share the number FE.
const MOST: usize = 254;
const MOST_LIGHT: usize = 4096;
const OVER_LIMIT: &str =
    "Skyrim loads up to 254 regular and 4,096 light plugins at once. This one is over the limit.";
const UNREADABLE: &str = "Skyrim cannot read this plugin. It is damaged or belongs to another game. Disable or replace the mod that has it.";
/// The first record can list many changed forms, but nothing close to this.
const LONGEST_HEADER: u32 = 16 << 20;
/// Windows-1252 differs from the first Unicode characters only in the bytes from 0x80 to 0x9F.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
];

/// A line of plugins.txt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub name: String,
    pub enabled: bool,
}
impl Line {
    pub(crate) fn key(&self) -> String {
        fold(&self.name)
    }
}
impl From<&Plugin> for Line {
    fn from(plugin: &Plugin) -> Self {
        Self {
            name: plugin.name.clone(),
            enabled: plugin.enabled,
        }
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plugin {
    pub name: String,
    pub enabled: bool,
    /// The number that Skyrim loads it under, such as 05 or FE:01A. None while it is off.
    pub index: Option<String>,
    /// Skyrim loads it before all plugins that are not masters.
    pub master: bool,
    pub light: bool,
    /// Skyrim always loads it, in a place of its own.
    pub fixed: bool,
    /// The files that it needs, and those of them that Skyrim would not find.
    pub masters: Vec<String>,
    pub missing: Vec<String>,
    /// The mod that it comes from. None if it is only in the game folder.
    pub variant_id: Option<String>,
    /// Why Skyrim cannot load it.
    pub problem: Option<&'static str>,
    /// 44 if it was made for Skyrim SE, less if for the old Skyrim.
    #[serde(skip)]
    pub form_version: u16,
    /// 1.7 for most, 1.71 if it needs Skyrim 1.6.1130.
    #[serde(skip)]
    pub header_version: f32,
    /// Its mod is disabled in the profile, so Skyrim would not find it.
    pub mod_off: bool,
}

/// What the first record of a plugin says.
#[derive(Debug, Default, PartialEq)]
struct Header {
    flags: u32,
    form_version: u16,
    version: f32,
    /// Name and comparison key of each.
    masters: Vec<(String, String)>,
}

struct Found {
    key: String,
    name: String,
    variant_id: Option<String>,
    /// None if this is not a plugin for Skyrim SE.
    header: Option<Header>,
}
impl Found {
    fn has(&self, flag: u32) -> bool {
        self.header.as_ref().is_some_and(|h| h.flags & flag != 0)
    }
    fn is_master(&self) -> bool {
        !self.key.ends_with(".esp") || self.has(0x1)
    }
    fn is_light(&self) -> bool {
        self.key.ends_with(".esl") || self.has(0x200)
    }
    fn masters(&self) -> &[(String, String)] {
        self.header.as_ref().map_or(&[], |h| &h.masters)
    }
}

/// The plugins that Skyrim would find with the files of a profile in its folder. Mods come last
/// and in their own order, which is where a plugin starts that has no place yet.
struct Files {
    /// Keys of the ones that Skyrim always loads, in order.
    first: Vec<String>,
    found: Vec<Found>,
}

impl Store {
    /// The load order of a profile, with the plugins of its disabled mods. `analysis` is the result
    /// of a check of that profile, because it knows which mod supplies which file. Saves `order`
    /// first if there is one.
    pub fn plugins(
        &self,
        target: &Target,
        analysis: &Analysis,
        order: Option<Vec<Line>>,
    ) -> Result<Vec<Plugin>> {
        let _guard = library::lock(&self.1)?;
        check(&self.0, target)?;
        let files = self.plugin_files(analysis)?;
        let saved = self.saved_lines(&target.id)?;
        let shown = self.with_disabled_mods(&target.id, analysis, &files, &saved)?;
        let Some(mut order) = order else {
            return Ok(shown);
        };
        let mut seen = HashSet::new();
        if !order
            .iter()
            .all(|l| key(&l.name).is_some_and(|k| seen.insert(k)))
        {
            return Err(Failure::new(
                "INVALID_ORDER",
                "This load order lists something twice or something that is not a plugin. Load the list again.",
            ));
        }
        // Skyrim would not find the plugins of disabled mods. They stay as they were, wherever
        // the page has them.
        let off = shown.iter().filter(|plugin| plugin.mod_off);
        let off: HashSet<_> = off.map(|plugin| fold(&plugin.name)).collect();
        order.retain(|line| !off.contains(&line.key()));
        let mut wanted = with_rest(order, lines(&shown, saved), Line::key);
        wanted.retain(|line| !files.first.contains(&line.key()));
        let plugins = self.with_disabled_mods(&target.id, analysis, &files, &wanted)?;
        profile_data::save_plugin_list(&self.1, &target.id, &write(&lines(&plugins, wanted)))?;
        let name: String =
            self.0
                .query_row("SELECT name FROM profiles WHERE id=?1", [&target.id], |r| {
                    r.get(0)
                })?;
        let profile = (target, name.as_str());
        history::remember(&self.0, &self.1, &self.2, profile, "sorted", Map::new());
        Ok(plugins)
    }

    /// The load order with the plugins of disabled mods, each where it would be if all mods were on.
    fn with_disabled_mods(
        &self,
        id: &str,
        analysis: &Analysis,
        files: &Files,
        lines: &[Line],
    ) -> Result<Vec<Plugin>> {
        let plugins = arrange(files, lines);
        let rows = rows::read_rows(&self.0, id)?;
        if rows.iter().all(|row| row.enabled) {
            return Ok(plugins);
        }
        // Priority rules only move enabled mods, so the others are still in their own places.
        let mut enabled = analysis.order.iter();
        let mut ranks = HashMap::new();
        let mut off = BTreeMap::new();
        let mut list = self.0.prepare(
            "SELECT display_path,digest FROM variant_files WHERE variant_id=?1 ORDER BY path_key",
        )?;
        for (row, rank) in rows.iter().zip(0..) {
            if row.enabled {
                ranks.extend(enabled.next().map(|id| (id.clone(), rank)));
                continue;
            }
            ranks.insert(row.variant_id.clone(), rank);
            let mut found = list.query([&row.variant_id])?;
            while let Some(file) = found.next()? {
                let Some((name, key)) = data_path(&file.get::<_, String>(0)?) else {
                    continue;
                };
                if !at_top(&key, &PLUGINS) {
                    continue;
                }
                let blob = library::object(&self.1, &file.get::<_, String>(1)?, false).ok();
                let plugin = Found {
                    key: key.clone(),
                    name,
                    variant_id: Some(row.variant_id.clone()),
                    header: blob.and_then(|path| File::open(path).ok()).and_then(header),
                };
                // The lowest mod would win.
                off.insert(key, plugin);
            }
        }
        for plugin in &files.found {
            off.remove(&plugin.key);
        }
        let mut found: Vec<_> = files.found.iter().chain(off.values()).collect();
        let rank = |p: &&Found| p.variant_id.as_ref().and_then(|id| ranks.get(id).copied());
        found.sort_by_key(rank);

        let mut behind: HashMap<Option<String>, Vec<Plugin>> = HashMap::new();
        let mut previous = None;
        for plugin in arrange_all(&files.first, found, lines) {
            let key = fold(&plugin.name);
            if !off.contains_key(&key) {
                previous = Some(key);
                continue;
            }
            behind.entry(previous.clone()).or_default().push(Plugin {
                enabled: false,
                index: None,
                missing: Vec::new(),
                problem: None,
                mod_off: true,
                ..plugin
            });
        }
        let mut all = behind.remove(&None).unwrap_or_default();
        for plugin in plugins {
            let followers = behind.remove(&Some(fold(&plugin.name)));
            all.push(plugin);
            all.extend(followers.into_iter().flatten());
        }
        Ok(all)
    }

    /// Only what Skyrim would find. For callers that hold the library lock.
    pub(crate) fn load_order(&self, id: &str, analysis: &Analysis) -> Result<Vec<Plugin>> {
        Ok(arrange(
            &self.plugin_files(analysis)?,
            &self.saved_lines(id)?,
        ))
    }

    pub(crate) fn saved_lines(&self, id: &str) -> Result<Vec<Line>> {
        let text = profile_data::plugin_list(&self.1, id)?;
        Ok(parse(&text.unwrap_or_default()))
    }

    // shortcut: reads every header again each time, keep them by digest if thousands get slow
    fn plugin_files(&self, analysis: &Analysis) -> Result<Files> {
        let mut first: Vec<_> = OFFICIAL.map(fold).into();
        let mut found = BTreeMap::new();
        let mut add = |key: String, name: &str, header| {
            let file = Found {
                key: key.clone(),
                name: name.to_owned(),
                variant_id: None,
                header,
            };
            found.insert(key, file);
        };
        match self.selected_game()? {
            Some(game) if game.valid && game.source != "demo" => {
                let root = Path::new(&game.folder);
                first = always_on(root).iter().map(|name| fold(name)).collect();
                for entry in fs::read_dir(root.join("Data"))? {
                    let (name, path) = entry.map(|entry| (entry.file_name(), entry.path()))?;
                    let name = name.to_string_lossy();
                    let Some(key) = key(&name) else { continue };
                    // The next deployment takes away what the last one put here.
                    let path = match self.in_data(&key)? {
                        InData::Own => path,
                        InData::Placed(Some(original)) => original,
                        InData::Placed(None) => continue,
                    };
                    // This follows links, as the game does. Other mod managers can use them.
                    if path.is_file() {
                        let header = File::open(path).ok().and_then(header);
                        // Steam repairs the files of the game. Atrium must not block it over them.
                        let own = first.contains(&key).then(Header::default);
                        add(key, &name, header.or(own));
                    }
                }
            }
            // There is no folder to look into, but every copy of Skyrim SE has these.
            _ => {
                for name in OFFICIAL {
                    add(fold(name), name, Some(Header::default()));
                }
            }
        }

        let ranks = analysis.order.iter().zip(0..);
        let ranks: HashMap<&str, usize> = ranks.map(|(id, at)| (id.as_str(), at)).collect();
        let mut supplied: Vec<_> = analysis.files.iter().collect();
        supplied.retain(|file| at_top(&file.key, &PLUGINS));
        supplied.sort_by_key(|file| ranks.get(file.winner_id.as_str()));
        for file in &supplied {
            found.remove(&file.key);
        }
        let mut found: Vec<_> = found.into_values().collect();
        found.extend(supplied.into_iter().map(|file| {
            let mut providers = file.providers.iter();
            let winner = providers.find(|p| p.variant_id == file.winner_id);
            let blob = winner.and_then(|p| library::object(&self.1, &p.digest, false).ok());
            Found {
                key: file.key.clone(),
                name: file.path.clone(),
                variant_id: Some(file.winner_id.clone()),
                header: blob.and_then(|path| File::open(path).ok()).and_then(header),
            }
        }));
        Ok(Files { first, found })
    }
}

/// The plugins that Skyrim loads first and always, whether or not they are there.
pub(crate) fn always_on(game: &Path) -> Vec<String> {
    let listed = small_text(&game.join("Skyrim.ccc")).unwrap_or_default();
    let listed = listed.lines().map(str::trim);
    let listed = listed.filter(|name| key(name).is_some());
    OFFICIAL
        .into_iter()
        .chain(listed)
        .map(String::from)
        .collect()
}

/// What keeps Skyrim from loading this list: the name of a file, and what is wrong with it.
pub(crate) fn problems(plugins: &[Plugin]) -> Vec<(String, String)> {
    let on = || plugins.iter().filter(|plugin| plugin.enabled);
    let mut missing: BTreeMap<String, (&str, Vec<&str>)> = BTreeMap::new();
    for plugin in on() {
        for name in &plugin.missing {
            let entry = missing.entry(fold(name));
            let (_, needed_by) = entry.or_insert((name, Vec::new()));
            needed_by.push(&plugin.name);
        }
    }
    let missing = missing.into_values().map(|(name, needed_by)| {
        let who = match needed_by.len() - 1 {
            0 => format!("{} needs", needed_by[0]),
            more => format!("{} and {more} more need", needed_by[0]),
        };
        let detail = format!("This file is missing, but {who} it. Enable or import the mod that has it, or disable the one that needs it.");
        (name.to_owned(), detail)
    });
    let others = on().filter_map(|p| Some((p.name.clone(), p.problem?.to_owned())));
    missing.chain(others).collect()
}

/// The lines of a load order for plugins.txt, with those that only `old` has. A disabled mod gets
/// its plugins back as they were, and new ones are on.
fn lines(plugins: &[Plugin], old: Vec<Line>) -> Vec<Line> {
    let states: HashMap<_, _> = old.iter().map(|l| (fold(&l.name), l.enabled)).collect();
    let own = plugins.iter().filter(|plugin| !plugin.fixed);
    let own = own.map(|plugin| Line {
        name: plugin.name.clone(),
        enabled: match plugin.mod_off {
            true => states.get(&fold(&plugin.name)).copied().unwrap_or(true),
            false => plugin.enabled,
        },
    });
    let own = own.collect();
    with_rest(own, old, Line::key)
}

fn arrange(files: &Files, lines: &[Line]) -> Vec<Plugin> {
    arrange_all(&files.first, files.found.iter().collect(), lines)
}
/// `first` has the keys of the plugins that Skyrim always loads, and `all` is in the order of the
/// mods.
fn arrange_all(first: &[String], mut all: Vec<&Found>, lines: &[Line]) -> Vec<Plugin> {
    let saved: HashMap<_, _> = lines.iter().map(|l| fold(&l.name)).zip(0..).collect();
    let first = |p: &Found| first.iter().position(|key| *key == p.key);
    // This keeps the order of plugins that have no place yet, because it is stable.
    all.sort_by_cached_key(|p| match first(p) {
        Some(at) => (0, at),
        None => {
            let group = if p.is_master() { 1 } else { 2 };
            (group, saved.get(&p.key).copied().unwrap_or(usize::MAX))
        }
    });

    let places: HashMap<_, _> = all.iter().map(|p| p.key.as_str()).zip(0..).collect();
    let needs: Vec<Vec<usize>> = all
        .iter()
        .map(|p| {
            let known = p.masters().iter().map(|(_, key)| places.get(key.as_str()));
            let mut needs: Vec<_> = known.flatten().copied().collect();
            needs.sort_unstable();
            needs
        })
        .collect();
    let order = masters_first(&needs);
    let mut on: Vec<_> = all
        .iter()
        .map(|p| match saved.get(&p.key) {
            _ if first(p).is_some() => true,
            Some(&at) => lines[at].enabled,
            None => p.variant_id.is_some(),
        })
        .collect();
    let mut pending: Vec<_> = (0..all.len()).filter(|&at| on[at]).collect();
    while let Some(at) = pending.pop() {
        for &master in &needs[at] {
            if !std::mem::replace(&mut on[master], true) {
                pending.push(master);
            }
        }
    }

    let (mut full, mut light) = (0, 0);
    let plugins = order.into_iter().map(|at| {
        let p = all[at];
        let mut index = None;
        if on[at] {
            let (number, most) = match p.is_light() {
                true => (&mut light, MOST_LIGHT),
                false => (&mut full, MOST),
            };
            index = (*number < most).then(|| match p.is_light() {
                true => format!("FE:{number:03X}"),
                false => format!("{number:02X}"),
            });
            *number += 1;
        }
        let name = |(name, key): &(String, String)| match places.get(key.as_str()) {
            Some(&at) => all[at].name.clone(),
            None => name.clone(),
        };
        let gone = |(_, key): &&(String, String)| !places.contains_key(key.as_str());
        Plugin {
            name: p.name.clone(),
            enabled: on[at],
            master: p.is_master(),
            light: p.is_light(),
            fixed: first(p).is_some(),
            masters: p.masters().iter().map(name).collect(),
            missing: p.masters().iter().filter(gone).map(name).collect(),
            variant_id: p.variant_id.clone(),
            problem: match &p.header {
                None => Some(UNREADABLE),
                Some(_) => (on[at] && index.is_none()).then_some(OVER_LIMIT),
            },
            index,
            form_version: p.header.as_ref().map_or(0, |h| h.form_version),
            header_version: p.header.as_ref().map_or(0.0, |h| h.version),
            mod_off: false,
        }
    });
    plugins.collect()
}

/// Puts everything right behind what it needs, and otherwise keeps the order. Of plugins that need
/// each other, the first one goes last. This does not recurse, since a mod can have a chain of any
/// length.
fn masters_first(needs: &[Vec<usize>]) -> Vec<usize> {
    let mut order = Vec::with_capacity(needs.len());
    let mut seen = vec![false; needs.len()];
    for start in 0..needs.len() {
        if std::mem::replace(&mut seen[start], true) {
            continue;
        }
        let mut path = vec![(start, needs[start].iter())];
        while let Some((at, masters)) = path.last_mut() {
            match masters.find(|&&master| !seen[master]) {
                Some(&master) => {
                    seen[master] = true;
                    path.push((master, needs[master].iter()));
                }
                None => {
                    order.push(*at);
                    path.pop();
                }
            }
        }
    }
    order
}

/// Adds what only `old` has, each behind the one that it used to follow.
pub(crate) fn with_rest<T>(new: Vec<T>, old: Vec<T>, key: impl Fn(&T) -> String) -> Vec<T> {
    let known: HashSet<_> = new.iter().map(&key).collect();
    let mut behind: HashMap<String, Vec<T>> = HashMap::new();
    let mut previous = String::new();
    for one in old {
        let key = key(&one);
        if known.contains(&key) {
            previous = key;
        } else {
            behind.entry(previous.clone()).or_default().push(one);
        }
    }
    let mut all = behind.remove("").unwrap_or_default();
    for one in new {
        let followers = behind.remove(&key(&one));
        all.push(one);
        all.extend(followers.into_iter().flatten());
    }
    all
}

/// Whether Skyrim would take a file with this name for a plugin.
pub fn is_plugin(name: &str) -> bool {
    key(name).is_some()
}

/// The comparison key of a file name that Skyrim would take for a plugin.
fn key(name: &str) -> Option<String> {
    let (_, key) = check_path(name, false)?;
    at_top(&key, &PLUGINS).then_some(key)
}

/// Skips comments and anything else that does not end like a plugin. Names can start with a space
/// or a #. The first of several equal names counts.
pub(crate) fn parse(text: &[u8]) -> Vec<Line> {
    let mut seen = HashSet::new();
    let text = decode(text);
    let lines = text.lines().map(str::trim_end).filter_map(|line| {
        let name = line.strip_prefix('*').unwrap_or(line);
        seen.insert(key(name)?).then(|| Line {
            name: name.to_owned(),
            enabled: name != line,
        })
    });
    lines.collect()
}

/// The content of plugins.txt.
pub(crate) fn write(lines: &[Line]) -> Vec<u8> {
    let line = |line: &Line| format!("{}{}\r\n", if line.enabled { "*" } else { "" }, line.name);
    encode(&lines.iter().map(line).collect::<String>())
}

/// Skyrim writes Windows-1252. Some tools save UTF-8, which accents in Windows-1252 hardly ever
/// look like by accident. Skyrim's own launcher writes UTF-16 on some PCs.
pub(crate) fn decode(bytes: &[u8]) -> String {
    if let Some(wide) = bytes.strip_prefix(b"\xFF\xFE") {
        let units = wide.chunks_exact(2);
        let units = units.map(|c| u16::from_le_bytes([c[0], c[1]]));
        return char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.trim_start_matches('\u{FEFF}').to_owned(),
        Err(_) => bytes
            .iter()
            .map(|&byte| match byte {
                0x80..=0x9F => WINDOWS_1252[usize::from(byte) - 0x80],
                _ => char::from(byte),
            })
            .collect(),
    }
}

/// Falls back to UTF-8 for names that Windows-1252 does not have or that `decode` would misread.
/// Atrium then still keeps the order, but Skyrim may not find the plugins with such names.
pub(crate) fn encode(text: &str) -> Vec<u8> {
    let bytes = text.chars().map(|c| match u8::try_from(c) {
        Ok(byte @ (0..=0x7F | 0xA0..=0xFF)) => Some(byte),
        _ => WINDOWS_1252
            .iter()
            .zip(0x80..)
            .find(|(known, _)| **known == c)
            .map(|(_, byte)| byte),
    });
    let bytes: Option<Vec<_>> = bytes.collect();
    let bytes = bytes.filter(|bytes| decode(bytes) == text);
    bytes.unwrap_or_else(|| text.as_bytes().to_vec())
}

/// The files that a plugin needs, as name and comparison key. None if Skyrim SE cannot read it.
pub(crate) fn masters(file: impl Read) -> Option<Vec<(String, String)>> {
    header(file).map(|header| header.masters)
}

/// Reads the TES4 record at the start of a plugin. It has 24 bytes with its type, length and flags,
/// then fields that each have a type, a length and a value.
fn header(mut file: impl Read) -> Option<Header> {
    let mut start = [0; 24];
    file.read_exact(&mut start).ok()?;
    let long = |at: usize| Some(u32::from_le_bytes(start[at..at + 4].try_into().ok()?));
    let length =
        long(4).filter(|&length| start.starts_with(b"TES4") && length <= LONGEST_HEADER)?;
    let mut fields = Vec::new();
    file.take(length.into()).read_to_end(&mut fields).ok()?;
    if fields.len() != length as usize {
        return None;
    }
    let mut version = 0.0;
    let mut masters = Vec::new();
    let mut rest = &fields[..];
    let mut longer = None;
    while !rest.is_empty() {
        let (head, tail) = rest.split_at_checked(6)?;
        let short = u16::from_le_bytes([head[4], head[5]]);
        let (value, tail) = tail.split_at_checked(longer.take().unwrap_or(short.into()))?;
        match &head[..4] {
            // The length of the next field, which does not fit into its own two bytes.
            b"XXXX" => longer = Some(u32::from_le_bytes(value.try_into().ok()?) as usize),
            b"HEDR" => version = value.first_chunk().map_or(0.0, |v| f32::from_le_bytes(*v)),
            b"MAST" => {
                let name = decode(value.split(|&byte| byte == 0).next()?);
                let key = key(&name)?;
                masters.push((name, key));
            }
            _ => (),
        }
        rest = tail;
    }
    // Skyrim numbers the masters of a plugin with one byte.
    (masters.len() <= 255).then_some(Header {
        flags: long(8)?,
        form_version: u16::from_le_bytes([start[20], start[21]]),
        version,
        masters,
    })
}
