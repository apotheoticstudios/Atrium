//! Which rules of all mods do nothing, and why. The programs only write that into their logs.
use crate::person::same;
use atrium_plugins::{Data, Game, Id};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::{fs, io};

#[derive(Debug, Default, Serialize)]
pub struct Report {
    /// Files that were looked at.
    pub files: usize,
    /// Those with something to say.
    pub faults: Vec<File>,
}

#[derive(Debug, Serialize)]
pub struct File {
    file: String,
    program: &'static str,
    /// Why nothing of it is read.
    #[serde(skip_serializing_if = "Option::is_none")]
    unread: Option<String>,
    /// Plugins that are not active, and how many lines name them. Often this is on purpose: the
    /// file is for several mods, and not all of them are there.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    missing: BTreeMap<String, usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    wrong: Vec<Wrong>,
}

#[derive(Debug, Serialize)]
struct Wrong {
    line: usize,
    why: String,
}

pub struct Program {
    name: &'static str,
    pub dll: &'static str,
    /// What the names of its files end with.
    ending: &'static str,
    /// The folder that its newer versions read instead of the Data folder.
    pub folder: &'static str,
}

const SPID: &str = "SPID";
const KID: &str = "KID";
const SWAPPER: &str = "Base Object Swapper";
const SKYPATCHER: &str = "SkyPatcher";

pub const PROGRAMS: [Program; 5] = [
    Program {
        name: SPID,
        dll: "po3_SpellPerkItemDistributor.dll",
        ending: "_DISTR.ini",
        folder: "",
    },
    Program {
        name: KID,
        dll: "po3_KeywordItemDistributor.dll",
        ending: "_KID.ini",
        folder: "KeywordItemDistributor",
    },
    Program {
        name: SWAPPER,
        dll: "po3_BaseObjectSwapper.dll",
        ending: "_SWAP.ini",
        folder: "BaseObjectSwapper",
    },
    Program {
        name: "AnimObject Swapper",
        dll: "po3_AnimObjectSwapper.dll",
        ending: "_ANIO.ini",
        folder: "AnimObjectSwapper",
    },
    Program {
        name: "Crafting Recipe Distributor",
        dll: "po3_CraftingRecipeDistributor.dll",
        ending: "_CRD.ini",
        folder: "CraftingRecipeDistributor",
    },
];

/// `game` must be from `Game::read_everything`.
pub fn check(game: &Game, data: &Path) -> io::Result<Report> {
    let mut report = Report::default();
    let plugins = data.join("SKSE/Plugins");
    for program in &PROGRAMS {
        let reads = dll(&plugins, program.dll)?.map(|dll| program.reads(&dll));
        let (name, ending) = (program.name, program.ending);
        let own = PROGRAMS.iter().filter(|program| !program.folder.is_empty());
        let own = own.map(|program| (program.folder, true));
        for (folder, deep) in [("", false), ("SKSE/Plugins", false)]
            .into_iter()
            .chain(own)
        {
            for path in files(&data.join(folder), deep)? {
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                let is_named = program.is_named(&file);
                if !is_named && !file.to_lowercase().ends_with(&ending.to_lowercase()) {
                    continue;
                }
                let is_in = |folder: &str| path.parent() == Some(&data.join(folder));
                let unread = match reads {
                    None => Some(format!("{name} is not installed.")),
                    // Its mod has it in the right folder too.
                    Some(reads) if !is_in(reads) && data.join(reads).join(&*file).is_file() => {
                        report.files += 1;
                        continue;
                    }
                    Some("") if !is_in("") => Some("It must be in the Data folder itself.".into()),
                    Some(reads) if !is_in(reads) => Some(format!(
                        "This version of {name} only reads the folder {reads}."
                    )),
                    _ if !is_named => Some(format!(
                        "The name must end with {ending}, also in upper and lower case."
                    )),
                    _ => None,
                };
                report.add(game, data, &path, name, unread)?;
            }
        }
    }
    let own = plugins.join("SkyPatcher");
    let dll = dll(&plugins, "SkyPatcher.dll")?.map(|dll| dll.to_ascii_lowercase());
    for path in files(&own, true)? {
        if !path.to_string_lossy().contains(".ini") {
            continue;
        }
        let inside = path.strip_prefix(&own).unwrap_or(&path);
        let folder = inside.iter().next().unwrap_or_default().to_string_lossy();
        let reads = |folder: &str| {
            let folder = format!("skypatcher\\{}", folder.to_lowercase());
            dll.as_ref().is_some_and(|dll| contains(dll, &folder))
        };
        let unread = if dll.is_none() {
            Some("SkyPatcher is not installed.".into())
        } else if inside.iter().count() == 1 {
            Some("It must be in one of SkyPatcher's folders, such as npc.".into())
        // The first is only to be sure that the names of its folders can be seen.
        } else if reads("npc") && !reads(&folder) {
            Some(format!(
                "This version of SkyPatcher does not read the folder {folder}."
            ))
        } else {
            None
        };
        report.add(game, data, &path, SKYPATCHER, unread)?;
    }
    Ok(report)
}

