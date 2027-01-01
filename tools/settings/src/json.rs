//! The settings files of SKSE plugins that are JSON. A change replaces one value, and every
//! other byte stays.
use crate::chords::{self, Form, from_windows};
use crate::menus::{Look, Menus, Mod, Page, Place, Setting, at, is_wanted, save};
use crate::value::Kind;
use crate::{comments, letters, plugins, presets};
use serde_json::{Value, value::RawValue};
use std::collections::BTreeMap;
use std::mem::discriminant;
use std::ops::Range;
use std::path::Path;
use std::{fs, io};

/// These have settings, whatever else is there. Most others are rules and data, and look the same, so
/// they must belong to a plugin by their name.
const KNOWN: [(&str, &str); 5] = [
    (SHADERS, "Community Shaders"),
    ("hdtSkinnedMeshConfigs/userConfigs.json", "FSMP"),
    ("QuickLootIE/DefaultConfig.json", "QuickLoot IE"),
    ("SmoothCam.json", "SmoothCam"),
    (MODEX, "Modex"),
];
const MODEX: &str = "Interface/Modex/user/settings.json";
/// These files only have what somebody changed. The others are in the file behind them, which an
/// update replaces, so nothing is written there.
const BELOW: [(&str, &str); 1] = [(
    "hdtSkinnedMeshConfigs/userConfigs.json",
    "hdtSkinnedMeshConfigs/configs.json",
)];
/// No plugin has so many settings in one file. Then it is data.
const MANY: usize = 300;
const SHADERS: &str = "CommunityShaders/SettingsUser.json";
/// Community Shaders writes this file at its first start and lays the one of the user over it, as its
/// `State.cpp` says. So nobody changes it, and it has the defaults.
const SHADERS_AT_FIRST: &str = "CommunityShaders/SettingsDefault.json";

/// A setting, and what stands for it in the file.
struct Line<'a> {
    /// The first object that it is in.
    page: String,
    setting: Setting,
    raw: &'a str,
}

/// `first` has the files as their mods brought them.
pub fn read(data: &Path, first: Option<&Path>, only: Option<&[&str]>, menus: &mut Menus) {
    let known = KNOWN.map(|(name, title)| (name.to_owned(), title.to_owned()));
    let shared = presets::folders(&plugins::path(data, ""));
    for (name, title) in known.into_iter().chain(others(data)) {
        let name = &*name;
        if !is_wanted(name, only) {
            continue;
        }
        let of_mod = match (first, below(name)) {
            (Some(first), _) => settings(first, name),
            (None, Some(below)) => settings(data, below),
            (None, None) => Ok(Vec::new()),
        };
        let mut of_mod = of_mod.unwrap_or_default();
        if name == SHADERS && of_mod.is_empty() {
            of_mod = of_files(data, name, [SHADERS_AT_FIRST]).unwrap_or_default();
        }
        let is_fine = !of_mod.is_empty() && (is_known(name) || of_mod.len() <= MANY);
        let lines = match settings(data, name) {
            Ok(lines) if lines.is_empty() && is_empty(data, name) => {
                Err(at(&plugins::path(data, name), plugins::EMPTY))
            }
            lines => lines,
        };
        let mut lines = match lines {
            Ok(lines) => lines,
            Err(problem) if is_fine => {
                menus.mods.push(Mod {
                    name: name.into(),
                    title,
                    damaged: Some(problem),
                    ..Mod::default()
                });
                continue;
            }
            Err(problem) => {
                // Others can be something else than settings.
                if is_known(name) {
                    menus.problems.push(problem);
                }
                Vec::new()
            }
        };
        if !is_known(name) && lines.len() > MANY {
            continue;
        }
        for (_, setting) in lines.iter_mut().chain(&mut of_mod) {
            // Community Shaders has many switches that are 0 or 1.
            let can_be_switch = matches!(setting.kind, Kind::Number { .. })
                && matches!(setting.value.as_i64(), Some(0 | 1));
            if !is_known(name) || name == SHADERS && can_be_switch {
                comments::explain(setting, None);
            }
        }
        if name == MODEX {
            note_held(&mut lines);
        }
        let of_mod = of_mod.into_iter().map(|(_, one)| (one.id, one.value));
        let mut defaults: BTreeMap<_, _> = of_mod.collect();
        let mut pages: Vec<Page> = Vec::new();
        for (page, mut setting) in lines {
            let page = words(&page);
            setting.default = defaults.remove(&setting.id).unwrap_or_default();
            match pages.iter_mut().find(|old| old.title == page) {
                Some(old) => old.settings.push(setting),
                None => pages.push(Page {
                    title: page,
                    settings: vec![setting],
                }),
            }
        }
        // Those that are in no object come first, also in a page, where they would be below the
        // headline of others.
        pages.sort_by_key(|page| !page.title.is_empty());
        for page in &mut pages {
            let mut groups = vec![String::new()];
            for one in &page.settings {
                if !groups.contains(&one.group) {
                    groups.push(one.group.clone());
                }
            }
            page.settings
                .sort_by_cached_key(|one| groups.iter().position(|group| *group == one.group));
        }
        if !pages.is_empty() {
            let presets = presets::read(&plugins::path(data, name), &shared, &pages, |file| {
                let text = fs::read(file).ok().and_then(|bytes| letters::read(&bytes));
                let text = without_comments(&text.unwrap_or_default());
                let lines = self::lines(name, &text).unwrap_or_default();
                lines.into_iter().map(|line| line.setting).collect()
            });
            menus.mods.push(Mod {
                name: name.into(),
                presets,
                title,
                pages,
                partly: name == SHADERS
                    && text(data, name)
                        .is_ok_and(|text| is_new(&without_comments(&text.unwrap_or_default()))),
                ..Mod::default()
            });
        }
    }
}

