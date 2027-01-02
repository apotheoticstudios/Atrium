//! Finds the paints and tattoos that are installed, without a list from their mods.
//!
//! RaceMenu knows a paint only while the script of its mod runs, which calls `AddBodyPaint` and the
//! like with the name and the texture. So the scripts are read, without running them. Packs for
//! SlaveTats bring lists instead.
use crate::files::{Files, Place, below};
use crate::kinds::{self, Kind};
use crate::rules::{Sex, in_parallel};
use atrium_plugins::childish;
use serde::Serialize;
use serde_json::Value;
use shared::bodies::{self, Body, is_for_children};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Deref;
use std::path::PathBuf;
use std::{fs, io, iter};

const TATTOOS: &str = "textures\\actors\\character\\slavetats";

/// In the order of RaceMenu's own numbers for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Area {
    Body,
    Hands,
    Feet,
    Face,
}

/// Where a paint is, and with which texture. The paths are in lower case and start with "textures".
pub type Parts = Vec<(Area, String)>;

/// All with one name belong together, like the hands and the body of one tattoo.
#[derive(Default)]
pub struct Paints {
    all: BTreeMap<String, Parts>,
    /// Those that are also a part of a set, which is one more in `all`.
    in_sets: BTreeSet<String>,
}

impl Paints {
    pub fn is_in_set(&self, name: &str) -> bool {
        self.in_sets.contains(name)
    }

    /// Some packs name each part of a set for itself: "01_set_Body_Tengri" and "01_set_Hand_Tengri". Nobody
    /// should have only the hands of it. The single ones stay, since a rule can name them.
    fn add_sets(&mut self) {
        const PLACES: [&str; 8] = [
            "body", "hand", "hands", "foot", "feet", "face", "neck", "head",
        ];
        let mut sets: BTreeMap<String, Vec<(&String, &Parts)>> = BTreeMap::new();
        for (name, parts) in &self.all {
            let words = || name.split([' ', '_']).filter(|word| !word.is_empty());
            let is_place = |word: &&str| {
                let word = word.split('-').next().unwrap_or_default().to_lowercase();
                PLACES.contains(&&*word)
            };
            if words().any(|word| word.eq_ignore_ascii_case("set")) && words().any(|w| is_place(&w))
            {
                let rest: Vec<_> = words().filter(|word| !is_place(word)).collect();
                sets.entry(rest.join(" ")).or_default().push((name, parts));
            }
        }
        let mut new = Vec::new();
        for (name, members) in sets {
            let mut whole = Parts::new();
            for (area, path) in members.iter().flat_map(|(_, parts)| *parts) {
                if !whole.iter().any(|(known, _)| known == area) {
                    whole.push((*area, path.clone()));
                }
            }
            if whole.len() > 1 && !self.all.contains_key(&name) {
                self.in_sets
                    .extend(members.iter().map(|(name, _)| (*name).clone()));
                new.push((name, whole));
            }
        }
        self.all.extend(new);
    }
}

impl Deref for Paints {
    type Target = BTreeMap<String, Parts>;

    fn deref(&self) -> &Self::Target {
        &self.all
    }
}

