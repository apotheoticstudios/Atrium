//! The menus of MCM Helper with all their settings, and changing one of them.
use crate::needs::{Groups, Needs};
use crate::texts::{self, Texts};
use crate::value::{self, Kind};
use crate::{dmenu, entries, ini, json, keys, plugins, saves};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::{fs, io};

#[derive(Serialize)]
pub struct Menus {
    pub mods: Vec<Mod>,
    /// The keys that Skyrim uses itself.
    game: Vec<keys::Use>,
    /// Files that cannot be read, and why.
    pub problems: Vec<String>,
    /// Absent if our part in the game is neither here nor in this Data folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saves: Option<saves::Saves>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mod {
    pub name: String,
    pub title: String,
    pub pages: Vec<Page>,
    /// Where its settings are, from the Data folder, if the name does not say it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The user leaves it as each save has it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub left_out: bool,
    /// It did not answer in the game, so nothing was set and there can be more settings.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
}

#[derive(Serialize)]
pub struct Page {
    /// Empty for the page that a menu starts with.
    pub title: String,
    pub settings: Vec<Setting>,
}

#[derive(Serialize)]
pub struct Setting {
    pub id: String,
    /// The headline above it.
    pub group: String,
    pub title: String,
    pub help: String,
    pub place: Place,
    #[serde(flatten)]
    pub kind: Kind,
    /// Null if it is not known.
    pub value: Value,
    pub default: Value,
    /// Only the file of the mod has it, such as after an update. The one in Data does not.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
    /// Whether it is set in every save, for what the user changed in a menu that keeps it in the save.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<bool>,
    /// Why it could not be set the last time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<&'static str>,
    /// Why only the game can change it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<&'static str>,
    /// What must be on or off for it to count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs: Option<Needs>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    /// The INI file of the mod. It counts for all saves.
    File,
    /// The file for the hotkeys of all mods. It counts for all saves too.
    Hotkeys,
    /// The file of an SKSE plugin. It counts for all saves too, and its default is not known.
    Plugin,
    /// In the save. Our part in the game sets it in every save.
    Save,
    /// In the save or in a script. It can only be changed in the game.
    Game,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    display_name: String,
    #[serde(default)]
    content: Vec<Control>,
    #[serde(default)]
    pages: Vec<ConfigPage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConfigPage {
    page_display_name: String,
    #[serde(default)]
    content: Vec<Control>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Control {
    r#type: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    help: String,
    #[serde(default)]
    value_options: Options,
    #[serde(default)]
    group_control: Value,
    #[serde(default)]
    group_condition: Value,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Options {
    source_type: String,
    property_name: String,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
    options: Vec<String>,
}

/// The game refuses this file if it has anything else in it.
#[derive(Deserialize, Serialize)]
struct Hotkeys {
    version: u32,
    keybinds: Vec<Hotkey>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Hotkey {
    keycode: i64,
    mod_name: String,
    id: String,
}

impl Menus {
    /// For a change, it is enough to read `only` one mod, and no texts.
    pub fn read(data: &Path, first: Option<&Path>, only: Option<&str>) -> io::Result<Self> {
        let mut menus = Self {
            mods: Vec::new(),
            game: Vec::new(),
            problems: Vec::new(),
            saves: None,
        };
        let texts = match only {
            None => {
                menus.game = keys::read(data, &mut menus.problems);
                Texts::read(data)?
            }
            Some(_) => Texts::default(),
        };
        let hotkeys = Hotkeys::read(data).unwrap_or_else(|problem| {
            menus.problems.push(problem);
            Hotkeys::new()
        });
        let first_hotkeys = first.and_then(|first| Hotkeys::read(first).ok());
        for folder in entries(&data.join("MCM").join("Config"))? {
            let file = folder.join("config.json");
            let name = folder
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if !is_wanted(&name, only) || !file.is_file() {
                continue;
            }
            let config: Config = match serde_json::from_slice(&fs::read(&file)?) {
                Ok(config) => config,
                Err(e) => {
                    menus.problems.push(format!("{}: {e}", file.display()));
                    continue;
                }
            };
            let reader = Reader {
                defaults: text(&folder.join("settings.ini"))?,
                user: text(&user_file(data, &name))?,
                texts: &texts,
                hotkeys: &hotkeys,
                first: match first {
                    Some(first) => text(&user_file(first, &name))?,
                    None => String::new(),
                },
                first_hotkeys: first_hotkeys.as_ref(),
                name: &name,
            };
            let mut pages = vec![reader.page("", &config.content)];
            pages.extend(
                config
                    .pages
                    .iter()
                    .map(|p| reader.page(&p.page_display_name, &p.content)),
            );
            pages.retain(|page| !page.settings.is_empty());
            let title = texts.translate(&name, &config.display_name);
            let is_unknown = texts::is_unknown(&config.display_name, &title);
            menus.mods.push(Mod {
                title: if is_unknown { name.clone() } else { title },
                pages,
                name,
                ..Mod::default()
            });
        }
        plugins::read(data, first, only, &mut menus)?;
        json::read(data, first, only, &mut menus);
        dmenu::read(data, first, only, &mut menus)?;
        saves::read(data, first, only, &texts, &mut menus);
        Ok(menus)
    }

    /// Whether our part in the game sets this one in every save, or all of a mod if there is no
    /// setting, or anything if there is no mod.
    pub fn keep(&self, data: &Path, mod_name: &str, id: &str, on: bool) -> Result<(), String> {
        if mod_name.is_empty() {
            return saves::keep(data, "", "", on);
        }
        let found = self.mods.iter().find(|found| {
            let mut settings = found.pages.iter().flat_map(|page| &page.settings);
            is_wanted(&found.name, Some(mod_name))
                && settings
                    .any(|setting| setting.kept.is_some() && setting.id == id || id.is_empty())
        });
        let found = found.ok_or(format!("There is nothing to keep of {mod_name}."))?;
        saves::keep(data, &found.name, id, on)
    }

    /// Sets a value, or goes back to the default of the mod.
    pub fn set(
        &self,
        data: &Path,
        first: Option<&Path>,
        mod_name: &str,
        id: &str,
        input: Option<&str>,
    ) -> Result<(), String> {
        let found = self
            .mods
            .iter()
            .find(|m| is_wanted(&m.name, Some(mod_name)));
        let found = found.ok_or(format!("There is no menu of {mod_name}."))?;
        let mut settings = found.pages.iter().flat_map(|page| &page.settings);
        let setting = settings.find(|setting| setting.id == id);
        let setting = setting.ok_or(format!("{} has no setting {id}.", found.name))?;
        let (typed, shown) = match setting.place {
            Place::Game => return Err(format!("{id} can only be changed in the game.")),
            Place::Save => (saves::typed(&setting.kind), &*setting.title),
            Place::Plugin if dmenu::is_page(&found.name) => (dmenu::typed(&setting.kind), id),
            // The names there say nothing about the type.
            Place::Plugin => ("", id),
            _ => (id, id),
        };
        let input = input
            .map(|input| value::write(&setting.kind, typed, input))
            .transpose();
        let input = input.map_err(|what| format!("{shown} must be {what}."))?;
        match setting.place {
            Place::Game => unreachable!(),
            Place::Save => saves::set(data, first, &found.name, setting, input.as_deref()),
            Place::Plugin if dmenu::is_page(&found.name) => {
                dmenu::set(data, first, &found.name, id, input.as_deref())
            }
            Place::Plugin => {
                let input = input.ok_or(format!("The default of {id} is not known."))?;
                if json::is_json(&found.name) {
                    return json::set(data, &found.name, id, &input);
                }
                if let Some(first) = first.filter(|_| setting.missing) {
                    plugins::add(data, first, &found.name)?;
                }
                plugins::set(data, &found.name, setting, &input)
            }
            Place::Hotkeys => {
                let mut hotkeys = Hotkeys::read(data)?;
                let first = first.and_then(|first| Hotkeys::read(first).ok());
                let first = first.and_then(|first| first.key(&found.name, id));
                hotkeys
                    .keybinds
                    .retain(|key| key.mod_name != found.name || key.id != id);
                if let Some(key) = input.and_then(|key| key.parse().ok()).or(first) {
                    let (mod_name, id) = (found.name.clone(), id.to_owned());
                    hotkeys.keybinds.push(Hotkey {
                        keycode: key,
                        mod_name,
                        id,
                    });
                }
                let text = serde_json::to_string_pretty(&hotkeys).map_err(|e| e.to_string())?;
                save(&hotkeys_file(data), &text)
            }
            Place::File => {
                let file = user_file(data, &found.name);
                let bytes = or_empty(fs::read(&file)).map_err(|e| at(&file, e))?;
                let old = String::from_utf8(bytes);
                let old = old.map_err(|_| at(&file, "It is not UTF-8 and was not changed."))?;
                let (key, section) = id.split_once(':').unwrap_or((id, ""));
                let first = first.map(|first| text(&user_file(first, &found.name)));
                let first = first.transpose().map_err(|e| e.to_string())?;
                let first = first.as_ref().and_then(|text| ini::get(text, section, key));
                let input = input.as_deref().or(first);
                let new = ini::set(&old, section, key, input);
                // Such as a text with a line break, which would end up as another setting.
                if ini::get(&new, section, key) != input {
                    return Err(format!("{id} cannot have this value."));
                }
                save(&file, &new)
            }
        }
    }
}

pub fn is_wanted(name: &str, only: Option<&str>) -> bool {
    only.is_none_or(|only| only.eq_ignore_ascii_case(name))
}

struct Reader<'a> {
    defaults: String,
    user: String,
    /// What a mod brought in the place of the last one, such as one with the settings of a list.
    first: String,
    first_hotkeys: Option<&'a Hotkeys>,
    texts: &'a Texts,
    hotkeys: &'a Hotkeys,
    name: &'a str,
}

impl Reader<'_> {
    fn page(&self, title: &str, controls: &[Control]) -> Page {
        let mut group = String::new();
        let mut settings = Vec::new();
        let switches = controls.iter().filter(|control| control.is_switch());
        let groups = switches.filter_map(|control| {
            let group = control.group_control.as_u64().filter(|group| *group > 0)?;
            // A hidden one is often what a script found out, such as whether another mod is there.
            let is_known = control.r#type == "toggle" && place(control) == Place::File;
            let on = Needs::On(control.id.clone());
            let on = if is_known { on } else { Needs::Unknown };
            Some((group, on))
        });
        let groups = groups.collect();
        for control in controls {
            if control.r#type == "header" {
                group = self.texts.translate(self.name, &control.text);
            } else if let Some(kind) = self.kind(control) {
                settings.push(self.setting(control, kind, &group, &groups));
            }
        }
        Page {
            title: self.texts.translate(self.name, title),
            settings,
        }
    }

    /// `None` for what is no setting: headlines, buttons and texts that only show something.
    fn kind(&self, control: &Control) -> Option<Kind> {
        let Options { min, max, step, .. } = control.value_options;
        let options = &control.value_options.options;
        let label = |text: &String| self.texts.translate(self.name, text);
        Some(match control.r#type.as_str() {
            "toggle" => Kind::Toggle,
            "slider" => Kind::Slider { min, max, step },
            "stepper" | "enum" | "menu" => Kind::List {
                options: options.clone(),
                labels: options.iter().map(label).collect(),
            },
            "color" => Kind::Color,
            "keymap" => Kind::Key,
            "input" => Kind::Text,
            _ => return None,
        })
    }

