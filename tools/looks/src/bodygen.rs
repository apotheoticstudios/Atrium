//! The BodyGen of RaceMenu: files in the folder of a plugin that give NPCs a shape by chance. How
//! they are read is as in the source of RaceMenu.
use crate::files::Files;
use crate::racemenu::Settings;
use crate::rules::Sex;
use atrium_plugins::{Game, Id, Npc, Part};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;

const FOLDER: &str = "meshes\\actors\\character\\bodygendata";
/// The skeleton XPMSSE keeps the places of weapons and of magic in the same way.
const NO_SHAPES: [&str; 2] = ["rmw", "rmf"];

/// Whom a line of `morphs.ini` is about.
// shortcut: a line about a list of NPCs is skipped, so they can get a shape from us as well.
struct Line {
    npc: Option<Id>,
    sex: Option<Sex>,
    plugin: Option<String>,
    race: Option<Id>,
    /// All of them.
    factions: Vec<Id>,
    shapes: bool,
}

#[derive(Default)]
pub struct BodyGen(Vec<Line>);

impl BodyGen {
    pub fn read(files: &Files, game: &Game) -> io::Result<Self> {
        let mut all = Self::default();
        if Settings::read(files)?.is_off("Features", "bEnableBodyGen") {
            return Ok(all);
        }
        let plugins = || game.plugins.iter().map(|plugin| plugin.name.to_lowercase());
        let path = |plugin: &str, file: &str| format!("{FOLDER}\\{plugin}\\{file}.ini");
        let paths = plugins().flat_map(|p| [path(&p, "templates"), path(&p, "morphs")]);
        let paths: BTreeSet<_> = paths.collect();
        let mut texts = HashMap::new();
        files.read_all(&paths, |name, text| {
            texts.insert(name.to_owned(), String::from_utf8_lossy(text).into_owned());
        })?;
        let texts = &texts;
        let lines = |file: &'static str| {
            let paths = plugins().map(move |plugin| path(&plugin, file));
            let texts = paths.filter_map(|path| texts.get(&path));
            texts.flat_map(|text| text.lines()).map(str::trim)
        };
        let sides = |line: &'_ str| {
            let (left, right) = line.split_once('=').unwrap_or((line, ""));
            (left.trim().to_owned(), right.to_owned())
        };

        // Those that change the shape. A later one with the same name takes its place.
        let mut templates = HashSet::new();
        for (name, morphs) in lines("templates").map(sides) {
            let mut morphs = morphs
                .split(['/', ',', '|'])
                .map(|morph| morph.trim().to_lowercase());
            let shapes = |m: String| !m.is_empty() && !NO_SHAPES.iter().any(|no| m.starts_with(no));
            if morphs.any(shapes) {
                templates.insert(name.to_lowercase());
            } else {
                templates.remove(&name.to_lowercase());
            }
        }
        for (who, given) in lines("morphs").map(sides) {
            let mut given = given
                .split([',', '|'])
                .map(|name| name.trim().to_lowercase());
            let shapes = given.any(|name| templates.contains(&name));
            all.0.extend(line(&who, shapes, game));
        }
        Ok(all)
    }

    /// If RaceMenu shapes this one. The last line that fits counts.
    pub fn shapes(&self, game: &Game, npc: &Npc, sex: Sex) -> bool {
        let all = |part, fits: &dyn Fn(&Npc) -> bool| game.sources(npc, part).into_iter().all(fits);
        let fits = |line: &&Line| {
            line.npc.is_none_or(|id| id == npc.id)
                && line.sex.is_none_or(|wanted| wanted == sex)
                && line.plugin.as_ref().is_none_or(|plugin| {
                    let home = game.home(npc.id);
                    home.is_some_and(|home| home.name.eq_ignore_ascii_case(plugin))
                })
                && (line.race.is_none() || all(Part::Traits, &|from| from.race == line.race))
                && line
                    .factions
                    .iter()
                    .all(|faction| all(Part::Factions, &|from| from.factions.contains(faction)))
        };
        self.0
            .iter()
            .rev()
            .find(fits)
            .is_some_and(|line| line.shapes)
    }
}

/// `All|Female|NordRace`, `Mod.esp|All|Female|NordRace` or `Mod.esp|12345|Female`, and then maybe
/// factions, like `,Mod.esp|123+Mod.esp|456`. `None` if RaceMenu would skip it. A comment, or a plugin
/// that is not there, fits nobody.
fn line(who: &str, shapes: bool, game: &Game) -> Option<Line> {
    // RaceMenu compares no more than this.
    let is_all = |text: &str| {
        text.get(..3)
            .is_some_and(|start| start.eq_ignore_ascii_case("all"))
    };
    let id = |plugin: &str, id: &str| game.find(&format!("0x{}~{plugin}", id.trim()));
    let (who, factions) = who.split_once(',').unwrap_or((who, ""));
    let factions = factions
        .split('+')
        .filter_map(|faction| faction.split_once('|'));
    let mut parts = who.split('|').map(str::trim).peekable();
    let plugin = Some(parts.next()?).filter(|plugin| !is_all(plugin));
    let mut npc = None;
    if let Some(plugin) = plugin {
        let text = parts.next()?;
        if !is_all(text) {
            npc = Some(id(plugin, text)?);
        }
    } else {
        // At least one more part is needed.
        parts.peek()?;
    }
    let sex = parts
        .peek()
        .and_then(|sex| match sex.to_lowercase().as_str() {
            "female" => Some(Sex::Female),
            "male" => Some(Sex::Male),
            _ => None,
        });
    if sex.is_some() {
        parts.next();
    }
    let race = match parts.next().filter(|_| npc.is_none()) {
        Some(race) => Some(game.find(race)?),
        None => None,
    };
    Some(Line {
        npc,
        sex,
        plugin: plugin.map(str::to_owned),
        race,
        factions: factions
            .filter_map(|(plugin, faction)| id(plugin.trim(), faction))
            .collect(),
        shapes,
    })
}
