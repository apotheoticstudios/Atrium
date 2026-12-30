//! Tools that people install as mods, such as Pandora and BodySlide.
//!
//! The program of such a tool is in the Data folder of the game while its mod is deployed.
//! `local_tools` has it as `{data}/` and its path in there, so the list shows it only for profiles
//! that have the mod on, and it is still right after the game moved.
use super::tools::{kind_of, name_of, recognise, tool_status, Known, UNAVAILABLE};
use crate::{
    clothing,
    helper::Helper,
    looks, mod_settings, outfits,
    path_key::fold,
    preview::{data_path, ROOT},
    Failure, Result, Store, Target,
};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::path::{Path, PathBuf};

const IN_DATA: &str = "{data}/";
/// The ones that belong into Data. SSEEdit and DynDOLOD must not be there.
pub(super) const KINDS: [&str; 5] = ["pandora", "fnis", "nemesis", "bodyslide", "outfitstudio"];
/// Programs beside Atrium by their kind. They have no window, so Tools opens one of Atrium.
const BESIDE: [(&str, Helper); 4] = [
    ("clothing", clothing::PROGRAM),
    ("outfits", outfits::PROGRAM),
    ("looks", looks::PROGRAM),
    ("settings", mod_settings::PROGRAM),
];
const UNDEPLOYED: Failure = Failure::new(
    "NOT_DEPLOYED",
    "The mod with this tool is not in the game folder yet. Deploy first, then try again.",
);

/// A tool that the open profile has in one of its mods, and that is not in the list yet.
#[derive(Debug, PartialEq, Serialize)]
pub struct Offer {
    pub kind: &'static str,
    pub name: &'static str,
}

pub(super) struct InMod {
    known: &'static Known,
    /// Where it is below Data.
    path: String,
}

pub(super) fn is_from_mod(path: &str) -> bool {
    path.starts_with(IN_DATA)
}

impl Store {
    /// The programs of known tools in the mods that are on in this profile, one of each kind.
    pub(super) fn in_mods(&self, target: Option<&Target>) -> Result<Vec<InMod>> {
        let Some(target) = target else {
            return Ok(Vec::new());
        };
        let mut query = self.0.prepare(
            "SELECT f.display_path FROM profile_mods p JOIN variant_files f USING(variant_id)
             WHERE p.profile_id=?1 AND p.enabled AND f.path_key LIKE '%.exe'",
        )?;
        let mut found = Vec::new();
        for raw in query.query_map([&target.id], |r| r.get::<_, String>(0))? {
            let Some((path, key)) = data_path(&raw?).filter(|(_, key)| !key.starts_with(ROOT))
            else {
                continue;
            };
            let Some(known) = recognise(Path::new(&path)).filter(|k| KINDS.contains(&k.kind))
            else {
                continue;
            };
            let kind = KINDS.iter().position(|kind| *kind == known.kind);
            // FNIS has one program for users and one for authors, and BodySlide one for 32 bits.
            let rank = (kind, known.rank(Path::new(&path)), !key.contains("64"), key);
            found.push((rank, InMod { known, path }));
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found.dedup_by_key(|(rank, _)| rank.0);
        Ok(found.into_iter().map(|(_, tool)| tool).collect())
    }
    /// The Data folder of the chosen game, in the form that Windows resolves it to.
    pub(super) fn data_folder(&self) -> Result<Option<PathBuf>> {
        let game = self.selected_game()?.filter(|game| game.valid);
        Ok(game.and_then(|game| Path::new(&game.folder).join("Data").canonicalize().ok()))
    }
    pub(super) fn offers(&self, in_mods: &[InMod]) -> Result<Vec<Offer>> {
        let kinds = self.kinds()?;
        let new = in_mods.iter().filter(|t| !kinds.contains(&t.known.kind));
        let mut offers: Vec<_> = new
            .map(|tool| Offer {
                kind: tool.known.kind,
                name: tool.known.name,
            })
            .collect();
        for (kind, program) in &BESIDE {
            if !kinds.contains(kind) && program.find().is_some() {
                let name = name_of(kind).unwrap_or(kind);
                offers.push(Offer { kind, name });
            }
        }
        Ok(offers)
    }
    fn kinds(&self) -> Result<Vec<&'static str>> {
        let mut query = self.0.prepare("SELECT path FROM local_tools")?;
        let paths = query.query_map([], |r| r.get::<_, String>(0))?;
        let paths = paths.collect::<rusqlite::Result<Vec<_>>>()?;
        let known = paths.iter().filter_map(|path| recognise(Path::new(path)));
        Ok(known.map(|known| known.kind).collect())
    }
    /// Adds these tools of the profile to the list, with the arguments that they need. A tool of a
    /// kind that is there already stays as it is.
    pub(super) fn set_up_tools(&self, target: Option<&Target>, kinds: &[String]) -> Result<()> {
        let there = self.kinds()?;
        for tool in self.in_mods(target)? {
            let kind = tool.known.kind;
            if !kinds.iter().any(|wanted| wanted == kind) || there.contains(&kind) {
                continue;
            }
            self.insert_tool(
                tool.known.name,
                &format!("{IN_DATA}{}", tool.path),
                tool.known.arguments,
            )?;
        }
        for (kind, program) in &BESIDE {
            let wanted = kinds.iter().any(|wanted| wanted == kind) && !there.contains(kind);
            if let Some(path) = program.find().filter(|_| wanted) {
                self.insert_tool(name_of(kind).unwrap_or(kind), &path.to_string_lossy(), "")?;
            }
        }
        Ok(())
    }
}

