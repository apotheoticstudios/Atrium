//! What a collection.json says, in the format of Vortex. All of it comes from the internet, so
//! texts are cut to a sane length, and only addresses that lead to a website are passed on.
use super::BAD;
use crate::{
    bookmarks::parse_address,
    installer::{Choice, Rule, StepState},
    library,
    logs::{self, Level},
    nexus::GAME,
    path_key::fold,
    plugins::{is_plugin, Line, OFFICIAL},
    unpack, Failure, Metadata, Result,
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) const FILE: &str = "collection.json";
/// Rules between thousands of mods, or lists of their files, can make it this large.
pub(super) const LONGEST: u64 = 64 << 20;
/// The largest collections have about 4,000.
const MOST_MODS: usize = 10_000;
/// Lists and objects take far more memory than text.
const MOST_PARTS: usize = 1_000_000;
/// Characters of a description or an instruction.
const LONGEST_TEXT: usize = 20_000;

/// What its author says about a collection. Any text can be in here, so show it as plain text.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Info {
    pub name: String,
    pub author: String,
    pub description: String,
    pub install_instructions: String,
    /// What Nexus Mods calls the game.
    pub domain_name: String,
    pub game_versions: Vec<String>,
}

/// Rules for LOOT.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct PluginRules {
    pub plugins: Vec<PluginRule>,
    pub groups: Vec<PluginRule>,
}
/// What a plugin or a group of them loads after.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct PluginRule {
    pub name: String,
    /// The group of a plugin. None for a group.
    pub group: Option<String>,
    #[serde(deserialize_with = "names")]
    pub after: Vec<String>,
}

/// Where to get the archive of a mod. Every address leads to a website.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Origin {
    /// A file for Skyrim Special Edition on Nexus Mods, which Atrium can download.
    Nexus {
        mod_id: u32,
        file_id: u32,
        address: String,
    },
    /// Somewhere else. The user has to get it there.
    Page { address: String },
    /// Nobody says where, but the instructions may help.
    Unknown,
    /// The collection has it.
    Bundled,
}

/// The parts that Atrium reads and writes.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Manifest {
    pub info: Info,
    pub mods: Vec<Entry>,
    pub mod_rules: Vec<ModRule>,
    /// In load order. Without this, all plugins are on.
    pub plugins: Vec<PluginState>,
    pub plugin_rules: PluginRules,
    /// Only for Vortex.
    pub collection_config: Value,
}
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Entry {
    pub name: String,
    /// The name in the library. No two mods of a collection have the same.
    #[serde(skip)]
    pub title: String,
    pub version: String,
    pub optional: bool,
    /// The game on Nexus Mods. A few mods come from the page of another one.
    pub domain_name: String,
    pub author: String,
    pub instructions: String,
    pub details: Details,
    pub source: Source,
    pub phase: u32,
    pub choices: Option<Choices>,
    /// Exactly these files of the archive, whatever its installer says.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hashes: Vec<Hashed>,
    /// Files that the collection changes, with their CRC before that.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub patches: BTreeMap<String, String>,
    /// Files that this mod leaves to the others, whatever the order says.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub file_overrides: Vec<String>,
}
#[derive(Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Details {
    pub category: String,
    /// "dinput" or "enb" if the mod goes beside the game program instead of into Data.
    #[serde(rename = "type")]
    pub kind: String,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Source {
    /// "nexus", "browse" for a website, "direct" for a link to the file, "manual", or "bundle" if
    /// it is part of the collection.
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(deserialize_with = "number")]
    pub mod_id: Option<u32>,
    #[serde(deserialize_with = "number")]
    pub file_id: Option<u32>,
    pub url: Option<String>,
    pub instructions: String,
    pub md5: Option<String>,
    #[serde(deserialize_with = "number")]
    pub file_size: Option<u64>,
    pub logical_filename: Option<String>,
    /// The name of the archive without its extension, or of the folder if it is bundled.
    pub file_expression: Option<String>,
    pub tag: Option<String>,
    /// Newer files will do as well, unless this is "exact" or nothing.
    pub update_policy: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Choices {
    #[serde(rename = "type")]
    pub kind: String,
    pub options: Vec<Step>,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Step {
    name: String,
    groups: Vec<Group>,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
struct Group {
    name: String,
    choices: Vec<Picked>,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
struct Picked {
    name: String,
    idx: usize,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Hashed {
    pub path: String,
    pub md5: String,
}
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct PluginState {
    pub name: String,
    pub enabled: Option<bool>,
}
/// `source` loads before or after `reference`, and what loads later wins. Or it conflicts with it.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct ModRule {
    #[serde(rename = "type")]
    pub kind: String,
    pub source: Reference,
    pub reference: Reference,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Reference {
    tag: Option<String>,
    #[serde(rename = "fileMD5")]
    file_md5: Option<String>,
    logical_file_name: Option<String>,
    file_expression: Option<String>,
    version_match: Option<String>,
    repo: Option<Repo>,
}
/// Vortex writes these numbers as text.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
struct Repo {
    repository: String,
    #[serde(deserialize_with = "text")]
    game_id: String,
    #[serde(deserialize_with = "text")]
    mod_id: String,
    #[serde(deserialize_with = "text")]
    file_id: String,
}

type Parsed<'de, T, D> = std::result::Result<T, <D as Deserializer<'de>>::Error>;
/// None for zero and for whatever is no number of this size.
fn number<'de, D: Deserializer<'de>, T: TryFrom<u64>>(input: D) -> Parsed<'de, Option<T>, D> {
    let number = match Value::deserialize(input)? {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    };
    let number = number.filter(|number| *number > 0);
    Ok(number.and_then(|number| T::try_from(number).ok()))
}
fn text<'de, D: Deserializer<'de>>(input: D) -> Parsed<'de, String, D> {
    Ok(match Value::deserialize(input)? {
        Value::String(text) => text,
        other => other.to_string(),
    })
}
/// The lists of LOOT have names, or objects with a name in them.
fn names<'de, D: Deserializer<'de>>(input: D) -> Parsed<'de, Vec<String>, D> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Named {
        Plain(String),
        Object { name: String },
    }
    let names = Vec::deserialize(input)?.into_iter();
    let names = names.map(|named| match named {
        Named::Plain(name) | Named::Object { name } => name,
    });
    Ok(names.collect())
}