    fn help(&self, text: &str) -> String {
        let help = self.texts.translate(self.name, text);
        if texts::is_unknown(text, &help) {
            return String::new();
        }
        // As SkyUI does it.
        help.replace(r"\n", "\n").replace(r"\t", "\t")
    }

    fn setting(&self, control: &Control, kind: Kind, group: &str, groups: &Groups) -> Setting {
        let id = &control.id;
        let place = place(control);
        let (key, section) = id.split_once(':').unwrap_or((id, ""));
        let read = |file| ini::get(file, section, key).map(|text| value::read(&kind, id, text));
        let (value, default) = match place {
            Place::File => {
                let default = read(&self.defaults);
                let first = read(&self.first).or(default.clone());
                (read(&self.user).or(default), first)
            }
            Place::Hotkeys => {
                let key = |all: &Hotkeys| all.key(self.name, id).unwrap_or_default().into();
                let first = self.first_hotkeys.map_or(0.into(), key);
                (Some(key(self.hotkeys)), Some(first))
            }
            Place::Plugin | Place::Save | Place::Game => (None, None),
        };
        Setting {
            id: id.clone(),
            group: group.to_owned(),
            title: self.texts.translate(self.name, &control.text),
            help: self.help(&control.help),
            place,
            value: value.unwrap_or_default(),
            default: default.unwrap_or_default(),
            missing: false,
            kept: None,
            failed: None,
            why: (place == Place::Game).then_some("The mod keeps it in the save, not in a file."),
            needs: match &control.group_condition {
                Value::Null => None,
                condition => Needs::read(condition, groups).told(id),
            },
            kind,
        }
    }
}

