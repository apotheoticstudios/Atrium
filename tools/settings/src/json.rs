//! The settings files of SKSE plugins that are JSON. A change replaces one value, and every
//! other byte stays.
use crate::menus::{Look, Menus, Mod, Page, Place, Setting, at, is_wanted, save};
use crate::value::Kind;
use crate::{comments, plugins};
use serde_json::{Value, value::RawValue};
use std::collections::BTreeMap;
use std::path::Path;
use std::{fs, io};

/// These have settings, whatever else is there. Most others are rules and data, and look the same, so
/// they must belong to a plugin by their name.
const KNOWN: [(&str, &str); 3] = [
    (SHADERS, "Community Shaders"),
    ("QuickLootIE/DefaultConfig.json", "QuickLoot IE"),
    ("SmoothCam.json", "SmoothCam"),
];
/// No plugin has so many settings in one file. Then it is data.
const MANY: usize = 300;
const SHADERS: &str = "CommunityShaders/SettingsUser.json";

/// A setting, and what stands for it in the file.
struct Line<'a> {
    /// The first object that it is in.
    page: String,
    setting: Setting,
    raw: &'a str,
}

/// `first` has the files as their mods brought them.
pub fn read(data: &Path, first: Option<&Path>, only: Option<&str>, menus: &mut Menus) {
    let known = KNOWN.map(|(name, title)| (name.to_owned(), title.to_owned()));
    for (name, title) in known.into_iter().chain(others(data)) {
        let name = &*name;
        if !is_wanted(name, only) {
            continue;
        }
        let is_known = KNOWN.iter().any(|(known, _)| *known == name);
        let text = match text(data, name) {
            Ok(Some(text)) => text,
            Ok(None) => continue,
            Err(problem) => {
                menus.problems.push(problem);
                continue;
            }
        };
        let brought = first.and_then(|first| self::text(first, name).ok()?);
        let brought = brought.as_deref().and_then(|text| lines(name, text).ok());
        let mut defaults: BTreeMap<_, _> = brought.into_iter().flatten().map(of_mod).collect();
        let mut pages: Vec<Page> = Vec::new();
        let mut lines = lines(name, &text).unwrap_or_else(|problem| {
            // It can be something else than settings.
            if is_known {
                menus.problems.push(at(&file(data, name), problem));
            }
            Vec::new()
        });
        if !is_known {
            if lines.len() > MANY {
                continue;
            }
            for line in &mut lines {
                comments::explain(&mut line.setting);
            }
        }
        for line in lines {
            let (page, mut setting) = (words(&line.page), line.setting);
            setting.default = defaults.remove(&setting.id).unwrap_or_default();
            match pages.iter_mut().find(|old| old.title == page) {
                Some(old) => old.settings.push(setting),
                None => pages.push(Page {
                    title: page,
                    settings: vec![setting],
                }),
            }
        }
        // Those that are in no object come first.
        pages.sort_by_key(|page| !page.title.is_empty());
        if !pages.is_empty() {
            menus.mods.push(Mod {
                name: name.into(),
                title,
                pages,
                ..Mod::default()
            });
        }
    }
}

fn of_mod(line: Line) -> (String, Value) {
    (line.setting.id, line.setting.value)
}

/// The files of other plugins, each with its title.
fn others(data: &Path) -> Vec<(String, String)> {
    let folder = data.join("SKSE").join("Plugins");
    let files = plugins::of_plugin(data, &["json"]).unwrap_or_default();
    let names = files.iter().filter_map(|file| {
        let name = file
            .strip_prefix(&folder)
            .ok()?
            .to_string_lossy()
            .replace('\\', "/");
        let is_new = !KNOWN
            .iter()
            .any(|(known, _)| known.eq_ignore_ascii_case(&name));
        is_new.then(|| (name.clone(), plugins::title(&name)))
    });
    names.collect()
}

pub fn is_json(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, end)| end.eq_ignore_ascii_case("json"))
}

