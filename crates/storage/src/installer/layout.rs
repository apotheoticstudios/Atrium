//! Finds the folder of an archive that belongs into Data. Authors pack that folder itself, the
//! game folder around it, or either of them inside others. Files for the game folder itself get
//! into a folder Root, see `data_path`.
use super::{
    choose::Kind,
    config::{Choosable, Config, Group, Item, Rule, Step},
    Files, LeftOut,
};
use crate::{deployment::is_reserved, launcher::programs, path_key::fold};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::Path,
};

/// Folders that Skyrim, SKSE and common tools read in Data. No word that a folder of any other
/// kind could have as well, such as tools or docs.
pub(super) const FOLDERS: [&str; 58] = [
    "animobjectswapper",
    "asi",
    "autobody",
    "baseobjectswapper",
    "bash patches",
    "bashtags",
    "calientetools",
    "craftingrecipedistributor",
    "dialogueviews",
    "distantland",
    "distantlod",
    "dllplugins",
    "dragonbornvoiceover",
    "dyndolod",
    "edit scripts",
    "facegen",
    "fonts",
    "grass",
    "ini tweaks",
    "interface",
    "keyworditemdistributor",
    "kiloader",
    "kreate",
    "lightplacer",
    "lodsettings",
    "lsdata",
    "mainmenuvideo",
    "mainmenuwallpapers",
    "mapmarkers",
    "mapweathers",
    "materials",
    "mcm",
    "menus",
    "meshes",
    "music",
    "nemesis_engine",
    "netscriptframework",
    "osa",
    "ostim",
    "pandora_engine",
    "particlelights",
    "pbrmaterialobjects",
    "pbrnifpatcher",
    "pbrtexturesets",
    "platform",
    "prismaui",
    "scripts",
    "seasons",
    "seq",
    "shaders",
    "shadersfx",
    "skse",
    "skyproc patchers",
    "sound",
    "strings",
    "textures",
    "trees",
    "video",
];
/// Folders that explain a mod or its making, and that can have folders with known names. The one of
/// ENB is for games that cannot load its DLL.
const ASIDE: [&str; 10] = [
    "docs",
    "fomod",
    "images",
    "injectorversion",
    "omod conversion data",
    "screenshots",
    "source code",
    "src",
    "wizard images",
    "__macosx",
];

pub(super) const BESIDE: &str =
    "May belong beside SkyrimSE.exe. Copy it there yourself if the mod needs it.";
pub(super) const AS_PACKED: &str = "Nothing in this archive looks like files for Skyrim, so they go into Data just as they are packed. Check them before you use this mod.";
pub(super) const PACKED_TWICE: &str = "There is another archive in this one, which Atrium does not unpack. Remove this mod, unpack the archive yourself and add the one inside.";

fn known(name: &str, folder: bool) -> bool {
    match folder {
        true => FOLDERS.binary_search(&name).is_ok(),
        false => [".esp", ".esm", ".esl", ".bsa"]
            .iter()
            .any(|end| name.ends_with(end)),
    }
}
/// Whether Skyrim or a tool would look for a file with this key in Data.
pub(crate) fn is_known(key: &str) -> bool {
    match key.split_once('/') {
        Some((top, _)) => top == "root" || known(top, true),
        None => known(key, false),
    }
}
/// What systems and mod managers leave behind, and the programs of the game itself.
fn leftover(name: &str, folder: bool) -> bool {
    match folder {
        true => matches!(name, "fomod" | "__macosx"),
        false => {
            matches!(
                name,
                "thumbs.db"
                    | "desktop.ini"
                    | ".ds_store"
                    | "meta.ini"
                    | "__folder_managed_by_vortex"
            ) || is_reserved(name)
        }
    }
}
/// Skyrim, Windows, SKSE, ENB and ReShade look for these beside SkyrimSE.exe and never in Data.
fn beside_game(name: &str, folder: bool) -> bool {
    if folder {
        return matches!(name, "enbseries" | "enbcache" | "reshade-shaders");
    }
    let is = |start: &str, ends: &[&str]| {
        name.starts_with(start) && ends.iter().any(|end| name.ends_with(end))
    };
    matches!(
        name,
        "bink2w64.dll"
            | "d3d11.dll"
            | "d3dcompiler_46e.dll"
            | "d3dx9_42.dll"
            | "dinput8.dll"
            | "enblocal.ini"
            | "enbseries.ini"
            | "tbb.dll"
            | "tbbmalloc.dll"
            | "version.dll"
            | "winhttp.dll"
            | "xinput1_3.dll"
    ) || is("dxgi.", &[""])
        || is("skse64_", &[".dll", ".exe"])
        || is("reshade", &[".dll", ".ini"])
        || is("enb", &[".dll", ".exe", ".fx", ".fxh"])
}
fn is_setting(name: &str, folder: bool) -> bool {
    !folder && name.ends_with(".ini") && !leftover(name, false)
}

