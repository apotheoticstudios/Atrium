//! Does this setup fit the installed Skyrim? Looks at the files that the game would find with the
//! mods of a profile in its folder, and reads no more than the start of each. Runs none of them.
//!
//! SKSE and the game can start with everything that is found here, so these are warnings. Only a
//! start through an SKSE for another version is refused, in `Store::game_path`.
#[cfg(test)]
mod tests;

use super::{distinct, install::Installation, small_text, version::Image, Check, Found};
use crate::{
    archives,
    deployment::InData,
    events::from_hex,
    health::winner,
    library,
    path_key::fold,
    plugins::Plugin,
    preview::{at_top, Analysis, PreviewFile, ROOT},
    profile_data::{self, Group},
    unpack::threads::lock,
    Store,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::{BufReader, Read, Seek},
    path::{Path, PathBuf},
    sync::Mutex,
};

/// Major, minor and build, such as 1.6.1170.
type Version = (u16, u16, u16);

/// The first game version whose SKSE reads data from its plugins instead of asking their code.
const DATA_SINCE: Version = (1, 6, 318);
/// The structures of the game changed here, and plugins have to say that they know.
const NEW_STRUCTURES: Version = (1, 6, 629);
/// The first that reads plugins with version 1.71 in their header.
const LONG_LIGHT: Version = (1, 6, 1130);
/// The Address Library has another format since then.
const NEW_LIBRARY: Version = (1, 7, 99);
/// SKSE takes DLLs from this time for ones that only know the old format, unless they say
/// otherwise. Outside of it, the field holds no time.
const OLD_LIBRARY_BUILDS: std::ops::Range<u32> = 520_128_000..1_748_217_600;
/// A build of the game for GOG or Epic has another number in these bits. Which one this is does
/// not matter here.
const STORE_BITS: u32 = 0xF;

/// The scripts that only SKSE has, the same in every version for this game. Without the first one,
/// SkyUI says "Error code 1". SKSE also has newer ones of some that Skyrim keeps in its archives.
const SCRIPTS: [&str; 23] = [
    "SKSE.pex",
    "ActorValueInfo.pex",
    "ArmorAddon.pex",
    "Art.pex",
    "Camera.pex",
    "ColorComponent.pex",
    "ColorForm.pex",
    "CombatStyle.pex",
    "DefaultObjectManager.pex",
    "EquipSlot.pex",
    "FormType.pex",
    "GameData.pex",
    "HeadPart.pex",
    "Input.pex",
    "ModEvent.pex",
    "NetImmerse.pex",
    "SoundDescriptor.pex",
    "SpawnerTask.pex",
    "StringUtil.pex",
    "TreeObject.pex",
    "UI.pex",
    "UICallback.pex",
    "WornObject.pex",
];

/// Lets older versions of the game read plugins with version 1.71 in their header.
const LONG_LIGHT_HELPER: &str = "backportedeslsupport.dll";

fn version(game: &Installation) -> Option<Version> {
    let mut parts = game.runtime.as_ref()?.split('.').map(str::parse);
    let mut next = || parts.next()?.ok();
    Some((next()?, next()?, next()?))
}

/// Why the SKSE in the game folder cannot start this Skyrim. Its loader works with a single
/// version of the game and needs the DLL for it.
pub(super) fn skse_problem(game: &Installation) -> Option<String> {
    let Some((major, minor, build)) = version(game) else {
        return Some(
            "The version of Skyrim is unknown, so Atrium cannot tell whether it fits.".into(),
        );
    };
    let folder = Path::new(&game.folder);
    let needed = format!("skse64_{major}_{minor}_{build}.dll");
    if folder.join(&needed).is_file() {
        return None;
    }
    Some(format!("The one in the game folder is incomplete or for another version. Get SKSE for Skyrim {major}.{minor}.{build} from skse.silverlock.org, which has the file {needed}."))
}

/// A file, and the version of a mod that has it. None if only the game folder does.
type Owned = (String, Option<String>);