/// Some programs write null for what they do not know, others leave it out.
fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let known = map.into_iter().filter(|(_, value)| !value.is_null());
            known
                .map(|(key, value)| (key, without_nulls(value)))
                .collect()
        }
        Value::Array(list) => list.into_iter().map(without_nulls).collect(),
        other => other,
    }
}

/// Makes a text from the internet fit where the library would refuse it.
pub(super) fn tidy(text: &str, most: usize, default: &str) -> String {
    let text = text.chars().map(|c| if c.is_control() { ' ' } else { c });
    let text: String = text.skip_while(|c| c.is_whitespace()).take(most).collect();
    let text = text.trim_end();
    if text.is_empty() { default } else { text }.to_owned()
}
/// Puts something behind a text that has to stay this short.
pub(super) fn ending(text: &str, end: &str, most: usize) -> String {
    tidy(text, most - end.chars().count(), "") + end
}
/// Keeps the lines of a longer text.
fn lines(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let kept = text.trim().chars().take(LONGEST_TEXT);
    let kept = kept.map(|c| if c.is_control() && c != '\n' { ' ' } else { c });
    kept.collect()
}

impl Manifest {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let parts = bytes.iter().filter(|byte| matches!(byte, b'{' | b'['));
        if parts.count() > MOST_PARTS {
            return Err(unpack::limit());
        }
        // The first way takes a fraction of the time, but stumbles over null.
        let read = serde_json::from_slice(bytes).or_else(|_| {
            let value = serde_json::from_slice(bytes).map(without_nulls);
            value.and_then(serde_json::from_value)
        });
        let mut all: Self = read.map_err(|error| {
            logs::error(format!("Collection: {error}"));
            BAD
        })?;
        if !all.info.domain_name.eq_ignore_ascii_case(GAME) {
            return Err(Failure::new(
                "WRONG_GAME",
                "This collection is for another game. Atrium only handles Skyrim Special Edition.",
            ));
        }
        if all.mods.len() > MOST_MODS {
            return Err(unpack::limit());
        }