/// Community Shaders leaves out what is as it comes since version 2, and has keys that are held.
fn is_new(text: &str) -> bool {
    let all: Value = serde_json::from_str(text).unwrap_or_default();
    let version = all["Version"].as_str().unwrap_or_default();
    let first = version.split(['-', '.']).next().unwrap_or_default();
    first.parse::<u32>().is_ok_and(|first| first >= 2)
}

/// Modex has what is held with its key in another setting, as the number of that key.
fn note_held(lines: &mut [(String, Setting)]) {
    const HELD: [(i64, &str); 7] = [
        (0, "Nothing"),
        (42, "Left Shift"),
        (54, "Right Shift"),
        (29, "Left Ctrl"),
        (157, "Right Ctrl"),
        (56, "Left Alt"),
        (184, "Right Alt"),
    ];
    for (_, setting) in lines {
        match (&*setting.id, &mut setting.kind) {
            ("Open Menu Keybind", _) => {
                let keys = HELD[1..].iter().map(|(key, _)| (*key, *key)).collect();
                setting.look.with = vec![("Open Menu Modifier".into(), keys)];
            }
            ("Open Menu Modifier", Kind::Number { names, .. }) => {
                *names = HELD.map(|(key, name)| (key, name.into())).to_vec();
            }
            _ => (),
        }
    }
}

fn is_empty(data: &Path, name: &str) -> bool {
    text(data, name).is_ok_and(|text| text.is_some_and(|text| text.trim().is_empty()))
}

fn is_known(name: &str) -> bool {
    KNOWN
        .iter()
        .any(|(known, _)| known.eq_ignore_ascii_case(name))
}

fn below(name: &str) -> Option<&'static str> {
    let mut all = BELOW.iter();
    all.find(|(own, _)| *own == name).map(|(_, below)| *below)
}

/// All settings of a file with their pages, also those that only the one behind it has.
fn settings(data: &Path, name: &str) -> Result<Vec<(String, Setting)>, String> {
    of_files(data, name, below(name).into_iter().chain([name]))
}