/// Those whose texture is there, and that are not for children.
pub fn find(files: &Files) -> io::Result<Paints> {
    let mut found = Vec::new();
    let loose = list(files, "Scripts", ".pex")?;
    // Some mod lists have 20,000 of them.
    for calls in in_parallel(&loose, |file| {
        fs::read(file).map(|script| in_script(&script))
    }) {
        found.extend(calls?);
    }
    let of_mods = files.archives.iter().filter(|(_, home)| home.is_some());
    let archived = of_mods.map(|(name, _)| name);
    let archived = archived.filter(|name| name.starts_with("scripts\\") && name.ends_with(".pex"));
    let archived = archived.cloned().collect();
    files.read_all(&archived, |_, script| found.extend(in_script(script)))?;
    for file in list(files, TATTOOS, ".json")? {
        found.extend(in_list(&fs::read(file)?));
    }
    let mut paints = Paints::default();
    for (area, name, texture) in found {
        // RaceMenu shows the text for such a name in the language of the user.
        let name = name.trim_start_matches('$').to_owned();
        let texture = below("textures", &texture);
        let for_children = [&name, &texture]
            .iter()
            .any(|text| childish(text) || is_for_children(text));
        let plain = |text: &str| !text.is_empty() && !text.contains(char::is_control);
        if for_children
            || !plain(&name)
            || !plain(&texture)
            || files.place(&texture) == Place::Nowhere
        {
            continue;
        }
        let parts = paints.all.entry(name).or_default();
        if !parts.iter().any(|(known, _)| *known == area) {
            parts.push((area, texture));
        }
    }
    paints.add_sets();
    Ok(paints)
}

/// What the name says, or else the first path of a texture that says something. RaceMenu has no
/// field for whom a paint is made, so this is a guess.
fn told<T>(name: &str, parts: &[(Area, String)], what: impl Fn(&str) -> Vec<T>) -> Vec<T> {
    let paths = parts.iter().map(|(_, path)| &**path);
    let mut said = iter::once(name).chain(paths).map(what);
    said.find(|all| !all.is_empty()).unwrap_or_default()
}

/// The one for its picture: that of the body, if it is on several parts.
pub fn texture_of(parts: &[(Area, String)]) -> Option<String> {
    parts.iter().min().map(|(_, path)| path.clone())
}

pub fn bodies_of(name: &str, parts: &[(Area, String)]) -> Vec<&'static Body> {
    told(name, parts, bodies::named_in)
}

/// Whether a text names women or men, or a body of theirs.
fn sexes_in(text: &str) -> Vec<Sex> {
    const WORDS: [(Sex, &str, [&str; 4]); 2] = [
        (Sex::Female, "(f)", ["female", "females", "woman", "women"]),
        (Sex::Male, "(m)", ["male", "males", "man", "men"]),
    ];
    let (words, bodies) = (bodies::words(text), bodies::named_in(text));
    let is_for = |(sex, mark, all): &(Sex, &str, [&str; 4])| {
        words.iter().any(|word| all.contains(&&**word))
            || text.to_lowercase().contains(mark)
            || bodies.iter().any(|body| Sex::from(body.sex) == *sex)
    };
    let sexes = WORDS.iter().filter(|sex| is_for(sex));
    sexes.map(|(sex, ..)| *sex).collect()
}

/// For whom a paint is, and what says it. First its name and its path, then `of_mod`, what its mod is called, then
/// a part that only one sex has, and last its kind. It is for both if nothing says anything.
pub fn sexes_of(
    name: &str,
    parts: &[(Area, String)],
    of_mod: &[&str],
    kind: &Kind,
) -> (Vec<Sex>, Option<&'static str>) {
    let [own, file, folder, of_its_mod] = kinds::TEXTS;
    for (text, by) in iter::once((name, own)).chain(parts.iter().map(|(_, path)| (&**path, file))) {
        let sexes = sexes_in(text);
        if !sexes.is_empty() {
            return (sexes, Some(by));
        }
    }
    let of_mod = of_mod.iter().map(|text| sexes_in(text));
    let of_mod = { of_mod }
        .find(|sexes| !sexes.is_empty())
        .unwrap_or_default();
    if of_mod.len() == 1 {
        return (of_mod, Some(of_its_mod));
    }
    // A mod for both can still have some that only fit one.
    let path = parts.first().map_or("", |(_, path)| path);
    if let Some((sex, at)) =
        kinds::sex_of_words([name, kinds::file_of(path), kinds::folder_of(path)])
    {
        return (vec![sex], Some([own, file, folder][at]));
    }
    if of_mod.is_empty()
        && let Some(sex) = kinds::usual_sex(kind)
    {
        return (vec![sex], Some(kinds::ITS_TYPE));
    }
    let by = (!of_mod.is_empty()).then_some(of_its_mod);
    (vec![Sex::Female, Sex::Male], by)
}