impl Control {
    fn is_switch(&self) -> bool {
        ["toggle", "hiddenToggle"].contains(&&*self.r#type)
    }
}

fn place(control: &Control) -> Place {
    let Options {
        source_type,
        property_name,
        ..
    } = &control.value_options;
    let text = matches!(control.r#type.as_str(), "menu" | "input");
    let in_file = source_type.starts_with("ModSetting") || text && source_type.is_empty();
    if !property_name.is_empty() {
        Place::Game
    } else if in_file && control.id.contains(':') && value::has_type(&control.id) {
        Place::File
    } else if control.r#type == "keymap" && source_type.is_empty() && !control.id.is_empty() {
        Place::Hotkeys
    } else {
        Place::Game
    }
}

impl Hotkeys {
    fn new() -> Self {
        // MCM Helper refuses a file from a newer version than itself. 13 is the first with menus
        // of today.
        Self {
            version: 13,
            keybinds: Vec::new(),
        }
    }

    fn read(data: &Path) -> Result<Self, String> {
        let file = hotkeys_file(data);
        let text = or_empty(fs::read(&file)).map_err(|e| at(&file, e))?;
        if text.is_empty() {
            return Ok(Self::new());
        }
        serde_json::from_slice(&text).map_err(|e| at(&file, e))
    }