/// The settings of `name` as these files have them. A later one wins.
fn of_files<'a>(
    data: &Path,
    name: &str,
    files: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<(String, Setting)>, String> {
    let mut all: Vec<(String, Setting)> = Vec::new();
    for part in files {
        let Some(old) = text(data, part)? else {
            continue;
        };
        let plain = without_comments(&old);
        // It can be something else than settings, such as a list.
        if !is_known(name) && !plain.trim_start().starts_with('{') {
            continue;
        }
        let lines =
            lines(name, &plain).map_err(|problem| at(&plugins::path(data, part), problem))?;
        for mut line in lines {
            let start = line.raw.as_ptr() as usize - plain.as_ptr() as usize;
            line.setting.help = remarks(&old, start, start + line.raw.len());
            match all.iter_mut().find(|(_, one)| one.id == line.setting.id) {
                Some((_, one)) => {
                    // 1 in the file somebody changed can stand for 1.0.
                    if discriminant(&one.kind) != discriminant(&line.setting.kind) {
                        one.kind = line.setting.kind;
                    }
                    one.value = line.setting.value;
                }
                None => all.push((line.page, line.setting)),
            }
        }
    }
    Ok(all)
}

/// The same text with spaces for its comments, so that each value is where it was. JSON has none,
/// but many plugins allow them.
fn without_comments(text: &str) -> String {
    let mut plain = text.as_bytes().to_vec();
    if text.starts_with('\u{feff}') {
        plain[..3].fill(b' ');
    }
    let (mut at, mut is_text) = (0, false);
    while at < plain.len() {
        let end = match &text.as_bytes()[at..] {
            [b'\\', ..] if is_text => at + 2,
            [b'"', ..] => {
                is_text = !is_text;
                at + 1
            }
            [b'/', next @ (b'/' | b'*'), ..] if !is_text => {
                let end = if *next == b'/' { "\n" } else { "*/" };
                let length = text[at + 2..].find(end);
                let end = length.map_or(plain.len(), |length| at + 2 + length + end.len() - 1);
                let is_seen = |byte: &&mut u8| !byte.is_ascii_whitespace();
                let last = end + usize::from(*next == b'*' && end < plain.len());
                plain[at..last]
                    .iter_mut()
                    .filter(is_seen)
                    .for_each(|b| *b = b' ');
                last
            }
            _ => at + 1,
        };
        at = end;
    }
    String::from_utf8(plain).unwrap_or_default()
}

/// The comments in the lines above a value and behind it.
fn remarks(text: &str, start: usize, end: usize) -> String {
    let line = text[..start].rfind('\n').map_or(0, |at| at + 1);
    let above = text[..line].lines().rev().map(str::trim);
    let mut all: Vec<_> = above.take_while(|line| line.starts_with("//")).collect();
    all.reverse();
    let behind = text[end..].lines().next().unwrap_or_default();
    all.extend(behind.split_once("//").map(|(_, remark)| remark));
    let all: Vec<_> = all
        .iter()
        .map(|line| line.trim_matches(['/', ' ']))
        .collect();
    all.join("\n").trim().into()
}

/// The files of other plugins, each with its title.
fn others(data: &Path) -> Vec<(String, String)> {
    let folder = data.join("SKSE").join("Plugins");
    let files = plugins::of_plugin(data, data, &["json"]).unwrap_or_default();
    let names = files.iter().filter_map(|file| {
        let name = file
            .strip_prefix(&folder)
            .ok()?
            .to_string_lossy()
            .replace('\\', "/");
        let is_other = !is_known(&name) && !name.eq_ignore_ascii_case(SHADERS_AT_FIRST);
        is_other.then(|| (name.clone(), plugins::title(&name)))
    });
    names.collect()
}

pub fn is_json(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, end)| end.eq_ignore_ascii_case("json"))
}