/// The name of whatever `key` leads to inside the folder `base`, and whether that is a folder.
fn top<'a>(key: &'a str, base: &str) -> (&'a str, bool) {
    let rest = &key[base.len()..];
    match rest.split_once('/') {
        Some((name, _)) => (name, true),
        None => (rest, false),
    }
}

/// The folders nearest to the top that have something of a kind. Each ends with a slash, except
/// for the top itself.
fn nearest(files: &Files, is: impl Fn(&str, bool) -> bool) -> BTreeSet<&str> {
    let mut roots = BTreeSet::new();
    let mut nearest = usize::MAX;
    for file in &files.list {
        let mut start = 0;
        for depth in 0..=nearest {
            let (name, folder) = top(&file.key, &file.key[..start]);
            let fits = is(name, folder);
            if fits {
                if depth < nearest {
                    nearest = depth;
                    roots.clear();
                }
                roots.insert(&file.key[..start]);
            }
            if fits || !folder || name.starts_with("--") || ASIDE.contains(&name) {
                break;
            }
            start += name.len() + 1;
        }
    }
    roots
}

/// Which program an archive is that must not be in Data, such as SSEEdit, with its files as they are
/// in its own folder. None if anything beside the program belongs into Data.
pub(super) fn program(files: &Files) -> Option<(&'static str, Vec<(usize, String)>)> {
    let mut found = BTreeSet::new();
    for file in files.list.iter().filter(|file| file.key.ends_with(".exe")) {
        match programs::kind(Path::new(&file.key)) {
            Some(kind) => {
                let folder = file.key.rfind('/').map_or(0, |end| end + 1);
                let folder = &file.key[..folder];
                found.insert((folder.matches('/').count(), folder, kind));
            }
            // Pandora and its like only work in there.
            None if programs::is_for_data(Path::new(&file.key)) => return None,
            None => (),
        }
    }
    let &(depth, own, kind) = found.first()?;
    if found
        .iter()
        .any(|(at, folder, _)| *at == depth && *folder != own)
    {
        return None;
    }
    let for_data = |name: &str, folder: bool| match folder {
        // The programs have folders with these names themselves.
        true => {
            matches!(name, "data" | "root")
                || known(name, true) && !matches!(name, "edit scripts" | "dyndolod")
        }
        false => known(name, false),
    };
    for file in &files.list {
        let mut start = 0;
        // What is deeper in the folder of the program is a part of it.
        while !(start > own.len() && file.key[..start].starts_with(own)) {
            let (name, folder) = top(&file.key, &file.key[..start]);
            if for_data(name, folder) {
                return None;
            }
            if !folder {
                break;
            }
            start += name.len() + 1;
        }
    }
    let below = files.below(own.trim_end_matches('/'));
    let inside = |at: usize| {
        let path = files.list[at].path.splitn(depth + 1, '/').last();
        (at, path.unwrap_or_default().to_owned())
    };
    let own = below.map(inside).filter(|(_, path)| {
        let (name, folder) = top(path, "");
        !leftover(&name.to_lowercase(), folder)
    });
    Some((kind, own.collect()))
}

/// What a folder of the archive has for Data, and for the folder of SkyrimSE.exe.
fn contents(files: &Files, root: &str, for_data: bool) -> Vec<Item> {
    let mut found = BTreeMap::new();
    for at in files.below(root.trim_end_matches('/')) {
        let file = &files.list[at];
        found.entry(top(&file.key, root)).or_insert(at);
    }
    let item = |base: &str, name: &str, at: usize, into: &str| {
        let depth = base.matches('/').count();
        let path = files.list[at].path.split('/').nth(depth);
        Item {
            source: format!("{base}{name}"),
            dest: format!("{into}{}", path.unwrap_or(name)),
            ..Item::default()
        }
    };
    let mut items = Vec::new();
    let inner = found.contains_key(&("data", true));
    for (&(name, folder), &at) in &found {
        let around = inner || !for_data;
        let beside = beside_game(name, folder)
            || (around && !folder && name.ends_with(".dll") && !leftover(name, false))
            || (!for_data && is_setting(name, folder));
        let fits = match inner {
            true => known(name, folder) || (folder && name == "root"),
            false => for_data && !leftover(name, folder) && !name.ends_with(".dll"),
        };
        if beside {
            items.push(item(root, name, at, "Root/"));
        } else if fits {
            items.push(item(root, name, at, ""));
        }
    }
    // Last, so that these win over the same file beside Data.
    if inner {
        let base = format!("{root}data/");
        let mut seen = HashSet::new();
        for at in files.below(base.trim_end_matches('/')) {
            let (name, folder) = top(&files.list[at].key, &base);
            if seen.insert(name) && !leftover(name, folder) {
                let into = if beside_game(name, folder) {
                    "Root/"
                } else {
                    ""
                };
                items.push(item(&base, name, at, into));
            }
        }
    }
    items
}

