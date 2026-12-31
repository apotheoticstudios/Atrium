//! The saves of a profile, and which plugins each of them needs that the profile does not load.
//!
//! Only reads files with .ess that are directly in the profile's own folder for saves. A save
//! starts with a few facts, a picture, and then the names of its plugins. Those come first in the
//! part that is usually compressed, so that nothing behind them has to be read.
#[cfg(test)]
mod tests;

use crate::{
    check, library,
    path_key::fold,
    plugins::{decode, Plugin},
    preview::Analysis,
    profile_data::{self, Group},
    Failure, Result, Store, Target,
};
use flate2::read::ZlibDecoder;
use serde::Serialize;
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
    time::UNIX_EPOCH,
};

const DAMAGED: &str =
    "Atrium cannot read this save. It is damaged, in use, or from a newer version of Skyrim.";
const MAGIC: &[u8; 13] = b"TESV_SAVEGAME";
/// 255 regular and 4,096 light plugins with the longest names that Windows allows need half of it.
const LONGEST_LISTS: u32 = 2 << 20;
/// No save is this long, so that a longer step can only be damage.
const LONGEST_STEP: usize = 1 << 30;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Save {
    /// Name of the file, with .ess.
    pub file: String,
    /// When the file was last written, in seconds since 1970. An import keeps it.
    pub time: u64,
    pub bytes: u64,
    /// Whether SKSE has data of its own for this save. Without it, mods that use SKSE can forget
    /// things.
    pub co_save: bool,
    /// None if the save cannot be read. `problem` then says so.
    pub details: Option<Details>,
    pub problem: Option<&'static str>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub number: u32,
    pub character: String,
    pub level: u32,
    pub place: String,
    /// The game's own name for it, such as NordRace.
    pub race: String,
    /// Hours, minutes and seconds as the game writes them, such as 012.34.56.
    pub played: String,
    /// How many plugins it was made with.
    pub plugins: usize,
    /// Those that the profile does not load now.
    pub missing: Vec<Missing>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    pub name: String,
    /// It was a light plugin when the game was saved.
    pub light: bool,
    /// The profile has it, but it is off.
    pub off: bool,
}

impl Store {
    /// The saves of a profile, newest first. `analysis` is the result of a check of that profile.
    pub fn saves(&self, target: &Target, analysis: &Analysis) -> Result<Vec<Save>> {
        let _guard = library::lock(&self.1)?;
        check(&self.0, target)?;
        let plugins = self.load_order(&target.id, analysis)?;
        let on = |plugin: &Plugin| (fold(&plugin.name), plugin.enabled);
        let plugins: HashMap<_, _> = plugins.iter().map(on).collect();
        let folder = profile_data::folder(&self.1, &target.id, Group::Saves)?;
        let mut names = HashSet::new();
        let mut saves = Vec::new();
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let file = entry.file_name().to_string_lossy().into_owned();
            let key = fold(&file);
            // A save can disappear while this runs, and one that cannot be asked hides no other.
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            if key.ends_with(".ess") {
                let written = meta.modified().ok();
                let since = written.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
                let opened = File::open(entry.path()).ok();
                let details = opened.and_then(|file| read(BufReader::new(file), &plugins));
                saves.push(Save {
                    file,
                    time: since.map_or(0, |since| since.as_secs()),
                    bytes: meta.len(),
                    co_save: false,
                    problem: details.is_none().then_some(DAMAGED),
                    details,
                });
            }
            names.insert(key);
        }
        for save in &mut saves {
            let key = fold(&save.file);
            save.co_save = names.contains(&format!("{}.skse", &key[..key.len() - 4]));
        }
        saves.sort_by_cached_key(|save| {
            let number = save.details.as_ref().map(|details| details.number);
            Reverse((save.time, number, save.file.clone()))
        });
        Ok(saves)
    }
}