/// Puts a checked value into the file.
pub fn set(data: &Path, name: &str, id: &str, input: &str) -> Result<(), String> {
    let file = plugins::path(data, name);
    let all = settings(data, name)?;
    let setting = all.iter().find(|(_, setting)| setting.id == id);
    let (_, setting) = setting.ok_or(at(&file, format!("It has no setting {id}.")))?;
    let new = match setting.kind {
        Kind::Toggle => (input == "1").to_string(),
        // Whether it can have a part behind the point is seen from the old one.
        Kind::Number { whole: false, .. } if !input.contains('.') => format!("{input}.0"),
        // A key as `"0x2A"`.
        Kind::Text
            if setting
                .value
                .as_str()
                .is_some_and(|old| comments::code(old).is_some()) =>
        {
            let code = input.parse::<u32>().map(|code| format!("0x{code:02X}"));
            Value::from(code.unwrap_or(input.into())).to_string()
        }
        Kind::Text => Value::from(input).to_string(),
        _ => input.into(),
    };
    let old = text(data, name)?.unwrap_or("{}\n".into());
    let (place, new) =
        change(&without_comments(&old), id, &new, 0).map_err(|problem| at(&file, problem))?;
    save(
        &file,
        &[&old[..place.start], &new, &old[place.end..]].concat(),
    )
}

/// Where a value goes, and what: only the value, or all that is missing around it too.
fn change(text: &str, id: &str, new: &str, depth: usize) -> Result<(Range<usize>, String), String> {
    let inside: BTreeMap<String, &RawValue> =
        serde_json::from_str(text).map_err(|e| e.to_string())?;
    let place = |raw: &RawValue| {
        let start = raw.get().as_ptr() as usize - text.as_ptr() as usize;
        start..start + raw.get().len()
    };
    if let Some(raw) = inside.get(id) {
        return Ok((place(raw), new.into()));
    }
    // A name can have a `/` too.
    let within = inside.iter().filter_map(|(name, raw)| {
        let rest = id.strip_prefix(name.as_str())?.strip_prefix('/')?;
        raw.get().starts_with('{').then_some((*raw, rest))
    });
    let within = within.min_by_key(|(_, rest)| rest.len());
    if let Some((raw, rest)) = within {
        let start = place(raw).start;
        let (at, new) = change(raw.get(), rest, new, depth + 1)?;
        return Ok((start + at.start..start + at.end, new));
    }
    let line = |depth| format!("\n{}", "  ".repeat(depth));
    let names: Vec<_> = id.split('/').map(Value::from).collect();
    let mut all = format!("{}: {new}", names[names.len() - 1]);
    for (at, name) in names.iter().enumerate().rev().skip(1) {
        let (above, below) = (line(depth + at + 1), line(depth + at + 2));
        all = format!("{name}: {{{below}{all}{above}}}");
    }
    let last = inside.values().map(|raw| place(raw).end).max();
    Ok(match last {
        Some(last) => (last..last, format!(",{}{all}", line(depth + 1))),
        None => {
            let start = text.find('{').map_or(0, |at| at + 1);
            (
                start..start,
                format!("{}{all}{}", line(depth + 1), line(depth)),
            )
        }
    })
}

fn text(data: &Path, name: &str) -> Result<Option<String>, String> {
    let file = plugins::path(data, name);
    match fs::read(&file) {
        Ok(bytes) => letters::read(&bytes)
            .map(Some)
            .ok_or(at(&file, "It is no text, so it is not shown.")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(at(&file, e)),
    }
}

fn lines<'a>(name: &str, text: &'a str) -> Result<Vec<Line<'a>>, String> {
    let mut all = Vec::new();
    collect(name, text, &[], is_new(text), &mut all)?;
    // As in the file.
    all.sort_by_key(|line| line.raw.as_ptr());
    // `a/b` can be a name too. Then nobody can say which one is meant.
    let ids: Vec<_> = all.iter().map(|line| line.setting.id.clone()).collect();
    all.retain(|line| ids.iter().filter(|id| **id == line.setting.id).count() == 1);
    Ok(all)
}