        let info = &mut all.info;
        info.name = tidy(&info.name, 100, "Unnamed collection");
        info.author = tidy(&info.author, 80, "Unknown");
        info.description = lines(&info.description);
        info.install_instructions = lines(&info.install_instructions);
        info.game_versions.truncate(20);
        for version in &mut info.game_versions {
            *version = tidy(version, 40, "");
        }
        // The library takes equal names for versions of one mod, and a profile only has one.
        let mut taken = HashSet::new();
        let mut next = HashMap::new();
        for entry in &mut all.mods {
            let name = tidy(&entry.name, 64, "Mod");
            let number = next.entry(library::key(&name)).or_insert(1);
            entry.title = loop {
                let title = match number {
                    1 => name.clone(),
                    _ => ending(&name, &format!(" ({number})"), 64),
                };
                *number += 1;
                if taken.insert(library::key(&title)) {
                    break title;
                }
            };
            entry.version = tidy(&entry.version, 40, "1");
            entry.author = tidy(&entry.author, 80, "Unknown");
            entry.details.category = tidy(&entry.details.category, 40, "Other");
            entry.instructions = lines(&entry.instructions);
            if entry.domain_name.is_empty() {
                entry.domain_name = GAME.into();
            }
            let source = &mut entry.source;
            source.instructions = lines(&source.instructions);
            let md5 = source.md5.take().map(|md5| md5.to_lowercase());
            source.md5 =
                md5.filter(|md5| md5.len() == 32 && md5.bytes().all(|b| b.is_ascii_hexdigit()));
        }
        let mut seen = HashSet::new();
        let first = OFFICIAL.map(fold);
        all.plugins.retain(|plugin| {
            let key = fold(&plugin.name);
            is_plugin(&plugin.name) && !first.contains(&key) && seen.insert(key)
        });
        // LOOT would take other names for patterns that look for files.
        let rules = &mut all.plugin_rules;
        rules.plugins.retain(|rule| is_plugin(&rule.name));
        for rule in &mut rules.plugins {
            rule.after.retain(|name| is_plugin(name));
        }
        rules.groups.retain(|group| !group.name.is_empty());
        Ok(all)
    }

    pub fn write(&self) -> serde_json::Result<Vec<u8>> {
        let mut value = without_nulls(serde_json::to_value(self)?);
        // Vortex complains if this is missing.
        value["info"]["authorUrl"] = "".into();
        serde_json::to_vec(&value)
    }

    /// The load order that it brings.
    pub fn lines(&self) -> Vec<Line> {
        let line = |plugin: &PluginState| Line {
            name: plugin.name.clone(),
            enabled: plugin.enabled != Some(false),
        };
        self.plugins.iter().map(line).collect()
    }

    /// Pairs of mods, the first of which has to come before the second.
    pub fn order(&self) -> Vec<(usize, usize)> {
        let pairs = self.pairs(|_| true).into_iter();
        let pairs = pairs.filter_map(|(kind, source, other)| match kind {
            "after" => Some((other, source)),
            "before" => Some((source, other)),
            _ => None,
        });
        pairs.collect()
    }
    /// Pairs of mods that do not work together. Another file of the same page can be a patch that
    /// does, so the page alone does not say which mod is meant.
    pub fn clashes(&self) -> Vec<(usize, usize)> {
        let pairs = self.pairs(|mark| mark != "page").into_iter();
        let pairs = pairs.filter(|(kind, ..)| *kind == "conflicts");
        pairs.map(|(_, source, other)| (source, other)).collect()
    }
    /// The kind of each rule with its two mods. Only signs that fit say which ones are meant.
    fn pairs(&self, fits: impl Fn(&str) -> bool) -> Vec<(&str, usize, usize)> {
        let mut known = HashMap::new();
        for (at, entry) in self.mods.iter().enumerate() {
            let full = entry.reference();
            // Not every rule names the page of a mod.
            let short = Reference {
                repo: None,
                ..full.clone()
            };
            for mark in full.marks().into_iter().chain(short.marks()) {
                let sure = matches!(mark.0, "tag" | "md5" | "file");
                let first = known.entry(mark).or_insert(Some(at));
                // Many files are called something like “Main file”.
                if !sure && *first != Some(at) {
                    *first = None;
                }
            }
        }
        let find = |of: &Reference| {
            let marks = of.marks().into_iter().filter(|mark| fits(mark.0));
            marks.into_iter().find_map(|mark| *known.get(&mark)?)
        };
        let pairs = self.mod_rules.iter().filter_map(|rule| {
            let (source, other) = (find(&rule.source)?, find(&rule.reference)?);
            Some((rule.kind.as_str(), source, other))
        });
        pairs.filter(|(_, a, b)| a != b).collect()
    }
}