/// What a warning says about a list of files.
fn warning(code: &'static str, label: &str, files: Vec<Owned>, text: [&str; 2]) -> Option<Check> {
    let (files, owners): (Vec<_>, Vec<_>) = files.into_iter().unzip();
    let names = match &files[..] {
        [] => return None,
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [one, two, three] => format!("{one}, {two} and {three}"),
        [one, two, rest @ ..] => format!("{one}, {two} and {} more", rest.len()),
    };
    let [what, advice] = text;
    Some(Check {
        found: Some(Found {
            code,
            mods: distinct(owners.into_iter().flatten()),
            count: files.len(),
            files: files.into_iter().take(100).collect(),
        }),
        ..Check::new(label, "warning", format!("{what}: {names}. {advice}"))
    })
}

/// Where the library keeps the file that the winning mod supplies.
fn blob(library: &Path, file: &PreviewFile) -> Option<PathBuf> {
    library::object(library, &winner(file).digest, false).ok()
}

struct Candidate {
    name: String,
    path: PathBuf,
    /// The version of a mod that it comes from. None if the game folder has it.
    owner: Option<String>,
}

/// What of a profile does not go with a version of Skyrim.
#[derive(Debug, Default, Serialize)]
pub struct Fit {
    /// The mods, by their versions.
    pub mods: Vec<String>,
    /// Those that would work if Address Library had its file for this one.
    pub unaided: Vec<String>,
}

