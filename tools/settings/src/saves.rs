//! The menus that keep their settings in the save. Our part in the game writes what it saw into one
//! file, and reads from another one what the user wants in every save. `engine/README.md` has the
//! form of both, and `engine/src/core.h` is the other side.
use crate::game;
use crate::menus::{Menus, Mod, Page, Place, Setting, at, save};
use crate::texts::Texts;
use crate::value::{self, Kind};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const SEEN: (&str, &str) = ("AtriumSettings.menus.txt", "Atrium menus 1");
const WISHES: (&str, &str) = ("AtriumSettings.txt", "Atrium wishes 1");

const ENGINE: &str = "AtriumSettings.dll";

/// The parts of each line.
type Lines = Vec<Vec<String>>;

/// Where our part in the game stands.
#[derive(Serialize)]
pub struct Saves {
    /// `ready` if it is beside this program and not in Data yet, and `old` if Data has another one.
    engine: &'static str,
    /// What it needs and does not find, see [`game::lacks`].
    lacks: Vec<&'static str>,
    /// It sets something at all.
    on: bool,
    /// The next save that is loaded gives all its settings to the others.
    take: bool,
    /// It has seen menus already.
    seen: bool,
    /// Other tools that restore settings too. With one of them, it sets nothing.
    others: Vec<String>,
}

fn own_engine() -> Option<PathBuf> {
    let file = env::current_exe().ok()?.with_file_name(ENGINE);
    file.is_file().then_some(file)
}

/// Makes a mod of our part in the game. With files for the settings in it, each profile gets its own.
pub fn make(output: &Path) -> Result<(), String> {
    let engine = own_engine().ok_or(format!("{ENGINE} is not beside this program."))?;
    for (name, first) in [SEEN, WISHES] {
        save(&file(output, name), &format!("{first}\n"))?;
    }
    let to = file(output, ENGINE);
    fs::copy(engine, &to).map_err(|e| at(&to, e))?;
    Ok(())
}

/// `first` has the wishes that a mod brought, such as one with the settings of a list.
pub fn read(
    data: &Path,
    first: Option<&Path>,
    only: Option<&str>,
    texts: &Texts,
    menus: &mut Menus,
) {
    let (own, there) = (own_engine(), file(data, ENGINE));
    let engine = match own {
        _ if !there.is_file() => match own {
            None => return,
            Some(_) => "ready",
        },
        Some(own) if fs::read(&own).ok() != fs::read(there).ok() => "old",
        _ => "on",
    };
    let mut load = |file| {
        lines(data, file).unwrap_or_else(|problem| {
            menus.problems.push(problem);
            Lines::new()
        })
    };
    let (seen, wishes) = (load(SEEN), load(WISHES));
    let brought = brought(first);
    let others = seen.iter().filter(|line| line[0] == "other");
    let has = |what: &str| wishes.iter().any(|line| line[..] == [what]);
    let on = !has("off");
    menus.saves = Some(Saves {
        engine,
        // A change does not ask for it, and it takes a moment.
        lacks: only.map_or_else(|| game::lacks(data), |_| Vec::new()),
        on,
        take: has("take"),
        seen: seen.iter().any(|line| line[0] == "menu"),
        others: others.map(|line| line[1].clone()).collect(),
    });
    // What it wrote before does not count without it.
    if engine == "ready" {
        return;
    }
    for menu in seen.chunk_by(|_, next| next[0] != "menu") {
        let [_, script, plugin, title, _] = &menu[0][..] else {
            continue;
        };
        if !crate::menus::is_wanted(script, only) {
            continue;
        }
        // Its mod is gone. The file keeps what is known, for the day when it is back.
        if !data.join(plugin).is_file() {
            continue;
        }
        let same = |line: &&Vec<String>| is_of(line, script);
        let own: Vec<_> = wishes.iter().filter(same).collect();
        let first: Vec<_> = brought.iter().filter(same).collect();
        let plugin = plugin.rsplit_once('.').map_or(&**plugin, |(name, _)| name);
        let pages = pages(menu, &own, &first, on, |text| texts.translate(plugin, text));
        if !pages.is_empty() {
            menus.mods.push(Mod {
                name: script.clone(),
                title: texts.translate(plugin, title),
                pages,
                left_out: own.iter().any(|line| line[..] == ["off", &*line[1]]),
                silent: menu.iter().any(|line| failure(line) == Some("silent")),
                ..Mod::default()
            });
        }
    }
}