impl Entry {
    /// Its page and file, if Atrium can download it.
    pub fn on_nexus(&self) -> Option<(u32, u32)> {
        let here = self.source.kind == "nexus" && self.domain_name.eq_ignore_ascii_case(GAME);
        self.source.mod_id.zip(self.source.file_id).filter(|_| here)
    }

    pub fn origin(&self) -> Origin {
        let (source, game) = (&self.source, &self.domain_name);
        let page = |mod_id: u32| {
            let file = source.file_id.map(|id| format!("&file_id={id}"));
            let file = file.unwrap_or_default();
            format!("https://www.nexusmods.com/{game}/mods/{mod_id}?tab=files{file}")
        };
        let known = game.bytes().all(|b| b.is_ascii_alphanumeric());
        let address = match source.kind.as_str() {
            "bundle" => return Origin::Bundled,
            "nexus" => source.mod_id.filter(|_| known).map(page),
            _ => source.url.as_ref().and_then(|url| parse_address(url).ok()),
        };
        match (address, self.on_nexus()) {
            (Some(address), Some((mod_id, file_id))) => Origin::Nexus {
                mod_id,
                file_id,
                address,
            },
            (Some(address), None) => Origin::Page { address },
            (None, _) => Origin::Unknown,
        }
    }

    /// Writes what is wrong with these files or options of the mod into the log. Returns the first,
    /// which is all that a note has room for.
    pub fn log<'a>(&self, what: &str, names: &'a [String]) -> Option<&'a String> {
        let first = names.first()?;
        let line = format!("Collection: {}: {what}: {}", self.title, names.join(", "));
        logs::write(Level::Warning, logs::Source::Atrium, line);
        Some(first)
    }

    /// Whether it goes beside the game program. A Data folder in it still goes into Data.
    pub fn beside_game(&self) -> bool {
        matches!(self.details.kind.as_str(), "dinput" | "enb")
    }
    /// Where the library has a file of this mod.
    pub fn own_path(&self, path: &str) -> String {
        let root = if self.beside_game() { "Root/" } else { "" };
        format!("{root}{}", path.replace('\\', "/"))
    }

    /// Whether only one certain file will do.
    pub fn exact(&self) -> bool {
        matches!(self.source.update_policy.as_deref(), None | Some("exact"))
    }

    /// Something that two entries only share if they need the same archive.
    pub fn archive(&self) -> Option<String> {
        let file = |id| format!("{} {id}", self.domain_name);
        self.source.md5.clone().or(self.source.file_id.map(file))
    }
    /// The same for a page on Nexus Mods, which can have many files.
    pub fn page(&self) -> Option<String> {
        let page = |id| format!("{} {id}", self.domain_name);
        self.source.mod_id.map(page)
    }

    // shortcut: does not see that a patch or a bundled mod has other contents under the same name.
    // Compare the files in both archives if collections turn out to do that.
    pub fn same_choices(&self, other: &Self) -> bool {
        self.choices == other.choices
            && self.hashes == other.hashes
            && self.patches == other.patches
            && self.details.kind == other.details.kind
    }
    /// Whether one installation will do for both.
    pub fn same_files(&self, other: &Self) -> bool {
        self.archive()
            .is_some_and(|archive| other.archive() == Some(archive))
            && self.same_choices(other)
            && self.patches.is_empty()
    }

    pub fn metadata(&self, name: String) -> Metadata {
        Metadata {
            name,
            version: self.version.clone(),
            author: self.author.clone(),
            category: self.details.category.clone(),
        }
    }

    /// What a rule calls this mod.
    pub fn reference(&self) -> Reference {
        let source = &self.source;
        let repo = source.mod_id.zip(source.file_id).map(|(page, file)| Repo {
            repository: "nexus".into(),
            game_id: self.domain_name.clone(),
            mod_id: page.to_string(),
            file_id: file.to_string(),
        });
        Reference {
            tag: source.tag.clone(),
            file_md5: source.md5.clone(),
            logical_file_name: source.logical_filename.clone(),
            file_expression: source.file_expression.clone(),
            version_match: Some(self.version.clone()),
            repo,
        }
    }
}