impl Program {
    pub fn is_named(&self, file: &str) -> bool {
        file.contains(self.ending.trim_end_matches(".ini")) && file.ends_with(".ini")
    }

    /// The folder in the Data folder that this version reads. Newer ones have one of their own,
    /// for example KID since 5.0, and its name is in the file of the program.
    pub fn reads(&self, dll: &[u8]) -> &'static str {
        let own = !self.folder.is_empty() && contains(dll, &format!("Data\\{}", self.folder));
        if own { self.folder } else { "" }
    }
}

pub fn dll(plugins: &Path, name: &str) -> io::Result<Option<Vec<u8>>> {
    match fs::read(plugins.join(name)) {
        Ok(dll) => Ok(Some(dll)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn version_of_spid(data: &Data) -> io::Result<Option<[u16; 3]>> {
    let dll = data.find(&format!("SKSE/Plugins/{}", PROGRAMS[0].dll));
    let dll = dll.map(fs::read).transpose()?;
    Ok(dll.and_then(|dll| version(&dll)))
}

/// What is known to go wrong with the clothes in this version of SPID.
pub fn fault_of_spid(version: [u16; 3]) -> Option<String> {
    let what = match version {
        [6, 5..=7, _] | [6, 8, 0..=2] => "can leave people naked. Install the newest one.",
        // Actors that the game loads in the background, repaired after 7.3.3:
        // <https://github.com/powerof3/Spell-Perk-Item-Distributor/pull/98>
        [7, 3, 1..=3] => {
            "sometimes leaves people in their old clothes or without any. That is not because of \
             your rules, and a newer one repairs it."
        }
        old if old < [7, 3, 0] => "does not always put the clothes on. Install 7.3 or newer.",
        _ => return None,
    };
    let [major, minor, patch] = version;
    Some(format!("SPID {major}.{minor}.{patch} {what}"))
}

/// From the part of a program that Windows shows as its version.
/// <https://learn.microsoft.com/en-us/windows/win32/api/verrsrc/ns-verrsrc-vs_fixedfileinfo>
fn version(dll: &[u8]) -> Option<[u16; 3]> {
    let start = 0xFEEF_04BD_u32.to_le_bytes();
    let at = dll.windows(4).position(|part| part == start)?;
    let number = |place| {
        let bytes = dll.get(at + place..at + place + 2)?;
        Some(u16::from_le_bytes(bytes.try_into().ok()?))
    };
    Some([number(10)?, number(8)?, number(14)?])
}

fn contains(dll: &[u8], text: &str) -> bool {
    dll.windows(text.len()).any(|part| part == text.as_bytes())
}

/// The files in a folder, if it is there. `deep` is with all folders in it.
pub fn files(folder: &Path, deep: bool) -> io::Result<Vec<PathBuf>> {
    let (mut folders, mut files) = (vec![folder.to_path_buf()], Vec::new());
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        for entry in entries {
            let path = entry?.path();
            if !path.is_dir() {
                files.push(path);
            } else if deep {
                folders.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

impl Report {
    fn add(
        &mut self,
        game: &Game,
        data: &Path,
        path: &Path,
        program: &'static str,
        unread: Option<String>,
    ) -> io::Result<()> {
        self.files += 1;
        let place = path.strip_prefix(data).unwrap_or(path);
        let mut file = File {
            file: shown(place),
            program,
            unread,
            missing: BTreeMap::new(),
            wrong: Vec::new(),
        };
        if file.unread.is_none() {
            file.look(game, &String::from_utf8_lossy(&fs::read(path)?));
        }
        if file.unread.is_some() || !file.missing.is_empty() || !file.wrong.is_empty() {
            self.faults.push(file);
        }
        Ok(())
    }
}

impl File {
    fn look(&mut self, game: &Game, text: &str) {
        let mut heading = None;
        for (text, line) in text.trim_start_matches('\u{feff}').lines().zip(1..) {
            let text = text.trim();
            if text.is_empty() || text.starts_with([';', '#']) {
                continue;
            }
            if text.starts_with('[') {
                heading = Some(text);
                if self.program == SWAPPER {
                    let mut faults = Vec::new();
                    let name = text
                        .trim_matches(['[', ']'])
                        .split('|')
                        .next()
                        .unwrap_or("");
                    if !["Forms", "References", "Transforms", "Properties"].contains(&name) {
                        faults.push(format!("{SWAPPER} does not know the heading \"{name}\"."));
                    }
                    // Its conditions can also be cells.
                    self.names(game, text, None, &mut faults);
                    self.wrong
                        .extend(faults.into_iter().map(|why| Wrong { line, why }));
                }
                continue;
            }
            let mut faults = Vec::new();
            if let Some(heading) = heading.filter(|_| [SPID, KID].contains(&self.program)) {
                faults.push(format!(
                    "It is below {heading}. {} stops there.",
                    self.program
                ));
            } else {
                match self.program {
                    SPID => faults.extend(spid(game, text)),
                    KID => faults.extend(kid(text)),
                    _ => (),
                }
                self.names(game, text, heading, &mut faults);
            }
            self.wrong
                .extend(faults.into_iter().map(|why| Wrong { line, why }));
        }
    }

    /// Looks for the plugins and the IDs in a line.
    fn names(&mut self, game: &Game, text: &str, heading: Option<&str>, faults: &mut Vec<String>) {
        let old = self.program == SPID && !text.contains('~');
        let text = if old {
            text.replacen(" - ", "~", 1)
        } else {
            text.into()
        };
        let mut missing = BTreeSet::new();
        for (name, digits) in plugins(&text) {
            let Some(plugin) = game.plugin(name) else {
                missing.insert(name.to_string());
                continue;
            };
            let Some(digits) = digits else {
                continue;
            };
            let id = format!("0x{digits}~{name}");
            // The others only take the last digits.
            if self.program == SPID && game.find(&id) != crate::spid::find(game, &id) {
                faults.push(format!("{id} has too many digits for this plugin."));
                continue;
            }
            // What stands in the world is not read here: cells, and the things and people in them.
            let in_world = match self.program {
                SWAPPER => !heading.is_some_and(|heading| heading.starts_with("[Forms")),
                SKYPATCHER => {
                    let file = self.file.to_lowercase();
                    file.contains("/cell/") || file.contains("/reference/")
                }
                _ => false,
            };
            if !in_world && !plugin.broken && !game.find(&id).is_some_and(|id| is_there(game, id)) {
                faults.push(format!("{id} is not in this plugin."));
            }
        }
        for name in missing {
            *self.missing.entry(name).or_default() += 1;
        }
    }
}

/// The first records are in the program of the game and not in its plugins.
fn is_there(game: &Game, id: Id) -> bool {
    id.0 < 0x800 || game.kind(id).is_some()
}

/// The names of plugins in a line, with the digits of the ID: `0x12~Mod.esp`, `Mod.esp|12`,
/// or only `Mod.esp`.
fn plugins(text: &str) -> Vec<(&str, Option<&str>)> {
    let lower = text.to_ascii_lowercase();
    let (mut found, mut from) = (Vec::new(), 0);
    while let Some(dot) = lower[from..].find(".es").map(|at| from + at) {
        let end = dot + 4;
        let is_name = lower[dot + 3..].starts_with(['p', 'm', 'l'])
            && !lower[end..].starts_with(|c: char| c.is_ascii_alphanumeric());
        if !is_name {
            from = dot + 3;
            continue;
        }
        let before = &text[from..dot];
        // Behind "~" a name can have any letter in it.
        let start = match before.find('~') {
            Some(at) => from + at + 1,
            None => {
                from + before
                    .rfind(['|', ',', '+', '*', '=', ':'])
                    .map_or(0, |at| at + 1)
            }
        };
        let name = text[start..end].trim().trim_start_matches('-');
        let is_digit = |c: char| c.is_ascii_hexdigit();
        let digits = if text[..start].ends_with('~') {
            let before = text[..start - 1].trim_end();
            Some(&before[before.trim_end_matches(is_digit).len()..])
        } else {
            let after = text[end..].strip_prefix('|').map(str::trim_start);
            let after = after.map(|after| after.strip_prefix("0x").unwrap_or(after));
            after.map(|after| &after[..after.len() - after.trim_start_matches(is_digit).len()])
        };
        found.push((name, digits.filter(|digits| !digits.is_empty())));
        from = end;
    }
    found
}

fn spid(game: &Game, text: &str) -> Option<String> {
    /// What they give, and the records for it. The first two take anything, or make it.
    const TYPES: [(&str, &str, &[&[u8; 4]]); 12] = [
        ("Form", "", &[]),
        ("Keyword", "", &[]),
        ("Spell", "spell", &[b"SPEL", b"LVSP", b"SCRL"]),
        ("LevSpell", "list of spells", &[b"LVSP"]),
        ("Perk", "perk", &[b"PERK"]),
        ("Shout", "shout", &[b"SHOU"]),
        ("Package", "package", &[b"PACK", b"FLST"]),
        ("Outfit", "outfit", &[b"OTFT"]),
        ("SleepOutfit", "outfit", &[b"OTFT"]),
        ("Faction", "faction", &[b"FACT"]),
        ("Skin", "armour", &[b"ARMO"]),
        (
            "Item",
            "thing to carry",
            &[
                b"ARMO", b"WEAP", b"AMMO", b"MISC", b"KEYM", b"ALCH", b"INGR", b"BOOK", b"SCRL",
                b"SLGM", b"LIGH", b"APPA", b"LVLI",
            ],
        ),
    ];
    let Some((whole, value)) = text.split_once('=') else {
        return Some("It has no \"=\".".into());
    };
    let (whole, value) = (whole.trim(), value.trim());
    let linked = whole
        .strip_prefix("Global")
        .unwrap_or(whole)
        .strip_prefix("Linked");
    let kind = linked.unwrap_or(whole);
    let kind = kind.strip_prefix("Final").unwrap_or(kind);
    let kind = kind.strip_prefix("Death").unwrap_or(kind);
    // How many parts it can have, and which of them are filters.
    let (most, filters) = match (whole, linked) {
        ("ExclusiveGroup", _) => (2, 1..2),
        _ if !TYPES.iter().any(|(name, ..)| *name == kind) => {
            return Some(format!("SPID does not know \"{whole}\"."));
        }
        (_, Some(_)) => (4, 1..2),
        _ => (7, 1..3),
    };
    let mut parts: Vec<_> = value.split('|').map(str::trim).collect();
    if parts.len() > most {
        return Some(format!("It has more than {most} parts."));
    }
    parts.resize(most, "");
    let given = parts[0];
    if given.is_empty() {
        return Some("It gives nothing.".into());
    }
    let is_empty = |text: &str| text.is_empty() || same(text, "none");
    if most < 7 && is_empty(parts[1]) {
        return Some("It has no names behind the \"|\".".into());
    }
    if parts[filters]
        .iter()
        .any(|part| crate::spid::filter(part, true).is_none())
    {
        return Some("There is a comma too many.".into());
    }
    // What has a plugin is looked at with the others, and a keyword that is not there is made.
    let is_made = ["Keyword", "Form"].contains(&kind) || most == 2;
    let has_plugin = given.contains('~') || given.contains(" - ") || given.contains(".es");
    let id = crate::spid::find(game, given);
    if !is_made && !has_plugin && !id.is_some_and(|id| is_there(game, id)) {
        return Some(format!("Nothing has the name {given}."));
    }
    if id.is_some_and(|id| {
        game.outfit(id)
            .is_some_and(|outfit| outfit.items.is_empty())
    }) {
        return Some(format!(
            "The outfit {given} is empty. Who gets it has no clothes on."
        ));
    }
    let record = game.kind(id?)?;
    let (_, what, takes) = TYPES.iter().find(|(name, ..)| *name == kind)?;
    let fits = takes.is_empty() || takes.contains(&&record);
    (!fits).then(|| format!("{given} is no {what}."))
}

fn kid(text: &str) -> Option<String> {
    const TYPES: [&str; 19] = [
        "Armor",
        "Weapon",
        "Ammo",
        "Magic Effect",
        "Potion",
        "Scroll",
        "Location",
        "Ingredient",
        "Book",
        "Misc Item",
        "Key",
        "Soul Gem",
        "Spell",
        "Activator",
        "Flora",
        "Furniture",
        "Race",
        "Talking Activator",
        "Enchantment",
    ];
    let (key, value) = text.split_once('=')?;
    let kind = value.split('|').nth(1).unwrap_or("");
    if key.trim() == "ExclusiveGroup" {
        return kind
            .is_empty()
            .then(|| "It has no names behind the \"|\".".into());
    }
    // Upper and lower case count, and spaces too.
    (!TYPES.contains(&kind)).then(|| format!("KID does not know the type \"{kind}\"."))
}

/// The same on Windows and elsewhere.
fn shown(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