/// The names of the characters in the saves of a profile. They are private.
pub(crate) fn characters(library: &Path, profile: &str) -> Vec<String> {
    let folder = library.join("profiles").join(profile).join("saves");
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let files = entries.filter_map(|entry| File::open(entry.path()).ok());
    let names: HashSet<_> = files
        .filter_map(|file| name(&mut BufReader::new(file)))
        .collect();
    names.into_iter().collect()
}
fn name(file: &mut impl Read) -> Option<String> {
    let magic = number(file)? == *MAGIC;
    // The size of the header, the version and the number of the save.
    number::<12>(file)?;
    text(file).filter(|_| magic)
}

/// Whether the character in the newest save of a profile is a woman.
pub(crate) fn plays_woman(library: &Path, profile: &str) -> Option<bool> {
    let folder = library.join("profiles").join(profile).join("saves");
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut saves: Vec<_> = entries
        .filter(|entry| fold(&entry.file_name().to_string_lossy()).ends_with(".ess"))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    saves.sort();
    let mut newest = saves.into_iter().rev();
    newest.find_map(|(_, path)| is_woman(&mut BufReader::new(File::open(path).ok()?)))
}
fn is_woman(file: &mut impl Read) -> Option<bool> {
    name(file)?;
    // The level, the place, the time played and the race.
    long(file)?;
    for _ in 0..3 {
        text(file)?;
    }
    short(file).map(|sex| sex == 1)
}

/// A plugin that a save needs and the profile does not load, and what has it.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Needed {
    #[serde(flatten)]
    pub plugin: Missing,
    /// Versions of mods in the library, those of this profile first.
    pub mods: Vec<String>,
}

impl Store {
    /// What to turn on so that a save finds all of its plugins.
    pub fn needed_by_save(
        &self,
        target: &Target,
        analysis: &Analysis,
        file: &str,
    ) -> Result<Vec<Needed>> {
        let mut saves = self.saves(target, analysis)?.into_iter();
        let save = saves.find(|save| save.file == file);
        let save = save.ok_or(Failure::new("MISSING_SAVE", "This save is gone."))?;
        let details = save.details.ok_or(Failure::new("DAMAGED_SAVE", DAMAGED))?;
        let mut needed = Vec::new();
        for plugin in details.missing {
            needed.push(Needed {
                mods: self.mods_with(&target.id, &plugin.name)?,
                plugin,
            });
        }
        Ok(needed)
    }
    /// The versions in the library that have a plugin, those of this profile first.
    pub(crate) fn mods_with(&self, profile: &str, plugin: &str) -> Result<Vec<String>> {
        let mut find = self.0.prepare_cached(
            "SELECT f.variant_id FROM variant_files f LEFT JOIN profile_mods p
             ON p.variant_id=f.variant_id AND p.profile_id=?2
             WHERE f.path_key IN (?1,'data/'||?1) ORDER BY p.variant_id IS NULL,f.variant_id",
        )?;
        let mods = find.query_map([&fold(plugin), profile], |r| r.get(0))?;
        Ok(mods.collect::<rusqlite::Result<_>>()?)
    }
}

fn number<const N: usize>(from: &mut impl Read) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    from.read_exact(&mut bytes).ok()?;
    Some(bytes)
}
fn short(from: &mut impl Read) -> Option<u16> {
    number(from).map(u16::from_le_bytes)
}
fn long(from: &mut impl Read) -> Option<u32> {
    number(from).map(u32::from_le_bytes)
}
fn text(from: &mut impl Read) -> Option<String> {
    let mut bytes = vec![0; short(from)?.into()];
    from.read_exact(&mut bytes).ok()?;
    Some(decode(&bytes))
}