impl Reference {
    /// The ways to recognise a mod, from the surest to the vaguest.
    fn marks(&self) -> Vec<(&'static str, String)> {
        let name = self.logical_file_name.clone();
        let mut marks = vec![
            ("tag", self.tag.clone()),
            ("md5", self.file_md5.as_ref().map(|md5| md5.to_lowercase())),
        ];
        match &self.repo {
            Some(Repo {
                mod_id, file_id, ..
            }) => marks.extend([
                ("file", Some(format!("{mod_id} {file_id}"))),
                ("name on page", name.map(|name| format!("{mod_id} {name}"))),
                ("page", Some(mod_id.clone())),
            ]),
            None => marks.extend([("name", name), ("expression", self.file_expression.clone())]),
        }
        let marks = marks.into_iter();
        let marks = marks.filter_map(|(kind, mark)| Some((kind, mark?)));
        marks.filter(|(_, mark)| !mark.is_empty()).collect()
    }
}

/// Finds what a collection chose in an installer by its names, any of which can repeat. Also
/// returns the options that the installer does not have.
pub(super) fn choose(steps: &[StepState], wanted: &[Step]) -> (Vec<Choice>, Vec<String>) {
    fn next<'a>(
        names: impl Iterator<Item = &'a String>,
        name: &str,
        used: &mut HashSet<usize>,
    ) -> Option<usize> {
        let mut same = names.enumerate().filter(|(_, n)| n.trim() == name.trim());
        same.find_map(|(at, _)| used.insert(at).then_some(at))
    }
    let (mut choices, mut missing) = (Vec::new(), Vec::new());
    let mut used_steps = HashSet::new();
    for step in wanted {
        let s = next(steps.iter().map(|s| &s.name), &step.name, &mut used_steps);
        let groups = s.map_or(&[][..], |s| &steps[s].groups);
        let mut used_groups = HashSet::new();
        for group in &step.groups {
            let names = groups.iter().map(|g| &g.name);
            let g = next(names, &group.name, &mut used_groups);
            let options = g.map_or(&[][..], |g| &groups[g].options);
            let names = || options.iter().map(|option| &option.name);
            let mut used = HashSet::new();
            let mut picked = Vec::new();
            for Picked { name, idx } in &group.choices {
                let there = names().nth(*idx).is_some_and(|n| n.trim() == name.trim());
                if there && used.insert(*idx) {
                    picked.push(*idx);
                } else if let Some(at) = next(names(), name, &mut used) {
                    picked.push(at);
                } else {
                    missing.push(tidy(name, 80, "?"));
                }
            }
            let (Some(step), Some(group)) = (s, g) else {
                continue;
            };
            // Vortex also lists pages that it did not show, without any choice.
            let needs_one = matches!(groups[group].rule, Rule::ExactlyOne | Rule::AtLeastOne);
            if !(needs_one && picked.is_empty()) {
                choices.push(Choice {
                    step,
                    group,
                    options: picked,
                    names: Vec::new(),
                });
            }
        }
    }
    (choices, missing)
}