/// Goes through an object and those in it. Lists stay out.
fn collect<'a>(
    name: &str,
    text: &'a str,
    above: &[&str],
    is_new: bool,
    all: &mut Vec<Line<'a>>,
) -> Result<(), String> {
    let inside: BTreeMap<String, &RawValue> =
        serde_json::from_str(text).map_err(|e| e.to_string())?;
    for (key, raw) in &inside {
        if comments::is_mark(key) {
            continue;
        }
        let raw = raw.get();
        let place = [above, &[key]].concat();
        if raw.starts_with('{') {
            collect(name, raw, &place, is_new, all)?;
            continue;
        }
        let value: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let Some((kind, value)) = kind(name, &place, value, is_new) else {
            continue;
        };
        // Beside others, `data` says nothing.
        let named = above.iter().skip(1).filter(|name| **name != "data");
        let groups: Vec<_> = named.map(|name| words(name)).collect();
        all.push(Line {
            raw,
            page: above.first().copied().unwrap_or_default().into(),
            setting: Setting {
                id: place.join("/"),
                group: groups.join(" · "),
                title: key.clone(),
                help: String::new(),
                place: Place::Plugin,
                kind,
                value,
                default: Value::Null,
                missing: false,
                kept: None,
                failed: None,
                why: None,
                needs: None,
                look: Look::default(),
            },
        });
    }
    Ok(())
}

/// `faceToFace` as "Face to face". What has a space stays.
fn words(name: &str) -> String {
    let mut words = String::new();
    let letters: Vec<_> = name.chars().collect();
    for (at, letter) in letters.iter().enumerate() {
        let is_small = |at: usize| letters.get(at).is_some_and(|c| c.is_lowercase());
        if at == 0 {
            words.extend(letter.to_uppercase());
        } else if letter.is_uppercase()
            && (is_small(at - 1) || is_small(at + 1))
            && !name.contains(' ')
        {
            words.push(' ');
            if is_small(at + 1) {
                words.extend(letter.to_lowercase());
            } else {
                words.push(*letter);
            }
        } else if matches!(letter, '-' | '_') && !name.contains(' ') {
            words.push(' ');
        } else {
            words.push(*letter);
        }
    }
    words
}

fn kind(name: &str, place: &[&str], value: Value, is_new: bool) -> Option<(Kind, Value)> {
    let has_many = is_new && name == SHADERS;
    Some(match value {
        Value::Bool(_) => (Kind::Toggle, value),
        Value::String(_) => (Kind::Text, value),
        Value::Number(number) => match number.as_i64() {
            Some(whole) => match key(name, place, whole) {
                Some(key) => {
                    let form = if has_many { Form::List } else { Form::One };
                    (Kind::key(name == SHADERS, form), key.into())
                }
                None => (Kind::number(true), whole.into()),
            },
            None => (Kind::number(false), short(number.as_f64()?).into()),
        },
        // Such as Shift and End.
        Value::Array(keys) if has_many => {
            let keys = keys.iter().map(|one| key(name, place, one.as_i64()?));
            let keys: Vec<_> = keys.collect::<Option<_>>()?;
            (Kind::key(true, Form::List), chords::together(&keys))
        }
        _ => return None,
    })
}

/// The key code of SKSE, if this is a key.
fn key(name: &str, place: &[&str], value: i64) -> Option<i64> {
    let key = place.last()?;
    match name {
        SHADERS if place[0] != "Menu" || !key.ends_with("Key") => None,
        SHADERS => from_windows(value),
        "SmoothCam.json" => key.ends_with("Key").then_some(value),
        MODEX => key.ends_with("Keybind").then_some(value),
        _ => (key.starts_with("Keybinding") && !key.ends_with("Modifier")).then_some(value),
    }
}

/// These files are written from floats, which makes 0.800000011920929 of 0.8.
pub fn short(value: f64) -> f64 {
    let float = value as f32;
    let same = (f64::from(float) - value).abs() <= value.abs() * 1e-12;
    let short = float.to_string().parse().ok().filter(|_| same);
    short.unwrap_or(value)
}
