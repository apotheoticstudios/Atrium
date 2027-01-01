//! The pages that mods have for dMenu. A JSON file describes them, and an INI file has the values.
use crate::json::short;
use crate::menus::{Look, Menus, Mod, Page, Place, Setting, at, is_wanted, or_empty, save};
use crate::needs::Needs;
use crate::value::{self, Kind};
use crate::{comments, entries, ini, letters, plugins};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

const FOLDER: &str = "dMenu/";
const PLUGINS: &str = "SKSE/Plugins";

#[derive(Default, Deserialize)]
#[serde(default)]
struct Config {
    /// As the game sees it, such as `Data\SKSE\Plugins\Lamp.ini`.
    ini: Option<String>,
    data: Vec<Entry>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Entry {
    r#type: String,
    text: Text,
    ini: At,
    default: Value,
    style: Style,
    options: Vec<String>,
    control: Control,
    /// Those of a group.
    entries: Vec<Entry>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Text {
    name: String,
    desc: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct At {
    section: String,
    id: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Style {
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Control {
    /// How others name it, if it is a checkbox.
    id: String,
    requirements: Vec<Requirement>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Requirement {
    r#type: String,
    id: String,
    value: bool,
}

/// What one of the files has, and what is in its INI file.
struct Found {
    /// From the Data folder.
    ini: String,
    text: String,
    pages: Vec<Page>,
    /// The INI file as the mod brought it, and the one with what the mod starts with.
    brought: [String; 2],
    /// What dMenu writes for the default of each setting, by its ID.
    defaults: HashMap<String, String>,
    /// The checkboxes that other settings need, by the name for that.
    switches: HashMap<String, Needs>,
}

/// `first` has the files as their mods brought them.
pub fn read(
    data: &Path,
    first: Option<&Path>,
    only: Option<&[&str]>,
    menus: &mut Menus,
) -> io::Result<()> {
    for file in entries(&folder(data))? {
        let title = file.file_stem().unwrap_or_default().to_string_lossy();
        let name = format!("{FOLDER}{title}.json");
        let end = file.extension().unwrap_or_default();
        if !end.eq_ignore_ascii_case("json") || !is_wanted(&name, only) {
            continue;
        }
        let Found { ini, pages, .. } = match find(data, first, &file) {
            Ok(found) => found,
            Err(problem) => {
                menus.problems.push(problem);
                continue;
            }
        };
        // The page says more about a setting than the file alone, so it is there only once.
        let is_same = |other: &Mod| ini.eq_ignore_ascii_case(&format!("{PLUGINS}/{}", other.name));
        if let Some(at) = menus.mods.iter().position(is_same) {
            let of_file = &mut menus.mods[at].pages[0].settings;
            let has = |id: &str| {
                let mut all = pages.iter().flat_map(|page| &page.settings);
                all.any(|setting| setting.id.eq_ignore_ascii_case(id))
            };
            of_file.retain(|setting| !has(&setting.id));
            if of_file.is_empty() {
                menus.mods.remove(at);
            }
        }
        if !pages.is_empty() {
            menus.mods.push(Mod {
                name,
                title: title.into_owned(),
                pages,
                file: Some(ini),
                ..Mod::default()
            });
        }
    }
    Ok(())
}

pub fn is_page(name: &str) -> bool {
    let start = name.get(..FOLDER.len());
    start.is_some_and(|start| start.eq_ignore_ascii_case(FOLDER))
}

/// Puts a checked value into the INI file, or the default.
pub fn set(
    data: &Path,
    first: Option<&Path>,
    name: &str,
    id: &str,
    input: Option<&str>,
) -> Result<(), String> {
    let found = find(data, first, &folder(data).join(&name[FOLDER.len()..]))?;
    let mut text = found.text;
    let is_new = text.is_empty();
    for setting in found.pages.iter().flat_map(|page| &page.settings) {
        let is_it = setting.id == id;
        // Without a file, dMenu writes one with all defaults, and the mod can count on that.
        if !is_it && !is_new {
            continue;
        }
        let (key, section) = setting.id.split_once(':').unwrap_or_default();
        let default = &found.defaults[&setting.id];
        let value = match input.filter(|_| is_it) {
            Some(input) => {
                let old = ini::get(&text, section, key).unwrap_or(default);
                written(&setting.kind, input, old, default)
            }
            None => default.clone(),
        };
        let new = ini::set(&text, section, key, Some(&value));
        // Such as a text with a line break, which would end up as another setting.
        if ini::get(&new, section, key) == Some(&value) {
            text = new;
        } else if is_it {
            return Err(format!("{id} cannot have this value."));
        }
    }
    save(&data.join(&found.ini), &text)
}

fn folder(data: &Path) -> PathBuf {
    data.join(PLUGINS).join("dMenu").join("customSettings")
}

fn find(data: &Path, first: Option<&Path>, file: &Path) -> Result<Found, String> {
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let config = fs::read(file).map_err(|e| at(file, e))?;
    let config = letters::read(&config).ok_or(at(file, "It is no text."))?;
    let config: Config =
        serde_json::from_str(config.trim_start_matches('\u{feff}')).map_err(|e| at(file, e))?;
    let ini = match &config.ini {
        Some(ini) => in_data(ini).ok_or(at(
            file,
            format!("Its settings are in {ini}, which is no file of an SKSE plugin."),
        ))?,
        None => format!("{PLUGINS}/dMenu/customSettings/ini/{name}.ini"),
    };
    let brought = first.and_then(|first| fs::read(first.join(&ini)).ok());
    let brought = brought.and_then(|bytes| letters::read(&bytes));
    let there = data.join(&ini);
    let bytes = or_empty(fs::read(&there)).map_err(|e| at(&there, e))?;
    let mut found = Found {
        ini,
        text: letters::read(&bytes).ok_or(at(&there, "It is no text, so it is not shown."))?,
        brought: [brought, plugins::starts_with(&there)].map(Option::unwrap_or_default),
        pages: Vec::new(),
        defaults: HashMap::new(),
        switches: HashMap::new(),
    };
    found.find_switches(&config.data);
    // Some have one group around everything, with the name of the mod.
    let mut all = &config.data;
    let mut needs = Vec::new();
    while let [one] = &all[..]
        && one.is_group()
    {
        needs.extend(found.needs(one));
        all = &one.entries;
    }
    let (groups, others): (Vec<_>, Vec<_>) = all.iter().partition(|entry| entry.is_group());
    found.add("", &others, &needs);
    for group in groups {
        let needs = [&needs[..], &found.needs(group)].concat();
        let entries: Vec<_> = group.entries.iter().collect();
        found.add(&group.text.name, &entries, &needs);
    }
    found.join_short();
    Ok(found)
}

/// From the folder of the game to a place in Data. Nothing outside the folder of the plugins is
/// taken, wherever a page leads.
fn in_data(path: &str) -> Option<String> {
    let mut parts = path.split(['/', '\\']).filter(|part| !part.is_empty());
    for folder in ["Data", "SKSE", "Plugins"] {
        parts
            .next()
            .filter(|part| part.eq_ignore_ascii_case(folder))?;
    }
    let parts: Vec<_> = parts.collect();
    let is_odd = |part: &&str| part.starts_with('.') || part.contains(':');
    let is_ini = parts.last()?.to_lowercase().ends_with(".ini");
    (is_ini && !parts.iter().any(is_odd)).then(|| format!("{PLUGINS}/{}", parts.join("/")))
}

impl Entry {
    fn is_group(&self) -> bool {
        self.r#type == "group"
    }

    /// `None` for groups, buttons and texts that only show something.
    fn kind(&self) -> Option<Kind> {
        let Style { min, max, step } = self.style;
        let names = comments::all_names(&self.text.desc, min, max, step);
        let [min, max, step] = [min, max, step].map(|number| number.map(short));
        Some(match self.r#type.as_str() {
            "checkbox" => Kind::Toggle,
            "slider" => Kind::Slider {
                min,
                max,
                step,
                names,
            },
            "dropdown" => Kind::List {
                options: self.options.clone(),
                labels: self.options.clone(),
                turns: false,
            },
            "textbox" => Kind::Text,
            "color" => Kind::Color,
            "keymap" => Kind::KEY,
            _ => return None,
        })
    }

    /// As dMenu writes it.
    fn default(&self, kind: &Kind) -> String {
        let part = |name| {
            let part = self.default[name].as_f64().unwrap_or_default();
            (part.clamp(0.0, 1.0) * 255.0).round() as u8
        };
        match kind {
            Kind::Toggle => self.default.as_bool().unwrap_or_default().to_string(),
            Kind::Text => self.default.as_str().unwrap_or_default().into(),
            Kind::Color => u32::from_le_bytes(["r", "g", "b", "a"].map(part)).to_string(),
            Kind::Slider { .. } => short(self.default.as_f64().unwrap_or_default()).to_string(),
            _ => self.default.as_i64().unwrap_or_default().to_string(),
        }
    }
}

fn below(group: &str, name: &str) -> String {
    let all = [group, name].into_iter().filter(|one| !one.is_empty());
    all.collect::<Vec<_>>().join(" · ")
}

impl Found {
    fn find_switches(&mut self, entries: &[Entry]) {
        for entry in entries {
            self.find_switches(&entry.entries);
            let Control { id, .. } = &entry.control;
            if !id.is_empty() {
                let of = &entry.ini;
                let on = Needs::On(format!("{}:{}", of.id, of.section));
                self.switches.insert(id.clone(), on);
            }
        }
    }

    /// What must be there for this entry, and for all in it if it is a group.
    fn needs(&self, entry: &Entry) -> Vec<Needs> {
        let needs = entry.control.requirements.iter().map(|one| {
            // A setting of the game, or a checkbox on the page of another mod.
            let known = self
                .switches
                .get(&one.id)
                .filter(|_| one.r#type == "checkbox");
            let on = known.cloned().unwrap_or(Needs::Unknown);
            if one.value { on } else { on.not() }
        });
        needs.collect()
    }

    /// The game has everything on one page. Here a mod has several only if they are long.
    fn join_short(&mut self) {
        let all: usize = self.pages.iter().map(|page| page.settings.len()).sum();
        if self.pages.len() < 2 || all > self.pages.len() * 12 {
            return;
        }
        let mut settings = Vec::new();
        for page in self.pages.drain(..) {
            for mut one in page.settings {
                one.group = below(&page.title, &one.group);
                settings.push(one);
            }
        }
        self.pages.push(Page {
            title: String::new(),
            settings,
        });
    }

    fn add(&mut self, title: &str, entries: &[&Entry], needs: &[Needs]) {
        let mut settings = Vec::new();
        self.collect(entries.iter().copied(), "", needs, &mut settings);
        if !settings.is_empty() {
            self.pages.push(Page {
                title: title.into(),
                settings,
            });
        }
    }

    fn collect<'a>(
        &mut self,
        entries: impl IntoIterator<Item = &'a Entry>,
        group: &str,
        needs: &[Needs],
        settings: &mut Vec<Setting>,
    ) {
        // What is in a group itself comes before the groups in it, so its headline is there once.
        let (groups, own): (Vec<_>, Vec<_>) = entries.into_iter().partition(|one| one.is_group());
        for entry in own.into_iter().chain(groups) {
            let needs = [needs, &self.needs(entry)].concat();
            let name = &entry.text.name;
            if entry.is_group() {
                self.collect(&entry.entries, &below(group, name), &needs, settings);
                continue;
            }
            let At { section, id: key } = &entry.ini;
            let id = format!("{key}:{section}");
            let is_odd = section.is_empty() || key.is_empty() || key.contains(':');
            let Some(kind) = entry.kind().filter(|_| !is_odd) else {
                continue;
            };
            // The same one can be on two pages.
            if self.defaults.contains_key(&id) {
                continue;
            }
            let mut brought = self.brought.iter();
            let brought = brought.find_map(|text| ini::get(text, section, key));
            let default = brought.map_or_else(|| entry.default(&kind), str::to_owned);
            let value = ini::get(&self.text, section, key).unwrap_or(&default);
            let (value, of_default) = (shown(&kind, value), shown(&kind, &default));
            self.defaults.insert(id.clone(), default);
            settings.push(Setting {
                needs: Needs::all(needs).told(&id),
                look: Look::default(),
                id,
                group: group.into(),
                title: name.clone(),
                help: entry.text.desc.clone(),
                place: Place::Plugin,
                kind,
                value,
                default: of_default,
                missing: false,
                kept: None,
                failed: None,
                why: None,
            });
        }
    }
}

/// What dMenu makes of a text in the file.
fn shown(kind: &Kind, text: &str) -> Value {
    match kind {
        Kind::Toggle => (text == "true").into(),
        Kind::Color => {
            let color = text.parse::<u32>().ok().map(u32::to_le_bytes);
            color
                .map(|[red, green, blue, _]| format!("#{red:02x}{green:02x}{blue:02x}"))
                .into()
        }
        Kind::Slider { .. } => {
            let number = value::read(kind, "f", text).as_f64();
            short(number.unwrap_or_default()).into()
        }
        _ => value::read(kind, typed(kind), text),
    }
}

/// How the first letter of a name says what a value is.
pub fn typed(kind: &Kind) -> &'static str {
    match kind {
        Kind::Toggle => "b",
        Kind::Slider { .. } => "f",
        Kind::Text => "s",
        Kind::Color => "r",
        _ => "i",
    }
}

/// A checked value in the way in which dMenu writes it.
fn written(kind: &Kind, input: &str, old: &str, default: &str) -> String {
    match kind {
        Kind::Toggle => (input == "1").to_string(),
        // 0 is no key there.
        Kind::Key { .. } if input == "-1" => "0".into(),
        Kind::Color => {
            let mut parts = input
                .split(',')
                .map(|part| part.parse().unwrap_or_default());
            // How much is seen through it stays.
            let old: Option<u32> = old.parse().or(default.parse()).ok();
            let [.., through] = old.unwrap_or(u32::MAX).to_le_bytes();
            let mut part = || parts.next().unwrap_or_default();
            u32::from_le_bytes([part(), part(), part(), through]).to_string()
        }
        _ => input.into(),
    }
}