/// The other way round: all pages of an installer with the names of what is chosen there.
pub(super) fn describe(steps: &[StepState], choices: &[Choice]) -> Vec<Step> {
    let chosen = choices.iter().map(|c| ((c.step, c.group), &c.options));
    let chosen: HashMap<_, _> = chosen.collect();
    let steps = steps.iter().enumerate().map(|(s, step)| {
        let groups = step.groups.iter().enumerate().map(|(g, group)| {
            let picked = chosen.get(&(s, g)).into_iter().flat_map(|all| all.iter());
            let picked = picked.filter_map(|&idx| {
                let name = group.options.get(idx)?.name.clone();
                Some(Picked { name, idx })
            });
            Group {
                name: group.name.clone(),
                choices: picked.collect(),
            }
        });
        Step {
            name: step.name.clone(),
            groups: groups.collect(),
        }
    });
    steps.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::installer::{Kind, OptionState};
    use serde_json::json;

    fn read(mods: Value, rules: Value) -> Manifest {
        let info = json!({"domainName": "SkyrimSpecialEdition"});
        let all = json!({"info": info, "mods": mods, "modRules": rules});
        Manifest::read(all.to_string().as_bytes()).unwrap()
    }

    #[test]
    fn rules_find_their_mods_by_the_surest_sign() {
        let source = |more: Value| {
            let mut source = json!({"type": "nexus", "logicalFilename": "Main file"});
            source
                .as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            json!({"name": "Mod", "source": source})
        };
        let md5 = "0123456789abcdef0123456789abcdef";
        let mods = json!([
            source(json!({"modId": 1, "fileId": 10, "tag": "one"})),
            source(json!({"modId": 2, "fileId": 20, "md5": md5})),
            source(json!({"modId": 2, "fileId": 21, "logicalFilename": "Patch"})),
            source(json!({"type": "manual", "fileExpression": "By hand"})),
        ]);
        let repo = |page: Value, file: Value| json!({"repo": {"repository": "nexus", "modId": page, "fileId": file}});
        let cases = [
            (json!({"tag": "one", "fileMD5": md5}), Some(0)),
            (json!({"fileMD5": md5.to_uppercase()}), Some(1)),
            (repo(json!("2"), json!("21")), Some(2)),
            (repo(json!(2), json!(21)), Some(2)),
            // Another version of a file on the same page.
            (repo(json!("1"), json!("11")), Some(0)),
            (repo(json!("2"), json!("22")), None),
            (repo(json!("3"), json!("30")), None),
            (json!({"fileExpression": "By hand"}), Some(3)),
            // Three mods have this one.
            (json!({"logicalFileName": "Main file"}), None),
            (json!({"logicalFileName": "Patch"}), Some(2)),
            (json!({}), None),
        ];
        for (reference, expected) in cases {
            let rule = json!([{"type": "before", "source": reference, "reference": {"tag": "one"}},
                              {"type": "after", "source": {"fileMD5": md5}, "reference": reference},
                              {"type": "requires", "source": reference, "reference": {"tag": "one"}},
                              {"type": "conflicts", "source": {"fileMD5": md5}, "reference": reference}]);
            let all = read(mods.clone(), rule);
            // Another file of a page can be another mod.
            let known = expected.filter(|at| *at != 1 && reference["repo"]["fileId"] != "11");
            let clashes: Vec<_> = known.map(|at| (1, at)).into_iter().collect();
            assert_eq!(all.clashes(), clashes, "{reference}");
            let order = all.order();
            let pairs = expected.map(|at| [(at, 0), (at, 1)]).into_iter().flatten();
            let pairs: Vec<_> = pairs.filter(|(a, b)| a != b).collect();
            assert_eq!(order, pairs, "{reference}");
        }
    }

    #[test]
    fn names_choose_in_installers_even_if_they_repeat() {
        let option = |name: &str| OptionState {
            name: name.into(),
            description: String::new(),
            image: None,
            kind: Kind::Optional,
            selected: false,
            locked: false,
            fits: Default::default(),
            lacks: Default::default(),
        };
        let group = |name: &str, rule, options: &[&str]| crate::installer::GroupState {
            name: name.into(),
            rule,
            complete: true,
            options: options.iter().map(|name| option(name)).collect(),
        };
        let step = |name: &str, groups| StepState {
            name: name.into(),
            visible: true,
            groups,
        };
        let steps = [
            step(
                "Page",
                vec![
                    group("Same", Rule::Any, &["a", "b", "a "]),
                    group("Same", Rule::ExactlyOne, &["c", "d"]),
                ],
            ),
            step("Page", vec![group("Other", Rule::Any, &["e"])]),
        ];
        let wanted = json!([
            {"name": "Page", "groups": [
                {"name": "Same", "choices": [{"name": "a", "idx": 2}, {"name": "a", "idx": 7}, {"name": "a", "idx": 0}]},
                {"name": "Same", "choices": []},
                {"name": "New", "choices": [{"name": "f", "idx": 0}]},
            ]},
            {"name": "Page", "groups": [{"name": "Other", "choices": []}]},
        ]);
        let wanted: Vec<Step> = serde_json::from_value(wanted).unwrap();
        let (choices, missing) = choose(&steps, &wanted);
        let found: Vec<_> = choices
            .iter()
            .map(|c| (c.step, c.group, &c.options[..]))
            .collect();
        // The second group needs an option, so its installer decides.
        assert_eq!(found, [(0, 0, &[2, 0][..]), (1, 0, &[])]);
        assert_eq!(missing, ["a", "f"]);

        let shown = serde_json::to_value(describe(&steps, &choices)).unwrap();
        let picked = json!([{"name": "a ", "idx": 2}, {"name": "a", "idx": 0}]);
        assert_eq!(shown[0]["groups"][0]["choices"], picked);
        assert_eq!(
            shown[1],
            json!({"name": "Page", "groups": [{"name": "Other", "choices": []}]})
        );
        assert_eq!(choose(&steps, &describe(&steps, &choices)).0, choices);
    }
}