    fn key(&self, mod_name: &str, id: &str) -> Option<i64> {
        let mut keys = self.keybinds.iter().rev();
        let key = keys.find(|key| key.mod_name == mod_name && key.id == id);
        key.map(|key| key.keycode)
    }
}

fn user_file(data: &Path, name: &str) -> PathBuf {
    data.join("MCM")
        .join("Settings")
        .join(format!("{name}.ini"))
}

fn hotkeys_file(data: &Path) -> PathBuf {
    data.join("MCM").join("Settings").join("keybinds.json")
}

fn text(file: &Path) -> io::Result<String> {
    Ok(String::from_utf8_lossy(&or_empty(fs::read(file))?).into_owned())
}

pub fn or_empty(result: io::Result<Vec<u8>>) -> io::Result<Vec<u8>> {
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        other => other,
    }
}

pub fn at(file: &Path, problem: impl std::fmt::Display) -> String {
    format!("{}: {problem}", file.display())
}

/// Puts a new file in the place of the old one. The old one can be a link to the library of
/// Atrium, and writing into it would change the mod there too. It also is never half written.
pub fn save(file: &Path, text: &str) -> Result<(), String> {
    let new = file.with_extension("atrium-new");
    let folder = file.parent().unwrap_or(file);
    let saved = fs::create_dir_all(folder)
        .and_then(|()| fs::write(&new, text))
        .and_then(|()| fs::rename(&new, file));
    saved.map_err(|e| {
        let _ = fs::remove_file(&new);
        at(file, e)
    })
}