fn brought(first: Option<&Path>) -> Lines {
    let first = first.and_then(|first| lines(first, WISHES).ok());
    first.unwrap_or_default()
}

fn failure(line: &[String]) -> Option<&str> {
    (line[0] == "failed").then(|| &*line[4])
}

/// The words of the engine for why it did not set something.
fn why(failure: &str) -> &'static str {
    match failure {
        "gone" => "Its menu did not have this setting in the save you played last.",
        "kind" => "An update of the mod made another kind of setting of it.",
        "limits" => "The menu does not allow this value any more.",
        "entry" => "The menu does not have this choice any more.",
        "twice" => "The menu has two settings with this name.",
        "locked" => "The menu did not let anybody change it.",
        _ => "The menu took it, and then had another value.",
    }
}

fn pages(
    menu: &[Vec<String>],
    wishes: &[&Vec<String>],
    first: &[&Vec<String>],
    on: bool,
    shown: impl Fn(&str) -> String,
) -> Vec<Page> {
    let (mut page, mut group) = ("", "");
    // Where each option is, and its line.
    let mut options = Vec::new();
    for line in &menu[1..] {
        match &*line[0] {
            "page" => (page, group) = (&line[1], ""),
            "group" => group = &line[1],
            "failed" => (),
            _ => options.push(([page, group, &line[1]], line.clone())),
        }
    }
    let known = options.len();
    for wish in wishes.iter().filter(|wish| wish[0] == "set") {
        let place = [&*wish[2], &wish[3], &wish[4]];
        if !options.iter().any(|(other, _)| *other == place) {
            let mut line = vec![String::new(); if wish[5] == "slider" { 8 } else { 5 }];
            line[..3].clone_from_slice(&[wish[5].clone(), wish[4].clone(), wish[6].clone()]);
            options.push((place, line));
        }
    }
    let left_out = |place: &[&str]| {
        wishes
            .iter()
            .any(|off| off[0] == "off" && off[2..] == *place)
    };
    let mut pages = Vec::<(&str, Page)>::new();
    for (at, (place, line)) in options.iter().enumerate() {
        let Some(kind) = kind(line, &shown) else {
            continue;
        };
        let is_here =
            |wish: &&&Vec<String>| wish[0] == "set" && wish[2..5] == *place && wish[5] == line[0];
        let wish = wishes.iter().find(is_here);
        let first = first.iter().find(is_here).map(|wish| &wish[6]);
        let kept = wish.map(|_| !left_out(place));
        // Without it, it stays as each save has it.
        let wish = wish.filter(|_| kept == Some(true));
        let mut failed = menu
            .iter()
            .filter(|line| line[0] == "failed" && line[1..4] == *place);
        let failed = failed.find_map(|line| failure(line)).map(why);
        let value = |text: &String| value::read(&kind, typed(&kind), text);
        let mut setting = Setting {
            id: id(*place),
            group: shown(place[1]),
            title: shown(place[2]),
            help: shown(&line[3]),
            place: Place::Save,
            value: value(wish.map_or(&line[2], |wish| &wish[6])),
            default: value(first.unwrap_or(wish.map_or(&line[2], |wish| &wish[7]))),
            missing: false,
            kept,
            failed: failed.filter(|_| wish.is_some()),
            why: None,
            needs: None,
            kind,
        };
        // The engine sets neither of two with the same names.
        let twin = options.iter().filter(|(other, _)| other == place).count() > 1;
        if at >= known {
            // The menu did not show it the last time, so nobody can say what else it can be.
            setting.place = Place::Game;
            setting.failed = setting.failed.or(wish.map(|_| why("gone")));
        } else if twin || !on || left_out(&[]) || !can_change(&setting.kind) {
            setting.place = Place::Game;
            (setting.value, setting.default) = Default::default();
            (setting.kept, setting.failed) = Default::default();
            setting.why = match () {
                () if twin => Some(why("twice")),
                () if !can_change(&setting.kind) => Some("Its menu did not say what it can be."),
                // Somebody switched it off.
                () => None,
            };
        }
        match pages.iter_mut().find(|(name, _)| *name == place[0]) {
            Some((_, page)) => page.settings.push(setting),
            None => pages.push((
                place[0],
                Page {
                    title: shown(place[0]),
                    settings: vec![setting],
                },
            )),
        }
    }
    pages.into_iter().map(|(_, page)| page).collect()
}