/// Puts a checked value into the file.
pub fn set(data: &Path, name: &str, id: &str, input: &str) -> Result<(), String> {
    let file = file(data, name);
    let old = text(data, name)?.ok_or(format!("There is no file {name}."))?;
    let lines = lines(name, &old).map_err(|problem| at(&file, problem))?;
    let line = lines.iter().find(|line| line.setting.id == id);
    let line = line.ok_or(at(&file, format!("It has no setting {id}.")))?;
    let new = match line.setting.kind {
        Kind::Toggle => (input == "1").to_string(),
        Kind::Key if name == SHADERS => match input.parse() {
            Ok(..=0) => "0".into(),
            Ok(key) => windows_of(key)
                .ok_or(format!("{id} must be a key of the keyboard."))?
                .to_string(),
            Err(_) => return Err(format!("{id} must be a key of the keyboard.")),
        },
        // Whether it can have a part behind the point is seen from the old one.
        Kind::Number { whole: false, .. } if !input.contains('.') => format!("{input}.0"),
        // A key as `"0x2A"`.
        Kind::Text
            if line
                .setting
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
    // It is a part of the old text.
    let start = line.raw.as_ptr() as usize - old.as_ptr() as usize;
    let (before, after) = (&old[..start], &old[start + line.raw.len()..]);
    save(&file, &format!("{before}{new}{after}"))
}

fn file(data: &Path, name: &str) -> std::path::PathBuf {
    data.join("SKSE").join("Plugins").join(name)
}

fn text(data: &Path, name: &str) -> Result<Option<String>, String> {
    let file = file(data, name);
    match fs::read_to_string(&file) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(at(&file, e)),
    }
}

fn lines<'a>(name: &str, text: &'a str) -> Result<Vec<Line<'a>>, String> {
    let mut all = Vec::new();
    collect(name, text.trim_start_matches('\u{feff}'), &[], &mut all)?;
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
    all: &mut Vec<Line<'a>>,
) -> Result<(), String> {
    let inside: BTreeMap<String, &RawValue> =
        serde_json::from_str(text).map_err(|e| e.to_string())?;
    for (key, raw) in &inside {
        // It says how the plugin reads the file.
        if above.is_empty() && key == "Version" {
            continue;
        }
        let raw = raw.get();
        let place = [above, &[key]].concat();
        if raw.starts_with('{') {
            collect(name, raw, &place, all)?;
            continue;
        }
        let value: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let Some((kind, value)) = kind(name, &place, value) else {
            continue;
        };
        let groups: Vec<_> = above.iter().skip(1).map(|name| words(name)).collect();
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
        } else {
            words.push(*letter);
        }
    }
    words
}

fn kind(name: &str, place: &[&str], value: Value) -> Option<(Kind, Value)> {
    Some(match value {
        Value::Bool(_) => (Kind::Toggle, value),
        Value::String(_) => (Kind::Text, value),
        Value::Number(number) => match number.as_i64() {
            Some(whole) => match key(name, place, whole) {
                Some(key) => (Kind::Key, key.into()),
                None => (Kind::number(true), whole.into()),
            },
            None => (Kind::number(false), short(number.as_f64()?).into()),
        },
        _ => return None,
    })
}

/// The key code of SKSE, if this is a key.
fn key(name: &str, place: &[&str], value: i64) -> Option<i64> {
    let key = place.last()?;
    match name {
        SHADERS if place[0] != "Menu" || !key.ends_with("Key") => None,
        SHADERS if value == 0 => Some(0),
        SHADERS => WINDOWS.iter().find_map(|(first, keys)| {
            let at = keys.iter().position(|key| i64::from(*key) == value)?;
            Some(first + at as i64)
        }),
        "SmoothCam.json" => key.ends_with("Key").then_some(value),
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

/// The numbers of Windows for keys, from this one of SKSE on. Those of SKSE say where a key is, and
/// those of Windows what is on it.
///
/// shortcut: as on an English keyboard. On others, some letters and signs are somewhere else.
const WINDOWS: [(i64, &[u8]); 15] = [
    (1, b"\x1b1234567890\xbd\xbb"),
    (14, b"\x08\x09QWERTYUIOP\xdb\xdd"),
    (28, b"\x0d\xa2ASDFGHJKL\xba\xde\xc0"),
    (42, b"\xa0\xdcZXCVBNM\xbc\xbe\xbf\xa1"),
    (
        55,
        b"\x6a\xa4\x20\x14\x70\x71\x72\x73\x74\x75\x76\x77\x78\x79\x90\x91",
    ),
    (71, b"\x67\x68\x69\x6d\x64\x65\x66\x6b\x61\x62\x63\x60\x6e"),
    (86, b"\xe2\x7a\x7b"),
    (157, b"\xa3"),
    (181, b"\x6f"),
    (183, b"\x2c\xa5"),
    (197, b"\x13"),
    (199, b"\x24\x26\x21"),
    (203, b"\x25"),
    (205, b"\x27"),
    (207, b"\x23\x28\x22\x2d\x2e"),
];

pub fn windows_of(key: i64) -> Option<u8> {
    WINDOWS.iter().find_map(|(first, keys)| {
        let at = usize::try_from(key - first).ok()?;
        keys.get(at).copied()
    })
}