impl Store {
    /// The files directly in a folder of Data that end like this. Those of mods replace those of
    /// the game.
    fn files_in(
        &self,
        analysis: &Analysis,
        data: &Path,
        folder: &str,
        endings: &[&str],
    ) -> Vec<Candidate> {
        let mut found = Vec::new();
        let mut keys = HashSet::new();
        let prefix = match folder {
            "" => String::new(),
            _ => fold(folder) + "/",
        };
        for file in &analysis.files {
            let Some(name) = file.key.strip_prefix(&prefix) else {
                continue;
            };
            if !at_top(name, endings) {
                continue;
            }
            keys.insert(name.to_owned());
            found.extend(blob(&self.1, file).map(|path| Candidate {
                name: file.path[file.path.rfind('/').map_or(0, |at| at + 1)..].to_owned(),
                path,
                owner: Some(file.winner_id.clone()),
            }));
        }
        for entry in fs::read_dir(data.join(folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            let key = fold(&name);
            let path = entry.path();
            if !at_top(&key, endings) || keys.contains(&key) {
                continue;
            }
            // The next deployment takes away what the last one put here.
            let path = match self.in_data(&format!("{prefix}{key}")) {
                Ok(InData::Placed(None)) => continue,
                Ok(InData::Placed(Some(original))) => original,
                Ok(InData::Own) | Err(_) => path,
            };
            // This follows links, as the game does. Other mod managers can use them.
            if path.is_file() {
                found.push(Candidate {
                    name,
                    path,
                    owner: None,
                });
            }
        }
        found.sort_by_cached_key(|file| fold(&file.name));
        found
    }

    /// For callers that hold the library lock.
    pub(super) fn compat_checks(
        &self,
        id: &str,
        game: &Installation,
        plugins: &[Plugin],
        analysis: &Analysis,
    ) -> Vec<Check> {
        let data = Path::new(&game.folder).join("Data");
        let on: Vec<_> = plugins.iter().filter(|plugin| plugin.enabled).collect();
        let mut checks = Vec::new();
        if let Some(version) = version(game) {
            let files = self.files_in(analysis, &data, "SKSE/Plugins", &[".dll", ".bin"]);
            let has = |name| files.iter().any(|file| fold(&file.name) == name);
            if version < LONG_LIGHT && !has(LONG_LIGHT_HELPER) {
                checks.extend(newer_plugins(version, &on));
            }
            checks.extend(skse_plugins(version, game.skse, files));
        }
        let old = on
            .iter()
            .filter(|p| !p.fixed && (1..44).contains(&p.form_version));
        checks.extend(warning(
            "plugin_old",
            "Plugins for the old Skyrim",
            old.map(|plugin| owned(plugin)).collect(),
            [
                "These were saved for the old Skyrim, so that parts of them can be missing or crash the game",
                "Get the version for Special Edition, or open and save the plugin in its Creation Kit.",
            ],
        ));
        let archives = self.files_in(analysis, &data, "", &[".bsa"]);
        // One that is incomplete in another way has a warning already.
        if game.skse && skse_problem(game).is_none() {
            let scripts = self.files_in(analysis, &data, "Scripts", &[".pex"]);
            checks.extend(skse_scripts(&scripts, &archives));
        }
        checks.extend(self.archives(id, &on, archives));
        checks.extend(meshes(&self.1, analysis));
        checks
    }

    /// The part of the checks that depends on the version, for one that is not installed. None if
    /// this is no version.
    pub(super) fn misfits(
        &self,
        game: &Installation,
        plugins: &[Plugin],
        analysis: &Analysis,
    ) -> Option<Fit> {
        let version = version(game)?;
        let (major, minor, build) = version;
        let folder = Path::new(&game.folder);
        let files = self.files_in(
            analysis,
            &folder.join("Data"),
            "SKSE/Plugins",
            &[".dll", ".bin"],
        );
        let has = |name| files.iter().any(|file| fold(&file.name) == name);
        let mut fit = Fit::default();
        if version < LONG_LIGHT && !has(LONG_LIGHT_HELPER) {
            let on = plugins.iter().filter(|plugin| plugin.enabled);
            let newer = on.filter(|plugin| is_newer(plugin));
            fit.mods
                .extend(newer.filter_map(|plugin| plugin.variant_id.clone()));
        }
        let found = sort_out(version, true, files);
        let owners = |files: Vec<Candidate>| files.into_iter().filter_map(|file| file.owner);
        fit.mods.extend(owners(found.refused));
        fit.unaided.extend(owners(found.unaided));
        // SKSE can be a mod too, and works with a single version.
        let own = |name: &str| {
            let key = format!("{ROOT}{name}");
            analysis.files.iter().find(|file| file.key == key)
        };
        let needed = format!("skse64_{major}_{minor}_{build}.dll");
        if let Some(loader) = own(super::install::SKSE) {
            if own(&needed).is_none() && !folder.join(needed).is_file() {
                fit.mods.push(loader.winner_id.clone());
            }
        }
        for list in [&mut fit.mods, &mut fit.unaided] {
            list.sort();
            list.dedup();
        }
        fit.unaided.retain(|id| !fit.mods.contains(id));
        Some(fit)
    }

    fn archives(&self, id: &str, on: &[&Plugin], archives: Vec<Candidate>) -> Vec<Check> {
        let stems: HashSet<String> = on
            .iter()
            .filter_map(|plugin| Some(fold(plugin.name.rsplit_once('.')?.0)))
            .collect();
        let (mut unreadable, mut unused) = (Vec::new(), Vec::new());
        for archive in archives {
            let key = fold(&archive.name);
            let stem = key.strip_suffix(".bsa").unwrap_or(&key);
            let owner = stem.strip_suffix(" - textures").unwrap_or(stem);
            if stems.contains(stem) || stems.contains(owner) {
                if File::open(&archive.path).is_ok_and(|file| !is_readable_archive(file)) {
                    unreadable.push((archive.name, archive.owner));
                }
            // Skyrim.ini lists the archives of the game, which some mods replace.
            } else if archive.owner.is_some() && !stem.starts_with("skyrim - ") {
                unused.push((archive.name, archive.owner));
            }
        }
        if !unused.is_empty() {
            let folder = profile_data::folder(&self.1, id, Group::Ini);
            let files = ["Skyrim.ini", "SkyrimPrefs.ini", "SkyrimCustom.ini"];
            let texts = files.iter().filter_map(|name| {
                let path = folder.as_ref().ok()?.join(name);
                small_text(&path)
            });
            let listed = fold(&texts.collect::<String>());
            unused.retain(|(name, _)| !listed.contains(&fold(name)));
        }
        let unreadable = warning(
            "archive_format",
            "Archives that Skyrim can’t read",
            unreadable,
            [
                "Skyrim Special Edition cannot read these archives, which are damaged or from the old Skyrim",
                "Get the version of the mod for Special Edition.",
            ],
        );
        let unused = warning(
            "archive_unused",
            "Archives that Skyrim ignores",
            unused,
            [
                "Skyrim ignores these archives, because it only loads one along with a plugin of the same name",
                "Turn that plugin on, or disable the mod if you do not need it.",
            ],
        );
        unreadable.into_iter().chain(unused).collect()
    }
}

/// Whether each mesh has strips, by digest. Opening 100,000 of them takes 4 s, and Problems asks
/// again after every change. More threads did not help.
static STRIPS: Mutex<BTreeMap<[u8; 32], bool>> = Mutex::new(BTreeMap::new());

fn meshes(library: &Path, analysis: &Analysis) -> Option<Check> {
    let mut known = lock(&STRIPS);
    let mut files: Vec<_> = analysis.files.iter().collect();
    files.retain(|file| {
        if !file.key.starts_with("meshes/") || !file.key.ends_with(".nif") {
            return false;
        }
        let digest = from_hex(&winner(file).digest).and_then(|bytes| bytes.try_into().ok());
        if let Some(found) = digest.and_then(|digest| known.get(&digest)) {
            return *found;
        }
        let Some(mesh) = blob(library, file).and_then(|path| File::open(path).ok()) else {
            return false;
        };
        let found = has_strips(mesh).unwrap_or(false);
        known.extend(digest.map(|digest| (digest, found)));
        found
    });
    warning(
        "mesh_strips",
        "Meshes for the old Skyrim",
        files
            .iter()
            .map(|file| (file.path.clone(), Some(file.winner_id.clone())))
            .collect(),
        [
            "Skyrim Special Edition does not support the triangle strips in these old meshes, and can crash when it shows them",
            "Convert them with Cathedral Assets Optimizer, or get the version of the mod for Special Edition.",
        ],
    )
}

fn owned(plugin: &Plugin) -> Owned {
    (plugin.name.clone(), plugin.variant_id.clone())
}
/// Whether a plugin has version 1.71 in its header.
fn is_newer(plugin: &Plugin) -> bool {
    (1.705..1.715).contains(&plugin.header_version)
}
fn newer_plugins(version: Version, on: &[&Plugin]) -> Option<Check> {
    let (major, minor, build) = version;
    let newer = on.iter().filter(|plugin| is_newer(plugin));
    warning(
        "plugin_newer",
        "Plugins for a newer Skyrim",
        newer.map(|plugin| owned(plugin)).collect(),
        [
            &format!(
                "Skyrim {major}.{minor}.{build} cannot read plugins that need 1.6.1130 or newer"
            ),
            "Get versions of them for your game, or install Backported Extended ESL Support.",
        ],
    )
}

fn skse_scripts(loose: &[Candidate], archives: &[Candidate]) -> Option<Check> {
    let mut missing: HashSet<_> = SCRIPTS.iter().map(|name| fold(name)).collect();
    for script in loose {
        missing.remove(&fold(&script.name));
    }
    // A mod can also pack them.
    for archive in archives {
        if missing.is_empty() {
            break;
        }
        let open = || {
            let file = File::open(&archive.path).ok()?;
            let size = file.metadata().ok()?.len();
            archives::list(BufReader::new(file), size)
        };
        for ((_, key), _) in open().unwrap_or_default() {
            missing.remove(key.strip_prefix("scripts/").unwrap_or_default());
        }
    }
    let missing = SCRIPTS.iter().filter(|name| missing.contains(&fold(name)));
    warning(
        "skse_scripts",
        "Scripts of SKSE are missing",
        missing.map(|name| (name.to_string(), None)).collect(),
        [
            "Mods such as SkyUI report an error in the game, because Data\\Scripts lacks these files of SKSE",
            "Copy the Data folder of SKSE into the game folder too. It is in the download from skse.silverlock.org.",
        ],
    )
}

/// The file of the Address Library for a version.
fn library_for((major, minor, build): Version) -> String {
    let prefix = if (major, minor, build) < DATA_SINCE {
        "version"
    } else {
        "versionlib"
    };
    format!("{prefix}-{major}-{minor}-{build}-0.bin")
}

/// The DLLs that do not work, by the reason.
#[derive(Default)]
struct Sorted {
    old: Vec<Candidate>,
    damaged: Vec<Candidate>,
    refused: Vec<Candidate>,
    /// They need the Address Library.
    unaided: Vec<Candidate>,
    /// They need SKSE.
    idle: Vec<Candidate>,
}
fn sort_out(version: Version, installed: bool, files: Vec<Candidate>) -> Sorted {
    let library = library_for(version);
    let has_library = files.iter().any(|file| fold(&file.name) == library);
    let mut sorted = Sorted::default();
    for dll in files {
        if !fold(&dll.name).ends_with(".dll") {
            continue;
        }
        // Whatever keeps this file from opening is not a matter of versions.
        let Ok(mut file) = File::open(&dll.path) else {
            continue;
        };
        match examine(&mut file) {
            Dll::Damaged => sorted.damaged.push(dll),
            Dll::Old => sorted.old.push(dll),
            Dll::Helper => (),
            Dll::Plugin { .. } if !installed => sorted.idle.push(dll),
            Dll::Plugin { query, built, data } => {
                match verdict(version, has_library, query, built, data.as_ref()) {
                    Verdict::Loads => (),
                    Verdict::NeedsLibrary => sorted.unaided.push(dll),
                    Verdict::Refused => sorted.refused.push(dll),
                }
            }
        }
    }
    sorted
}

fn skse_plugins(version: Version, installed: bool, files: Vec<Candidate>) -> Vec<Check> {
    let (major, minor, build) = version;
    let library = library_for(version);
    let found = sort_out(version, installed, files);
    let names = |files: Vec<Candidate>| {
        let files = files.into_iter().map(|file| (file.name, file.owner));
        files.collect()
    };
    let game = format!("Skyrim {major}.{minor}.{build}");
    let update = "Get the version of the mod for your game, or disable it.";
    let checks = [
        warning(
            "skse_missing",
            "Mods need SKSE",
            names(found.idle),
            [
                "These do nothing without SKSE, which is not in the game folder",
                &format!("Get SKSE for {game} from skse.silverlock.org."),
            ],
        ),
        warning(
            "address_library",
            "Address Library is missing",
            names(found.unaided),
            [
                &format!(
                    "The file {library} for {game} is missing, and these do not work without it"
                ),
                "Install Address Library for SKSE Plugins from Nexus Mods.",
            ],
        ),
        warning(
            "skse_version",
            "SKSE plugins for another Skyrim",
            names(found.refused),
            [&format!("SKSE does not load these on {game}"), update],
        ),
        warning(
            "skse_32_bit",
            "SKSE plugins for the old Skyrim",
            names(found.old),
            [
                "SKSE does not load these 32-bit files, which are for the old Skyrim",
                update,
            ],
        ),
        warning(
            "skse_damaged",
            "Damaged SKSE plugins",
            names(found.damaged),
            [
                "SKSE cannot load these files, because they are damaged",
                "Download and import the mod again.",
            ],
        ),
    ];
    checks.into_iter().flatten().collect()
}

/// What SKSE can see of a DLL before it runs its code.
enum Dll {
    Damaged,
    /// Made for 32-bit programs, as the old Skyrim was.
    Old,
    /// Not for SKSE, but maybe for another DLL. SKSE leaves it alone.
    Helper,
    Plugin {
        /// Whether it can be asked by the SKSE for Skyrim 1.5.97 and older.
        query: bool,
        built: u32,
        /// What newer ones read. Without it they do not load the plugin.
        data: Option<PluginData>,
    },
}
/// The export SKSEPlugin_Version.
type PluginData = [u8; 0x350];

fn examine(file: &mut (impl Read + Seek)) -> Dll {
    let Some(image) = Image::open(file) else {
        return Dll::Damaged;
    };
    if !image.is_64_bit {
        return Dll::Old;
    }
    let names: [&[u8]; 3] = [
        b"SKSEPlugin_Version\0",
        b"SKSEPlugin_Query\0",
        b"SKSEPlugin_Load\0",
    ];
    let [data, query, load] = image.exports(file, names).unwrap_or_default();
    if data.is_none() && (query.is_none() || load.is_none()) {
        return Dll::Helper;
    }
    Dll::Plugin {
        query: query.is_some() && load.is_some(),
        built: image.built,
        data: data.and_then(|at| image.read(file, at)),
    }
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Loads,
    NeedsLibrary,
    Refused,
}

/// Follows the rules of the SKSE for this version of the game, in its order.
fn verdict(
    game: Version,
    has_library: bool,
    query: bool,
    built: u32,
    data: Option<&PluginData>,
) -> Verdict {
    let number = |at: usize| {
        let bytes = data.and_then(|data| data[at..].first_chunk());
        bytes.map_or(0, |bytes| u32::from_le_bytes(*bytes))
    };
    // How the plugin gets along with other versions: 1 through the Address Library, 2 by itself,
    // and 4 if it knows the new structures. The other field adds 1 for a plugin that uses no
    // structures and 2 for the new format of the Address Library.
    let (ways, more) = (number(0x308), number(0x304));
    let lacks_library = ways & 1 != 0 && !has_library;
    if game < DATA_SINCE {
        // Only its own code knows whether it works with this version. The first SKSE for 1.6
        // loads no plugins at all.
        return match (query, lacks_library) {
            _ if game >= (1, 6, 0) => Verdict::Loads,
            (false, _) => Verdict::Refused,
            (true, true) => Verdict::NeedsLibrary,
            (true, false) => Verdict::Loads,
        };
    }
    let known = if game < NEW_STRUCTURES { 3 } else { 7 };
    let named = data.is_some_and(|data| data[8] != 0);
    if number(0) == 0 || !named || ways & !known != 0 {
        return Verdict::Refused;
    }
    if lacks_library {
        return Verdict::NeedsLibrary;
    }
    let old_library = ways & 1 != 0
        && more & 2 == 0
        && game >= NEW_LIBRARY
        && OLD_LIBRARY_BUILDS.contains(&built);
    if ways & 3 != 0 && !old_library {
        let knows_structures = game < NEW_STRUCTURES || ways & 4 != 0 || more & 1 != 0;
        return if knows_structures {
            Verdict::Loads
        } else {
            Verdict::Refused
        };
    }
    let (major, minor, build) = game;
    let this = u32::from(major) << 24 | u32::from(minor) << 16 | u32::from(build) << 4;
    let mut listed = (0x30C..0x34C)
        .step_by(4)
        .map(number)
        .take_while(|&v| v != 0);
    match listed.any(|version| version & !STORE_BITS == this) {
        true => Verdict::Loads,
        false => Verdict::Refused,
    }
}

/// Skyrim SE has its own version of the format. The old Skyrim has 104.
fn is_readable_archive(mut file: impl Read) -> bool {
    let mut start = [0; 8];
    file.read_exact(&mut start).is_ok() && start == *b"BSA\0\x69\0\0\0"
}

/// Whether the list of block types at the start of a mesh has strips. None if this is no mesh or
/// the list is longer than usual.
// shortcut: strips can also be inside a skin, read whole meshes to find those once this is not enough
fn has_strips(file: impl Read) -> Option<bool> {
    let mut start = Vec::with_capacity(4096);
    file.take(4096).read_to_end(&mut start).ok()?;
    let line = b"Gamebryo File Format, Version 20.2.0.7\n";
    // Version, byte order, version for Bethesda, number of blocks and version of the format.
    let mut rest = start.strip_prefix(line)?.get(17..)?;
    for _author_and_scripts in 0..3 {
        let (&length, tail) = rest.split_first()?;
        rest = tail.get(usize::from(length)..)?;
    }
    let (count, mut rest) = rest.split_first_chunk()?;
    for _ in 0..u16::from_le_bytes(*count) {
        let (length, tail) = rest.split_first_chunk()?;
        let (name, tail) = tail.split_at_checked(u32::from_le_bytes(*length) as usize)?;
        if name == b"NiTriStrips" {
            return Some(true);
        }
        rest = tail;
    }
    Some(false)
}