/// Where the program of a saved path is, and what there is to say about it. None if it came with a
/// mod that is not on in the profile. A newer version of the mod can have it in another folder.
pub(super) fn find(
    saved: &str,
    in_mods: &[InMod],
    data: Option<&Path>,
) -> Option<(PathBuf, &'static str)> {
    let Some(old) = saved.strip_prefix(IN_DATA) else {
        let path = PathBuf::from(saved);
        // These are always beside Atrium, which can move.
        let beside = |(kind, _): &&(&str, Helper)| kind_of(&path) == Some(*kind);
        if let Some((_, program)) = BESIDE.iter().find(beside) {
            let there = program.find().map(|path| (path, "ready"));
            return Some(there.unwrap_or((path, "missing")));
        }
        let status = tool_status(&path);
        return Some((path, status));
    };
    let kind = recognise(Path::new(old))?.kind;
    let tool = in_mods.iter().find(|tool| tool.known.kind == kind)?;
    let Some(data) = data else {
        return Some((PathBuf::from(&tool.path), "undeployed"));
    };
    let wanted = data.join(&tool.path);
    // A link could lead out of the game.
    let real = wanted.canonicalize().ok().filter(|real| {
        let inside = real.strip_prefix(data).ok().and_then(Path::to_str);
        inside.is_some_and(|inside| fold(inside) == fold(&tool.path))
    });
    Some(match real.map(|real| (tool_status(&real), real)) {
        None | Some(("missing", _)) => (wanted, "undeployed"),
        Some((status, real)) => (real, status),
    })
}

pub(super) fn unavailable(status: &str) -> Failure {
    match status {
        "undeployed" => UNDEPLOYED,
        _ => UNAVAILABLE,
    }
}

impl Store {
    pub(super) fn insert_tool(&self, name: &str, path: &str, arguments: &str) -> Result<()> {
        add_row(&self.0, name, path, arguments)
    }
}
pub(super) fn add_row(db: &Connection, name: &str, path: &str, arguments: &str) -> Result<()> {
    db.execute(
        "INSERT INTO local_tools(id,name,path,arguments,position)
         VALUES(lower(hex(randomblob(16))),?1,?2,?3,(SELECT COUNT(*) FROM local_tools))
         ON CONFLICT(path) DO NOTHING",
        params![name, path, arguments],
    )?;
    Ok(())
}