/// Without its limits or entries, nobody can say what fits.
fn can_change(kind: &Kind) -> bool {
    match kind {
        Kind::Slider { min, max, .. } => min.is_some() && max.is_some(),
        Kind::List { options, .. } => !options.is_empty(),
        _ => true,
    }
}

/// `None` for a text that can be a button.
fn kind(line: &[String], shown: impl Fn(&str) -> String) -> Option<Kind> {
    let number = |at: usize| line[at].parse().ok();
    Some(match &*line[0] {
        "toggle" => Kind::Toggle,
        "slider" => Kind::Slider {
            min: number(5),
            max: number(6),
            step: number(7),
        },
        "list" => Kind::List {
            options: line[5..].to_vec(),
            labels: line[5..].iter().map(|entry| shown(entry)).collect(),
        },
        "color" => Kind::Color,
        "key" => Kind::Key,
        "text" => Kind::Text,
        _ => return None,
    })
}

/// A name whose first letter says how the engine writes such a value.
pub fn typed(kind: &Kind) -> &'static str {
    match kind {
        Kind::Toggle => "b",
        Kind::Slider { .. } => "f",
        Kind::List { .. } | Kind::Text => "s",
        _ => "i",
    }
}

/// Its page, headline and name, in one text.
fn id<'a>(place: impl IntoIterator<Item = &'a str>) -> String {
    let place: Vec<_> = place.into_iter().map(escaped).collect();
    place.join("\t")
}

/// Without an input, it goes back to what a mod brought, or else to what it was. That is a wish
/// too, for the saves that have the change already.
pub fn set(
    data: &Path,
    first: Option<&Path>,
    script: &str,
    setting: &Setting,
    input: Option<&str>,
) -> Result<(), String> {
    let mut wishes = lines(data, WISHES)?;
    let kind = match setting.kind {
        Kind::Toggle => "toggle",
        Kind::Slider { .. } => "slider",
        Kind::List { .. } => "list",
        Kind::Color => "color",
        Kind::Key => "key",
        _ => "text",
    };
    // The names that the engine knows are the ones before their translation.
    let place = split(&setting.id).unwrap_or_default();
    let is_here =
        |line: &Vec<String>| line[0] == "set" && is_of(line, script) && line[2..5] == place[..];
    let is_it = |line: &&Vec<String>| is_here(line) && line[5] == kind;
    let brought = brought(first);
    let first = brought.iter().find(is_it);
    let was = match wishes.iter().find(is_it).or(first) {
        Some(wish) => wish[7].clone(),
        None => raw(&setting.kind, &setting.value),
    };
    let value = input
        .unwrap_or(first.map_or(&was, |first| &first[6]))
        .to_owned();
    let head = ["set".to_owned(), script.to_owned()].into_iter();
    let rest = [kind.to_owned(), value, was];
    let line = head.chain(place.iter().cloned()).chain(rest).collect();
    match wishes.iter_mut().find(|line| is_here(line)) {
        Some(old) => *old = line,
        None => wishes.push(line),
    }
    // Whoever changes it here wants it.
    wishes.retain(|line| !is_off(line, script, &place));
    write(data, wishes)
}

/// Whether a line of the wishes is about this menu.
fn is_of(line: &[String], script: &str) -> bool {
    let of = line.get(1);
    of.is_some_and(|of| of.eq_ignore_ascii_case(script))
}