/// `plugins` says of each one that the profile has whether it is on.
fn read(mut file: impl Read + Seek, plugins: &HashMap<String, bool>) -> Option<Details> {
    if number(&mut file)? != *MAGIC {
        return None;
    }
    let length = long(&mut file)?;
    let version = long(&mut file)?;
    let mut details = Details {
        number: long(&mut file)?,
        character: text(&mut file)?,
        level: long(&mut file)?,
        place: text(&mut file)?,
        played: text(&mut file)?,
        race: text(&mut file)?,
        plugins: 0,
        missing: Vec::new(),
    };
    // Sex, two numbers for the experience and a time that not all tools agree on.
    number::<18>(&mut file)?;
    let (width, height) = (long(&mut file)?, long(&mut file)?);
    // Skyrim SE also opens saves of the old Skyrim, which are version 9 and never compressed.
    let special = version >= 12;
    let compression = if special { short(&mut file)? } else { 0 };
    let depth = if special { 4 } else { 3 };
    let picture = u64::from(width)
        .checked_mul(height.into())?
        .checked_mul(depth)?;
    let start = (MAGIC.len() as u64 + 4 + u64::from(length)).checked_add(picture)?;
    // The size of the rest before and after compression.
    let packed = start.checked_add(8)?;

    let read_lists = |file: &mut _, compression, start| {
        let size = u32::from_le_bytes(*body(file, compression, start, 5)?.last_chunk()?);
        let size = Some(size).filter(|&size| size <= LONGEST_LISTS)?;
        lists(
            &body(file, compression, start, 5 + u64::from(size))?,
            special,
        )
    };
    let (regular, light) = match compression {
        // Tools do not agree on whether these saves have the two sizes, too.
        0 => read_lists(&mut file, 0, start).or_else(|| read_lists(&mut file, 0, packed))?,
        _ => read_lists(&mut file, compression, packed)?,
    };
    details.plugins = regular.len() + light.len();
    let regular = regular.into_iter().map(|name| (name, false));
    let all = regular.chain(light.into_iter().map(|name| (name, true)));
    details.missing = all
        .filter_map(|(name, light)| {
            let on = plugins.get(&fold(&name));
            let off = on.is_some();
            (on != Some(&true)).then_some(Missing { name, light, off })
        })
        .collect();
    Some(details)
}

/// Exactly this many bytes from the start of the part behind the picture.
fn body(
    file: &mut (impl Read + Seek),
    compression: u16,
    start: u64,
    length: u64,
) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    match compression {
        0 => file.take(length).read_to_end(&mut bytes).ok()?,
        1 => {
            let mut plain = ZlibDecoder::new(file).take(length);
            plain.read_to_end(&mut bytes).ok()?
        }
        2 => lz4(file, length as usize, &mut bytes)?,
        _ => return None,
    };
    (bytes.len() as u64 == length).then_some(bytes)
}

/// The names of the regular and the light plugins. None unless they take up all of the bytes.
fn lists(mut body: &[u8], special: bool) -> Option<(Vec<String>, Vec<String>)> {
    let [form_version, ..] = number::<5>(&mut body)?;
    let [count] = number(&mut body)?;
    let regular = (0..count).map(|_| text(&mut body)).collect::<Option<_>>()?;
    let count = match special && form_version >= 78 {
        true => short(&mut body)?,
        false => 0,
    };
    let light = (0..count).map(|_| text(&mut body)).collect::<Option<_>>()?;
    body.is_empty().then_some((regular, light))
}

/// Unpacks the start of an LZ4 block until there are `limit` bytes. The block repeats two steps:
/// take some bytes as they are, then repeat some that came before. A first byte has both lengths.
fn lz4(from: &mut impl Read, limit: usize, out: &mut Vec<u8>) -> Option<usize> {
    // The length goes on in more bytes for as long as these are full.
    fn whole(from: &mut impl Read, start: u8) -> Option<usize> {
        let mut length = usize::from(start);
        let mut more = start == 15;
        while more {
            let [byte] = number(from)?;
            length += usize::from(byte);
            more = byte == 255 && length < LONGEST_STEP;
        }
        Some(length)
    }
    while out.len() < limit {
        let [lengths] = number(from)?;
        let room = limit - out.len();
        let literal = whole(from, lengths >> 4)?.min(room);
        if from.by_ref().take(literal as u64).read_to_end(out).ok()? < literal {
            return None;
        }
        if out.len() == limit {
            break;
        }
        let back = usize::from(short(from)?);
        let start = out.len().checked_sub(back).filter(|_| back != 0)?;
        let room = limit - out.len();
        let repeated = (whole(from, lengths & 15)? + 4).min(room);
        // What this adds can be repeated by the same step.
        for at in start..start + repeated {
            out.push(out[at]);
        }
    }
    Some(limit)
}