/// The kind of archive, what it installs, and what it leaves out.
pub(super) fn guess(files: &Files) -> (&'static str, Config, Vec<LeftOut>, bool) {
    let mut roots = nearest(files, |name, folder| {
        known(name, folder) || (folder && matches!(name, "data" | "root"))
    });
    let mut beside = nearest(files, beside_game);
    // Many mods have an INI file, but so do others, so it only counts if there is nothing else.
    if roots.is_empty() && beside.is_empty() {
        roots = nearest(files, is_setting);
    }
    let unknown = roots.is_empty() && beside.is_empty();
    if unknown {
        roots.insert("");
    }
    let mut config = Config::default();
    let mut used = HashSet::new();
    let mut take = |root: &str, for_data: bool| {
        let items = contents(files, root, for_data);
        for item in &items {
            used.extend(files.file(&item.source));
            used.extend(files.below(&item.source));
        }
        items
    };
    // Those of the game folder around the folders for Data come along with any of them.
    beside.retain(|root| !roots.iter().any(|known| root.starts_with(known)));
    let depth = |root: &&str| root.matches('/').count();
    let deepest = roots.first().map_or(usize::MAX, depth);
    beside.retain(|root| {
        let around = roots.iter().any(|known| known.starts_with(root));
        if around {
            config.required.extend(take(root, false));
        }
        !around && depth(root) <= deepest
    });
    let all: BTreeSet<_> = roots.union(&beside).copied().collect();
    let kind = if all.len() < 2 {
        for root in &all {
            config.required.extend(take(root, roots.contains(root)));
        }
        "plain"
    } else {
        // Several folders that each could be Data are the packages of Wrye Bash. Later ones
        // replace files of earlier ones, which is what the numbers in their names are for.
        let mut options: Vec<_> = all
            .iter()
            .map(|root| {
                let option = Choosable {
                    name: shown(files, &all, root),
                    description: String::new(),
                    image: None,
                    kind: Kind::Optional,
                    kinds: Vec::new(),
                    files: take(root, roots.contains(root)),
                    flags: Vec::new(),
                };
                (option, roots.contains(root))
            })
            .collect();
        options.sort_by_cached_key(|(option, _)| fold(&option.name));
        for (option, _) in options.iter_mut().filter(|(o, _)| o.name.starts_with("00")) {
            option.kind = Kind::Recommended;
        }
        // The current page takes what is suggested, and nothing at all is no mod.
        if options.iter().all(|(o, _)| o.kind == Kind::Optional) {
            let first = options.iter().position(|(_, for_data)| *for_data);
            options[first.unwrap_or(0)].0.kind = Kind::Recommended;
        }
        config.steps.push(Step {
            groups: vec![Group {
                name: String::new(),
                rule: Rule::Any,
                options: options.into_iter().map(|(option, _)| option).collect(),
            }],
            ..Step::default()
        });
        "packages"
    };
    (kind, config, left_out(files, &used), unknown)
}

/// The name of a package, or its whole path if packages are in different folders.
fn shown(files: &Files, roots: &BTreeSet<&str>, root: &str) -> String {
    let parent = |root: &str| root.trim_end_matches('/').rfind('/');
    let same = roots.iter().all(|other| {
        parent(other) == parent(root)
            && other[..parent(other).unwrap_or(0)] == root[..parent(root).unwrap_or(0)]
    });
    let at = files.below(root.trim_end_matches('/')).next();
    let path = at.map_or("", |at| &files.list[at].path);
    let depth = root.matches('/').count();
    let names: Vec<_> = path.split('/').take(depth).collect();
    names[if same { depth - 1 } else { 0 }..].join("/")
}

/// Names a folder once instead of each file in it.
fn left_out(files: &Files, used: &HashSet<usize>) -> Vec<LeftOut> {
    let parents: HashSet<&str> = used
        .iter()
        .flat_map(|&at| {
            let key = files.list[at].key.as_str();
            key.match_indices('/').map(|(end, _)| &key[..end])
        })
        .collect();
    let mut found: BTreeMap<&str, LeftOut> = BTreeMap::new();
    for (at, file) in files.list.iter().enumerate() {
        if used.contains(&at) {
            continue;
        }
        let mut folders = file.key.match_indices('/').map(|(end, _)| end);
        let end = folders.find(|&end| !parents.contains(&file.key[..end]));
        let key = &file.key[..end.unwrap_or(file.key.len())];
        let name = key.rsplit_once('/').map_or(key, |(_, name)| name);
        let depth = key.matches('/').count() + 1;
        let entry = found.entry(key).or_insert_with(|| LeftOut {
            path: file
                .path
                .split('/')
                .take(depth)
                .collect::<Vec<_>>()
                .join("/"),
            files: 0,
            reason: if end.is_none() && is_reserved(name) {
                "Atrium never replaces the program of the game."
            } else if beside_game(name, end.is_some()) || name.ends_with(".dll") {
                BESIDE
            } else {
                "Not part of what goes into Data."
            },
        });
        entry.files += 1;
    }
    found.into_values().collect()
}
