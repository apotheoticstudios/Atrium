//! The menus that keep their settings in the save. Our part in the game writes what it saw into one
//! file, and reads from another one what the user wants in every save. `engine/README.md` has the
//! form of both, and `engine/src/core.h` is the other side. Menus that it did not see yet are read
//! from the mods themselves, with the values of a new game.
use crate::menus::{Look, Menus, Mod, Page, Place, Setting, at, save};
use crate::scripts::Read;
use crate::texts::{self, Texts};
use crate::value::{self, Kind};
use crate::{comments, game, scripts};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const SEEN: (&str, &str) = ("AtriumSettings.menus.txt", "Atrium menus 1");
const WISHES: (&str, &str) = ("AtriumSettings.txt", "Atrium wishes 1");

const ENGINE: &str = "AtriumSettings.dll";

/// The parts of each line.
type Lines = Vec<Vec<String>>;
type Looks = [([String; 3], Look)];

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
    /// What waits for a mod that is not in Data any more.
    gone: Vec<Gone>,
}

#[derive(Serialize)]
struct Gone {
    name: String,
    title: String,
    settings: usize,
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
    only: Option<&[&str]>,
    texts: &Texts,
    menus: &mut Menus,
) {
    // Its settings are in files.
    if only.is_some() && !menus.mods.is_empty() {
        return;
    }
    let (own, there) = (own_engine(), file(data, ENGINE));
    let engine = match own {
        _ if !there.is_file() => own.map(|_| "ready"),
        Some(own) if fs::read(&own).ok() != fs::read(there).ok() => Some("old"),
        _ => Some("on"),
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
    menus.saves = engine.map(|engine| Saves {
        engine,
        // A change does not ask for it, and it takes a moment.
        lacks: only.map_or_else(|| game::lacks(data), |_| Vec::new()),
        on,
        take: has("take"),
        seen: seen.iter().any(|line| line[0] == "menu"),
        others: others.map(|line| line[1].clone()).collect(),
        gone: Vec::new(),
    });
    let lacking = match engine {
        None => Some("The mod keeps it in the save, not in a file."),
        Some("ready") => Some("Turn on “In every save” to change it here."),
        _ => None,
    };
    let read = scripts::read_once(data, only, first).unwrap_or_else(|e| {
        menus.problems.push(e.to_string());
        Vec::new()
    });
    // What it wrote before does not count without it.
    let seen = if lacking.is_some() {
        Lines::new()
    } else {
        seen
    };
    for (menu, looks, unseen) in joined(&seen, &read) {
        let [_, script, plugin, title, _] = &menu[0][..] else {
            continue;
        };
        if !crate::menus::is_wanted(script, only) {
            continue;
        }
        let is_gone = !unseen && !data.join(plugin).is_file();
        let same = |line: &&Vec<String>| is_of(line, script);
        let own: Vec<_> = wishes.iter().filter(same).collect();
        let first: Vec<_> = brought.iter().filter(same).collect();
        let plugin = plugin.rsplit_once('.').map_or(&**plugin, |(name, _)| name);
        let shown = |text: &str| texts.translate(plugin, text);
        let title = if texts::is_unknown(title, &shown(title)) {
            plugin.into()
        } else {
            shown(title)
        };
        // The file keeps what is known, for the day when it is back.
        if is_gone {
            let settings = own.iter().filter(|line| line[0] == "set").count();
            if let Some(saves) = menus.saves.as_mut().filter(|_| settings > 0) {
                saves.gone.push(Gone {
                    name: script.clone(),
                    title,
                    settings,
                });
            }
            continue;
        }
        let mut pages = pages(&menu, &own, &first, on || lacking.is_some(), shown);
        if let Some(why) = lacking {
            for setting in pages.iter_mut().flat_map(|page| &mut page.settings) {
                (setting.place, setting.default) = (Place::Game, Value::Null);
                (setting.kept, setting.failed, setting.why) = (None, None, Some(why));
            }
        }
        let mut before: HashMap<_, usize> = HashMap::new();
        for page in &mut pages {
            for setting in &mut page.settings {
                let place = split(&setting.id).unwrap_or_default();
                // Of some with the same names, each has a place of its own.
                let nth = before.entry(setting.id.clone()).or_default();
                let mut same = looks.iter().filter(|(other, _)| is_same(other, &place));
                let look = same.nth(*nth);
                *nth += 1;
                setting.look = look.map(|(_, look)| look.clone()).unwrap_or_default();
                let format = &setting.look.format;
                setting.look.format = texts::format(format, &shown(format));
                if std::mem::take(&mut setting.look.is_unknown) && unseen {
                    setting.value = Value::Null;
                }
            }
            page.arrange();
        }
        let has = |what| menu.iter().any(|line| failure(line) == Some(what));
        let left_out = own.iter().any(|line| line[..] == ["off", &*line[1]]);
        // Without any page, somebody can still turn it on again.
        if !pages.is_empty() || (has("crashed") && left_out) {
            menus.mods.push(Mod {
                name: script.clone(),
                title,
                pages,
                left_out,
                silent: has("silent"),
                crashed: has("crashed"),
                unseen,
                ..Mod::default()
            });
        }
    }
}

/// The menus that the game saw, and behind them those that it did not. A text that can be a button
/// for the game is a choice if the script of the mod says so, and only that says how it all looks.
fn joined<'a>(seen: &[Vec<String>], read: &'a [Read]) -> Vec<(Lines, &'a Looks, bool)> {
    let of_mod = |line: &[String]| {
        let same = |menu: &&Read| menu.lines[0][1].eq_ignore_ascii_case(&line[1]);
        read.iter().find(same)
    };
    let mut all = Vec::new();
    for menu in seen
        .chunk_by(|_, next| next[0] != "menu")
        .filter(|menu| menu[0][0] == "menu")
    {
        let mut menu = menu.to_vec();
        let of_mod = of_mod(&menu[0]);
        if let Some(Read { lines: of_mod, .. }) = of_mod {
            // It did not answer in the game.
            if menu
                .iter()
                .all(|line| matches!(&*line[0], "menu" | "failed"))
            {
                menu.splice(1..1, of_mod[1..].iter().cloned());
            }
            let turns: Vec<_> = placed(of_mod)
                .filter(|(_, line)| line[0] == "turn")
                .collect();
            let places: Vec<_> = placed(&menu)
                .map(|(place, line)| {
                    let same = |(other, _): &&([&str; 3], &Vec<String>)| is_same(&place, other);
                    let turn = turns.iter().find(same).filter(|_| line[0] == "shown");
                    turn.map(|(_, turn)| {
                        let mut turn = (*turn).clone();
                        turn[1..3].clone_from_slice(&line[1..3]);
                        turn
                    })
                })
                .collect();
            let options = menu.iter_mut().filter(|line| is_option(line));
            for (line, turn) in options.zip(places) {
                if let Some(turn) = turn {
                    *line = turn;
                }
            }
        }
        all.push((menu, of_mod.map_or(&[][..], |of_mod| &of_mod.looks), false));
    }
    let is_new = |menu: &&Read| {
        let same = |line: &Vec<String>| {
            line[0] == "menu" && line[1].eq_ignore_ascii_case(&menu.lines[0][1])
        };
        !seen.iter().any(same)
    };
    all.extend(
        read.iter()
            .filter(is_new)
            .map(|menu| (menu.lines.clone(), &menu.looks[..], true)),
    );
    all
}