/// The calls in a compiled script that have both texts written out. In the file a call is: call,
/// name of the function, object, result, how many values, the values. Each has its kind in front.
fn in_script(script: &[u8]) -> Vec<(Area, String, String)> {
    texts(script)
        .and_then(|(texts, code)| {
            let area = |at: u16| match texts.get(usize::from(at))?.to_lowercase().as_str() {
                "addbodypaint" | "addbodypaintex" => Some(Area::Body),
                "addhandpaint" | "addhandpaintex" => Some(Area::Hands),
                "addfeetpaint" | "addfeetpaintex" => Some(Area::Feet),
                "addfacepaint" | "addfacepaintex" => Some(Area::Face),
                _ => None,
            };
            // Most scripts have nothing to do with paints.
            (0..texts.len()).find_map(|at| area(at as u16))?;
            let call = |code: &[u8; 21]| {
                let text = |at: usize| u16::from_be_bytes([code[at], code[at + 1]]);
                let [
                    0x17,
                    1,
                    _,
                    _,
                    1,
                    _,
                    _,
                    1,
                    _,
                    _,
                    3,
                    0,
                    0,
                    0,
                    2..=255,
                    2,
                    _,
                    _,
                    2,
                    _,
                    _,
                ] = code
                else {
                    return None;
                };
                let text_at = |at| texts.get(usize::from(text(at))).cloned();
                Some((area(text(2))?, text_at(16)?, text_at(19)?))
            };
            Some(
                code.windows(21)
                    .filter_map(|w| call(w.try_into().unwrap()))
                    .collect(),
            )
        })
        .unwrap_or_default()
}

/// The texts of a compiled script, and what comes after them.
fn texts(script: &[u8]) -> Option<(Vec<String>, &[u8])> {
    fn text<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
        let (length, next) = rest.split_first_chunk()?;
        let (text, next) = next.split_at_checked(u16::from_be_bytes(*length).into())?;
        *rest = next;
        Some(text)
    }
    // Version, game and time are 12 bytes. Then the names of file, user and computer.
    let mut rest = script.strip_prefix(&[0xFA, 0x57, 0xC0, 0xDE])?.get(12..)?;
    for _ in 0..3 {
        text(&mut rest)?;
    }
    let (count, next) = rest.split_first_chunk()?;
    rest = next;
    let texts = (0..u16::from_be_bytes(*count))
        .map(|_| Some(String::from_utf8_lossy(text(&mut rest)?).into_owned()));
    Some((texts.collect::<Option<_>>()?, rest))
}

/// A list for SlaveTats. One that is damaged does not work there either.
fn in_list(json: &[u8]) -> Vec<(Area, String, String)> {
    let json = json.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(json);
    let list: Vec<Value> = serde_json::from_slice(json).unwrap_or_default();
    let entries = list.iter().filter_map(|entry| {
        let text = |key: &str| entry[key].as_str();
        let area = match text("area")?.to_lowercase().as_str() {
            "body" => Area::Body,
            "hands" => Area::Hands,
            "feet" => Area::Feet,
            "face" => Area::Face,
            _ => return None,
        };
        // Its own menu also shows both, since many sections have a tattoo of the same name.
        let name = format!("{}: {}", text("section")?, text("name")?);
        Some((area, name, format!("{TATTOOS}\\{}", text("texture")?)))
    });
    entries.collect()
}

fn list(files: &Files, folder: &str, ending: &str) -> io::Result<Vec<PathBuf>> {
    let mut all = files.data.files(folder)?;
    all.retain(|(name, _)| name.to_lowercase().ends_with(ending));
    Ok(all.into_iter().map(|(_, file)| file).collect())
}