/// Whether the next save that is loaded gives all its settings to the others.
pub fn take(data: &Path, on: bool) -> Result<(), String> {
    let mut wishes = lines(data, WISHES)?;
    wishes.retain(|line| line[0] != "take" && !(on && line.len() == 1));
    if on {
        wishes.insert(0, vec!["take".into()]);
    }
    write(data, wishes)
}

/// Without an id, it is the whole menu, and without a menu, it is all of them.
pub fn keep(data: &Path, script: &str, id: &str, on: bool) -> Result<(), String> {
    let place = match id {
        "" => Vec::new(),
        id => split(id).unwrap_or_default(),
    };
    let mut wishes = lines(data, WISHES)?;
    wishes.retain(|line| !is_off(line, script, &place));
    if !on {
        let script = (!script.is_empty()).then(|| script.to_owned());
        let head = ["off".to_owned()].into_iter().chain(script);
        wishes.insert(0, head.chain(place).collect());
    }
    write(data, wishes)
}

fn is_off(line: &[String], script: &str, place: &[String]) -> bool {
    match line {
        [off] => off == "off" && script.is_empty(),
        [off, _, of @ ..] => off == "off" && is_of(line, script) && *of == *place,
        [] => false,
    }
}

fn write(data: &Path, wishes: Lines) -> Result<(), String> {
    let mut text = WISHES.1.to_owned() + "\n";
    for line in wishes {
        text += &id(line.iter().map(|part| &**part));
        text.push('\n');
    }
    save(&file(data, WISHES.0), &text)
}

/// The text of the engine for what `list` shows. It can be outside of the limits.
fn raw(kind: &Kind, value: &Value) -> String {
    let shown = value
        .as_str()
        .map_or_else(|| value.to_string(), String::from);
    match kind {
        Kind::Toggle | Kind::Color => value::write(kind, typed(kind), &shown).unwrap_or_default(),
        _ => shown,
    }
}

fn file(data: &Path, name: &str) -> PathBuf {
    data.join("SKSE").join("Plugins").join(name)
}

fn escaped(part: &str) -> String {
    let part = part.replace('\\', r"\\").replace('\t', r"\t");
    part.replace('\n', r"\n").replace('\r', r"\r")
}

/// Without the first one. A file with anything odd in it is not used at all, as in the engine.
fn lines(data: &Path, (name, first): (&str, &str)) -> Result<Lines, String> {
    let file = file(data, name);
    let bytes = match fs::read(&file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Lines::new()),
        bytes => bytes.map_err(|e| at(&file, e))?,
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines();
    if lines.next().is_some_and(|line| line != first) {
        return Err(at(&file, "It is from another version of Atrium."));
    }
    let mut all = Lines::new();
    for (number, line) in lines.enumerate().filter(|(_, line)| !line.is_empty()) {
        let parts = split(line).filter(|parts| fits(parts, name, all.is_empty()));
        all.push(parts.ok_or_else(|| at(&file, format!("Line {} is odd.", number + 2)))?);
    }
    Ok(all)
}

fn fits(parts: &[String], file: &str, first: bool) -> bool {
    let length = parts.len();
    if file == WISHES.0 {
        let known = [("take", 1), ("off", 1), ("off", 2), ("off", 5), ("set", 8)];
        return known.contains(&(&*parts[0], length));
    }
    match &*parts[0] {
        "menu" => length == 5,
        "other" => length == 2,
        _ if first => false,
        "page" | "group" => length == 2,
        "toggle" | "key" | "text" | "shown" => length == 4,
        "color" | "failed" => length == 5,
        "list" => length >= 5,
        "slider" => length == 8,
        _ => false,
    }
}

fn split(line: &str) -> Option<Vec<String>> {
    let part = |part: &str| {
        let (mut text, mut chars) = (String::new(), part.chars());
        while let Some(c) = chars.next() {
            text.push(match c {
                '\\' => match chars.next()? {
                    't' => '\t',
                    'n' => '\n',
                    'r' => '\r',
                    '\\' => '\\',
                    _ => return None,
                },
                c => c,
            });
        }
        Some(text)
    };
    line.split('\t').map(part).collect()
}