fn is_option(line: &[String]) -> bool {
    !matches!(&*line[0], "other" | "menu" | "page" | "group" | "failed")
}

/// All options of a menu, with the page, the headline and the name of each.
fn placed(menu: &[Vec<String>]) -> impl Iterator<Item = ([&str; 3], &Vec<String>)> {
    let (mut page, mut group) = ("", "");
    menu.iter().filter_map(move |line| {
        match &*line[0] {
            "page" => (page, group) = (&line[1], ""),
            "group" => group = &line[1],
            _ => (),
        }
        is_option(line).then_some(([page, group, &line[1]], line))
    })
}

/// The game has one text for all that only differ in capital letters, so it can give back another one
/// than the mod wrote.
fn is_same(one: &[impl AsRef<str>], other: &[impl AsRef<str>]) -> bool {
    let mut both = one.iter().zip(other);
    one.len() == other.len() && both.all(|(a, b)| a.as_ref().eq_ignore_ascii_case(b.as_ref()))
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
    // Where each option is, and its line.
    let mut options: Vec<_> = placed(menu)
        .map(|(place, line)| (place, line.clone()))
        .collect();
    let known = options.len();
    for wish in wishes.iter().filter(|wish| wish[0] == "set") {
        let place = [&*wish[2], &wish[3], &wish[4]];
        if !options.iter().any(|(other, _)| is_same(other, &place)) {
            let mut line = vec![String::new(); if wish[5] == "slider" { 8 } else { 5 }];
            line[..3].clone_from_slice(&[wish[5].clone(), wish[4].clone(), wish[6].clone()]);
            options.push((place, line));
        }
    }
    let left_out = |place: &[&str]| {
        wishes
            .iter()
            .any(|off| off[0] == "off" && is_same(&off[2..], place))
    };
    let mut pages = Vec::<(&str, Page)>::new();
    for (at, (place, line)) in options.iter().enumerate() {
        let Some(kind) = kind(line, &shown) else {
            continue;
        };
        // The engine sets neither of two with the same names.
        let same = options.iter().filter(|(other, _)| is_same(other, place));
        let twin = same.count() > 1;
        let is_here = |wish: &&&Vec<String>| {
            wish[0] == "set" && is_same(&wish[2..5], place) && wish[5] == line[0]
        };
        let wish = wishes.iter().find(is_here);
        let first = first.iter().find(is_here).map(|wish| &wish[6]);
        let kept = wish.map(|_| !left_out(place));
        // Without it, it stays as each save has it.
        let wish = wish.filter(|_| kept == Some(true) && !twin);
        let mut failed = menu
            .iter()
            .filter(|line| line[0] == "failed" && is_same(&line[1..4], place));
        let failed = failed.find_map(|line| failure(line)).map(why);
        let value = |text: &String| match kind {
            Kind::Text | Kind::Shown => value::read(&kind, typed(&kind), text),
            // Only the game knows it.
            _ if text.is_empty() => Value::Null,
            _ => value::read(&kind, typed(&kind), text),
        };
        let mut setting = Setting {
            id: id(*place),
            group: shown(place[1]),
            title: shown(place[2]),
            help: {
                let help = shown(&line[3]);
                if texts::is_unknown(&line[3], &help) {
                    String::new()
                } else {
                    help
                }
            },
            place: Place::Save,
            value: value(wish.map_or(&line[2], |wish| &wish[6])),
            default: value(first.unwrap_or(wish.map_or(&line[2], |wish| &wish[7]))),
            missing: false,
            kept,
            failed: failed.filter(|_| wish.is_some()),
            why: None,
            needs: None,
            look: Look::default(),
            kind,
        };
        // An empty line, or one that only the game can fill.
        if setting.kind == Kind::Shown && place[2].trim().is_empty() && line[2].trim().is_empty() {
            continue;
        }
        if at >= known {
            // The menu did not show it the last time, so nobody can say what else it can be.
            setting.place = Place::Game;
            setting.failed = setting.failed.or(wish.map(|_| why("gone")));
        } else if setting.kind == Kind::Shown {
            setting.place = Place::Game;
            (setting.value, setting.default) = (shown(&line[2]).into(), Value::Null);
        } else if twin || !on || left_out(&[]) || !can_change(&setting.kind) {
            setting.place = Place::Game;
            if (!on || left_out(&[])) && can_change(&setting.kind) {
                setting.value = Value::Null;
            }
            (setting.default, setting.kept, setting.failed) = Default::default();
            setting.why = match () {
                () if twin => Some(why("twice")),
                () if !can_change(&setting.kind) => Some("Its menu did not say what it can be."),
                // Somebody switched it off.
                () => None,
            };
        }
        // `labels` only has the names of its choices, and this can be none of them, such as "Select".
        if let Kind::List { options, .. } = &setting.kind {
            for value in [&mut setting.value, &mut setting.default] {
                if let Value::String(value) = value
                    && !options.contains(value)
                {
                    *value = shown(value);
                }
            }
        }
        match pages
            .iter_mut()
            .find(|(name, _)| name.eq_ignore_ascii_case(place[0]))
        {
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

/// `None` for what no version of Atrium knows.
fn kind(line: &[String], shown: impl Fn(&str) -> String) -> Option<Kind> {
    let number = |at: usize| line[at].parse().ok();
    Some(match &*line[0] {
        "toggle" => Kind::Toggle,
        "slider" => Kind::Slider {
            min: number(5),
            max: number(6),
            step: number(7),
            names: comments::all_names(&shown(&line[3]), number(5), number(6), number(7)),
        },
        turns @ ("list" | "turn") => Kind::List {
            options: line[5..].to_vec(),
            labels: line[5..].iter().map(|entry| shown(entry)).collect(),
            turns: turns == "turn",
        },
        "color" => Kind::Color,
        "key" => Kind::KEY,
        "text" => Kind::Text,
        "shown" => Kind::Shown,
        _ => return None,
    })
}

/// A name whose first letter says how the engine writes such a value.
pub fn typed(kind: &Kind) -> &'static str {
    match kind {
        Kind::Toggle => "b",
        Kind::Slider { .. } => "f",
        Kind::List { .. } | Kind::Text | Kind::Shown => "s",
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
        Kind::List { turns: true, .. } => "turn",
        Kind::List { .. } => "list",
        Kind::Color => "color",
        Kind::Key { .. } => "key",
        _ => "text",
    };
    // The names that the engine knows are the ones before their translation.
    let place = split(&setting.id).unwrap_or_default();
    let is_here = |line: &Vec<String>| {
        line[0] == "set" && is_of(line, script) && is_same(&line[2..5], &place)
    };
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
    if value.is_empty() && setting.kind != Kind::Text {
        return Err("Nobody knows what it was before.".into());
    }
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

/// Nothing is set for this menu any more.
pub fn forget(data: &Path, script: &str) -> Result<(), String> {
    let mut wishes = lines(data, WISHES)?;
    wishes.retain(|line| !is_of(line, script));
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
        [off, _, of @ ..] => off == "off" && is_of(line, script) && is_same(of, place),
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
    if value.is_null() {
        return String::new();
    }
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
